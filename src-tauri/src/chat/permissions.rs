//! Le richieste di permesso degli hook trattenute dalla chat. Un hook che
//! chiede un permesso aspetta la risposta dell'app: se la chat del tab e' in
//! vista, la richiesta diventa una card Consenti / Nega e l'hook aspetta il
//! clic; altrimenti si rilascia subito, senza decisione, e l'agente chiede nel
//! suo terminale. Qui ci sono le viste dei tab, le attese e la loro risposta;
//! la card la pubblica l'hub.

use super::limits::{MAX_CHAT_VIEWS, MAX_PENDING_PERMISSIONS};
use super::model::{ChatItem, PermissionDecision, PermissionState};
use crate::agents::PermissionVerdict;
use crate::ipc::PERMISSION_REPLY_TIMEOUT;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Attesa massima di una risposta dalla card: sotto l'attesa del client
/// `--notify` (`ipc::PERMISSION_REPLY_TIMEOUT`), cosi' allo scadere e' l'app a
/// rilasciare la richiesta e la card lo dice.
pub const PERMISSION_WAIT: Duration = PERMISSION_REPLY_TIMEOUT.saturating_sub(RELEASE_MARGIN);
/// Margine fra la scadenza della card e la rinuncia del client.
const RELEASE_MARGIN: Duration = Duration::from_secs(10);
/// Ogni quanto l'attesa controlla se l'hook o la chat se ne sono andati.
const CHECK_EVERY: Duration = Duration::from_millis(250);
/// Prefisso degli id delle card create dall'hub: la risposta va all'hook in
/// attesa, mai alla sessione dell'agente.
const CARD_PREFIX: &str = "permission:hook:";
/// Le uniche risposte offerte: niente "consenti sempre".
const CARD_OPTIONS: [PermissionDecision; 2] = [PermissionDecision::Once, PermissionDecision::Reject];
/// Cosa legge l'agente quando l'utente nega (testo per il modello).
const DENY_MESSAGE: &str = "The user denied this permission from the cli-companion chat.";

/// Cosa chiede l'agente, per la card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPrompt {
    pub tool: String,
    /// Riassunto dell'input del tool (comando, path); puo' essere vuoto.
    pub summary: String,
}

/// La card di una richiesta trattenuta, nello stato `state`.
pub(super) fn permission_card(id: &str, prompt: &PermissionPrompt, state: PermissionState) -> ChatItem {
    ChatItem::Permission {
        id: id.to_string(),
        tool: prompt.tool.clone(),
        summary: prompt.summary.clone(),
        resources: Vec::new(),
        options: CARD_OPTIONS.to_vec(),
        state,
    }
}

/// La card e' di una richiesta trattenuta dall'hub?
pub(super) fn is_hook_card(id: &str) -> bool {
    id.starts_with(CARD_PREFIX)
}

/// La decisione da consegnare all'hook per il clic `decision`.
pub(super) fn verdict_of(decision: PermissionDecision) -> Result<PermissionVerdict, String> {
    match decision {
        PermissionDecision::Once => Ok(PermissionVerdict::Allow),
        PermissionDecision::Reject => Ok(PermissionVerdict::Deny { message: DENY_MESSAGE.to_string() }),
        PermissionDecision::Always => Err("Risposta non prevista da questa richiesta di permesso".to_string()),
    }
}

/// Lo stato finale della card: risposta, passata al terminale o scaduta
/// perche' l'hook non aspetta piu'.
pub(super) fn final_state(verdict: Option<&PermissionVerdict>, hook_gone: bool) -> PermissionState {
    match verdict {
        Some(PermissionVerdict::Allow) => PermissionState::Answered { decision: PermissionDecision::Once },
        Some(PermissionVerdict::Deny { .. }) => PermissionState::Answered { decision: PermissionDecision::Reject },
        None if hook_gone => PermissionState::Expired,
        None => PermissionState::InTerminal,
    }
}

/// Un hook in attesa: il tab e dove consegnare la risposta.
struct Waiter {
    tab_id: String,
    answer: SyncSender<PermissionVerdict>,
}

#[derive(Default)]
struct Desk {
    /// Tab che mostrano la chat (vista scelta dall'utente).
    chat_visible: HashSet<String>,
    /// Hook in attesa, per id della card.
    waiting: HashMap<String, Waiter>,
    next: u64,
}

