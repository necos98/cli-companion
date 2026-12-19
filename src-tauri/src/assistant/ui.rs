//! Cio' che solo l'interfaccia sa fare: spostarsi, dire cosa aspetta l'utente, aprire una
//! sessione. Da qui passa anche il ripristino di un workspace, perche' l'elenco mostrato si aggiorni subito.
//! Il backend chiede con un evento e aspetta l'esito vero, con un limite di tempo.

use super::lock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Mutex;
use std::time::Duration;
use ts_rs::TS;

/// Spostarsi e leggere sono immediati.
const QUICK_TIMEOUT: Duration = Duration::from_secs(8);
/// Aprire una sessione e scriverle aspetta l'avvio dell'agente.
const OPEN_TIMEOUT: Duration = Duration::from_secs(90);
/// Ripristinare un workspace aspetta il salvataggio e un giro dello scheduler: scritture su disco e lock, senza git ne'
/// avvii di processi, che partono dopo. Di solito e' un attimo; il margine evita di dire fallito un ripristino lento.
const RESTORE_TIMEOUT: Duration = Duration::from_secs(60);
const NO_REPLY: &str = "L'interfaccia non ha risposto in tempo.";

/// Dove andare.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "to", rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantPlace {
    Home,
    Waiting { workspace_id: Option<String> },
    Terminals,
    Workspace { workspace_id: String, section: Option<AssistantSection> },
    Session { tab_id: String },
    Task { workspace_id: String, task_id: String },
    Settings { page: AssistantSettingsPage },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantSection {
    Sessions,
    Tasks,
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantSettingsPage {
    App,
    Agents,
    Roles,
    Workspace { workspace_id: String },
}

/// Quale sessione nuova si apre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantLaunch {
    /// L'avvio predefinito del workspace.
    Default,
    /// Il Bot con la skill Task Intake.
    Intake,
}

/// Cosa partirebbe adesso: l'utente lo legge prima di confermare.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AssistantLaunchPlan {
    /// L'avvio; `None` = una shell semplice.
    pub launch_id: Option<String>,
    pub label: String,
    /// Puo' ricevere un primo messaggio.
    pub takes_message: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantUiAction {
    Go {
        place: AssistantPlace,
    },
    ListWaiting,
    PlanLaunch {
        workspace_id: String,
        launch: AssistantLaunch,
    },
    /// Apre la sessione solo se l'avvio e' ancora `plan`.
    Open {
        workspace_id: String,
        launch: AssistantLaunch,
        plan: AssistantLaunchPlan,
        text: Option<String>,
    },
    /// Riporta fra gli attivi un workspace archiviato, senza cambiare pagina.
    RestoreWorkspace {
        workspace_id: String,
    },
}

/// Payload di `assistant-ui-request`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AssistantUiRequest {
    pub id: String,
    pub action: AssistantUiAction,
}

/// Una voce di "In attesa di te".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AssistantWaitingItem {
    /// Il tipo in parole, come lo mostra la pagina.
    pub label: String,
    pub workspace: String,
    pub title: String,
    pub detail: String,
    pub task_id: Option<String>,
    pub session_id: Option<String>,
    pub proposal_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantUiReply {
    Done,
    /// `reason`: in italiano, per l'utente.
    Failed {
        reason: String,
    },
    Waiting {
        items: Vec<AssistantWaitingItem>,
        total: usize,
    },
    Plan {
        plan: AssistantLaunchPlan,
    },
}

impl AssistantUiAction {
    fn timeout(&self) -> Duration {
        match self {
            Self::Open { .. } => OPEN_TIMEOUT,
            Self::RestoreWorkspace { .. } => RESTORE_TIMEOUT,
            Self::Go { .. } | Self::ListWaiting | Self::PlanLaunch { .. } => QUICK_TIMEOUT,
        }
    }
}

/// Le richieste all'interfaccia che aspettano risposta.
#[derive(Default)]
pub struct UiCalls {
    state: Mutex<Waiting>,
}

#[derive(Default)]
struct Waiting {
    next_id: u64,
    replies: HashMap<String, SyncSender<AssistantUiReply>>,
}

impl UiCalls {
    /// Chiede con `emit` e aspetta. Bloccante.
    pub fn ask(
        &self,
        action: AssistantUiAction,
        emit: impl FnOnce(&AssistantUiRequest) -> Result<(), String>,
    ) -> Result<AssistantUiReply, String> {
        self.ask_within(action.timeout(), action, emit)
    }

    fn ask_within(
        &self,
        timeout: Duration,
        action: AssistantUiAction,
        emit: impl FnOnce(&AssistantUiRequest) -> Result<(), String>,
    ) -> Result<AssistantUiReply, String> {
        let (sender, receiver) = sync_channel(1);
        let id = {
            let state = &mut *lock(&self.state);
            state.next_id += 1;
            let id = state.next_id.to_string();
            state.replies.insert(id.clone(), sender);
            id
        };
        let reply = emit(&AssistantUiRequest { id: id.clone(), action })
            .and_then(|()| receiver.recv_timeout(timeout).map_err(|_| NO_REPLY.to_string()));
        lock(&self.state).replies.remove(&id);
        match reply? {
            AssistantUiReply::Failed { reason } => Err(reason),
            reply => Ok(reply),
        }
    }

    /// La risposta dell'interfaccia; una in ritardo, o doppia, si ignora.
    pub fn reply(&self, id: &str, reply: AssistantUiReply) {
        if let Some(sender) = lock(&self.state).replies.remove(id) {
            let _ = sender.send(reply);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reply_reaches_who_asked_and_a_refusal_is_an_error() {
        let calls = UiCalls::default();
        let answered = |reply: AssistantUiReply| {
            calls.ask(AssistantUiAction::ListWaiting, |request| {
                calls.reply("altro", AssistantUiReply::Done);
                calls.reply(&request.id, reply);
                // La seconda risposta non trova piu' nessuno.
                calls.reply(&request.id, AssistantUiReply::Done);
                Ok(())
            })
        };
        let waiting = AssistantUiReply::Waiting { items: Vec::new(), total: 0 };
        assert_eq!(answered(waiting.clone()), Ok(waiting));
        assert_eq!(answered(AssistantUiReply::Failed { reason: "no".into() }), Err("no".into()));
        assert!(lock(&calls.state).replies.is_empty());
    }

    #[test]
    fn silence_and_a_failed_event_are_errors_that_leave_nothing_behind() {
        let calls = UiCalls::default();
        let action = || AssistantUiAction::ListWaiting;
        assert_eq!(calls.ask_within(Duration::ZERO, action(), |_| Ok(())), Err(NO_REPLY.to_string()));
        assert_eq!(calls.ask(action(), |_| Err("chiusa".into())), Err("chiusa".to_string()));
        assert!(lock(&calls.state).replies.is_empty());
    }
}
