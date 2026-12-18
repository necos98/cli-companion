//! Chi decide un permesso lontano dal PC, visto dalla chat. La chat non sa chi
//! c'e' dietro (nell'app, Telegram): gli annuncia le richieste trattenute e il
//! loro esito, e riceve la decisione da `ChatHub::decide_remotely`.

use super::permissions::PermissionPrompt;
use crate::agents::PermissionVerdict;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Una richiesta di permesso trattenuta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldPermission {
    pub id: String,
    pub tab_id: String,
    pub agent_id: String,
    pub prompt: PermissionPrompt,
    /// Quanto resta per rispondere.
    pub expires_in: Duration,
}

/// Com'e' finita una richiesta trattenuta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldOutcome {
    Allowed,
    Denied,
    /// Nessuna risposta in tempo: l'agente chiede nel suo terminale.
    TimedOut,
    /// Rilasciata prima della scadenza: l'agente chiede nel suo terminale.
    InTerminal,
    /// L'agente non aspetta piu' una risposta.
    Abandoned,
}

impl HeldOutcome {
    pub(super) fn of(verdict: Option<&PermissionVerdict>, hook_gone: bool, timed_out: bool) -> Self {
        match verdict {
            Some(PermissionVerdict::Allow) => Self::Allowed,
            Some(PermissionVerdict::Deny { .. }) => Self::Denied,
            None if hook_gone => Self::Abandoned,
            None if timed_out => Self::TimedOut,
            None => Self::InTerminal,
        }
    }
}

/// La decisione presa lontano dal PC: mai "consenti sempre".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteDecision {
    AllowOnce,
    Deny,
}

/// Chi puo' decidere da lontano. I metodi li chiama il thread dell'hook: non devono bloccare.
pub trait RemoteApprover: Send + Sync {
    /// Una richiesta annunciata adesso arriverebbe a qualcuno che puo' decidere.
    fn available(&self) -> bool;
    fn held(&self, request: &HeldPermission);
    /// Chiamata una volta per ogni richiesta annunciata con `held`.
    fn settled(&self, id: &str, outcome: HeldOutcome);
}

/// Il posto di chi decide da lontano: vuoto finche' nessuno si registra.
#[derive(Default)]
pub(super) struct RemoteSlot(Mutex<Option<Arc<dyn RemoteApprover>>>);

impl RemoteSlot {
    pub fn set(&self, approver: Arc<dyn RemoteApprover>) {
        *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(approver);
    }

    /// Chi puo' decidere adesso. Fuori dal lock, cosi' chi risponde puo' richiamare la chat.
    pub fn available(&self) -> Option<Arc<dyn RemoteApprover>> {
        let approver = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        approver.filter(|approver| approver.available())
    }
}