impl Desk {
    /// Rilascia gli hook del tab: chiudere il canale li sveglia senza decisione.
    fn release_tab(&mut self, tab_id: &str) {
        self.waiting.retain(|_, waiter| waiter.tab_id != tab_id);
    }
}

/// Le viste dei tab e gli hook in attesa di una risposta dalla chat.
#[derive(Default)]
pub(super) struct PermissionDesk(Mutex<Desk>);

/// Una richiesta registrata: l'id della sua card e da dove arriva la risposta.
pub(super) struct Pending {
    pub id: String,
    answer: Receiver<PermissionVerdict>,
}

impl PermissionDesk {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// L'utente ha scelto la vista del tab. Lasciare la chat rilascia le
    /// richieste in attesa: l'agente le mostra nel terminale.
    pub fn set_chat_visible(&self, tab_id: &str, visible: bool) {
        let mut desk = self.desk();
        if !visible {
            desk.chat_visible.remove(tab_id);
            desk.release_tab(tab_id);
            return;
        }
        if desk.chat_visible.len() >= MAX_CHAT_VIEWS && !desk.chat_visible.contains(tab_id) {
            // Pieno: un tab dimenticato torna a chiedere nel terminale, come senza chat.
            desk.chat_visible.clear();
        }
        desk.chat_visible.insert(tab_id.to_string());
    }

    /// Il tab non c'e' piu': si dimentica la vista e si rilasciano le attese.
    pub fn forget_tab(&self, tab_id: &str) {
        self.set_chat_visible(tab_id, false);
    }

    /// La chat del tab si e' chiusa: le sue attese si rilasciano, la vista resta.
    pub fn release_tab(&self, tab_id: &str) {
        self.desk().release_tab(tab_id);
    }

    pub fn release_all(&self) {
        self.desk().waiting.clear();
    }

    /// Registra una richiesta del tab, solo se la sua chat e' in vista e c'e'
    /// posto; `None` = l'hook va rilasciato subito.
    pub fn enqueue(&self, tab_id: &str) -> Option<Pending> {
        let mut desk = self.desk();
        if !desk.chat_visible.contains(tab_id) || desk.waiting.len() >= MAX_PENDING_PERMISSIONS {
            return None;
        }
        desk.next += 1;
        let id = format!("{CARD_PREFIX}{}", desk.next);
        let (answer, receiver) = sync_channel(1);
        desk.waiting.insert(id.clone(), Waiter { tab_id: tab_id.to_string(), answer });
        Some(Pending { id, answer: receiver })
    }

    /// Consegna la risposta all'hook in attesa della card `id` del tab.
    /// `false` = non c'e' piu' (gia' risposta, rilasciata o scaduta).
    pub fn answer(&self, tab_id: &str, id: &str, verdict: PermissionVerdict) -> bool {
        let mut desk = self.desk();
        if !desk.waiting.get(id).is_some_and(|waiter| waiter.tab_id == tab_id) {
            return false;
        }
        // Il canale ha un posto e riceve una sola risposta: l'invio non blocca.
        desk.waiting.remove(id).is_some_and(|waiter| waiter.answer.try_send(verdict).is_ok())
    }

    /// Aspetta la risposta della card per al massimo `timeout`, smettendo
    /// prima se `gone()` (l'hook o la chat non ci sono piu') o se la richiesta
    /// viene rilasciata. Alla fine la richiesta non e' piu' in attesa.
    pub fn wait(&self, pending: Pending, timeout: Duration, gone: &dyn Fn() -> bool) -> Option<PermissionVerdict> {
        let deadline = Instant::now() + timeout;
        let verdict = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match pending.answer.recv_timeout(left.min(CHECK_EVERY)) {
                Ok(verdict) => break Some(verdict),
                Err(RecvTimeoutError::Disconnected) => break None,
                Err(RecvTimeoutError::Timeout) if left.is_zero() || gone() => break None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        self.desk().waiting.remove(&pending.id);
        // Una risposta arrivata mentre l'attesa finiva vale comunque.
        verdict.or_else(|| pending.answer.try_recv().ok())
    }
}
