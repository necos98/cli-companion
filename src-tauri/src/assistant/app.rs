//! L'assistente dentro l'app vera: avvio, uscita, eventi, processi e impostazioni.

use super::events::AssistantEvent;
use super::port::{Agent, AssistantPort, AssistantProcess, Installation};
use super::process::ChildProcess;
use super::service::AssistantService;
use super::settings::{AssistantSettings, AssistantStore};
use super::ui::{AssistantUiAction, AssistantUiReply, UiCalls};
use crate::agents::{registry, AgentIntegration, AssistantToolSpec};
use crate::automation::{self, ActivityObserver, AutomationState, SessionCredential};
use crate::board::BoardView;
use crate::chat::{open_unattended, AfarError, ChatHub, OpenSession, Reading};
use crate::control::{TauriControl, WorkspaceBoard};
use crate::platform::Target;
use crate::store::data_dir;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const EVENT: &str = "assistant-event";
const UI_REQUEST_EVENT: &str = "assistant-ui-request";
/// Nella cartella dei dati dell'app.
const FILES_DIR: &str = "assistant";

/// Quello a cui vale un consenso dato prima che si ricordasse per quale agente.
fn first_agent() -> &'static str {
    registry::all().first().map_or("", |agent| agent.id())
}

impl AssistantPort for TauriControl {
    fn is_enabled(&self) -> bool {
        let settings = self.0.state::<AssistantStore>().get();
        // Senza un agente adatto conta cio' che l'utente aveva scelto: il problema e' un altro.
        self.agent().map_or(settings.enabled, |agent| settings.allows(agent.id, first_agent()))
    }

    fn save_enabled(&self, enabled: bool) -> Result<(), String> {
        let agent = self.agent();
        let save = |settings: &mut AssistantSettings| {
            match agent {
                Some(agent) if enabled => settings.allow(agent.id, first_agent()),
                // Spegnere vale per tutti gli agenti.
                _ => *settings = AssistantSettings::default(),
            }
            Ok(())
        };
        self.0.state::<AssistantStore>().update(&data_dir(&self.0)?, save).map(drop)
    }

    fn agent(&self) -> Option<Agent> {
        let assistant = |agent: &'static dyn AgentIntegration| {
            let runtime = agent.capabilities().assistant?;
            Some(Agent { id: agent.id(), name: agent.display_name(), runtime })
        };
        assistant(registry::default_agent()).or_else(|| registry::enabled().into_iter().find_map(assistant))
    }

    fn installation(&self, agent: &Agent) -> Installation {
        let found = registry::find(agent.id).map(|agent| agent.detect(&Target::Windows)).unwrap_or_default();
        match found.found {
            false => Installation::Missing,
            true if agent.runtime.supports(found.version.as_deref()) => Installation::Suitable,
            true => Installation::Outdated,
        }
    }

    fn credential(&self) -> Result<SessionCredential, String> {
        self.0.state::<AutomationState>().issue_assistant_credential()
    }

    fn files_dir(&self) -> Result<PathBuf, String> {
        let dir = data_dir(&self.0)?.join(FILES_DIR);
        std::fs::create_dir_all(&dir).map_err(|e| format!("cartella dell'assistente non creata: {e}"))?;
        Ok(dir)
    }

    fn exe(&self) -> Result<String, String> {
        let exe = std::env::current_exe().map_err(|e| format!("eseguibile dell'app non trovato: {e}"))?;
        Ok(exe.to_string_lossy().into_owned())
    }

    fn spawn(&self, command: Command) -> Result<Arc<dyn AssistantProcess>, String> {
        Ok(Arc::new(ChildProcess::spawn(command)?))
    }

    fn archived_boards(&self) -> Vec<WorkspaceBoard> {
        TauriControl::archived_boards(self)
    }

    fn read_session(&self, session: &OpenSession) -> Result<Reading, String> {
        open_unattended(&self.0, &session.tab_id, &session.agent_id)?;
        let hub = self.0.state::<ChatHub>();
        match hub.wait_to_send(&session.tab_id) {
            // Con un dialogo aperto non si puo' scrivere, ma leggere si'.
            Ok(()) | Err(AfarError::Dialog) => hub.read_from_afar(&session.tab_id),
            Err(error) => Err(error.to_string()),
        }
    }

    fn ask_ui(&self, action: AssistantUiAction) -> Result<AssistantUiReply, String> {
        self.0.state::<UiCalls>().ask(action, |request| {
            self.0.emit(UI_REQUEST_EVENT, request).map_err(|error| {
                log::error!("assistente: evento {UI_REQUEST_EVENT} non inviato: {error}");
                "L'interfaccia non è raggiungibile.".to_string()
            })
        })
    }

    fn publish(&self, event: &AssistantEvent) {
        if let Err(error) = self.0.emit(EVENT, event) {
            log::error!("assistente: evento {EVENT} non inviato: {error}");
        }
    }

    fn defer(&self, delay: Duration, job: Box<dyn FnOnce() + Send>) {
        automation::defer(delay, job);
    }

    fn now(&self) -> i64 {
        automation::now_millis()
    }
}

/// Passa all'assistente cio' che succede nelle code.
struct Observer(Arc<AssistantService>);

impl ActivityObserver for Observer {
    fn board_changed(&self, view: &BoardView) {
        self.0.board_changed(view);
    }
}

/// Collega l'assistente all'automazione. Non avvia nessun processo. `tools`: gli strumenti come
/// li elenca il server MCP, di cui questo modulo non sa nulla.
pub fn init(app: &tauri::App, tools: Vec<AssistantToolSpec>) {
    let service = AssistantService::new(Arc::new(TauriControl(app.handle().clone())), tools);
    app.state::<AutomationState>().assistant.set(service.clone());
    automation::add_observer(app.handle(), Box::new(Observer(service.clone())));
    app.manage(service);
}

/// L'app si chiude: nessun processo dell'assistente sopravvive.
pub fn close(app: &AppHandle) {
    if let Some(service) = app.try_state::<Arc<AssistantService>>() {
        service.close();
    }
}
