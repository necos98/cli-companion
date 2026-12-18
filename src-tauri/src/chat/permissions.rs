//! La card di una richiesta di permesso trattenuta da un hook: com'e' fatta, quali
//! risposte offre e cosa dicono all'agente. L'attesa sta in `held`; la card la
//! pubblica l'hub.

use super::model::{ChatItem, PermissionDecision, PermissionState};
use super::remote::RemoteDecision;
use crate::agents::PermissionVerdict;
use crate::ipc::PERMISSION_REPLY_TIMEOUT;
use std::time::Duration;

/// Attesa massima di una risposta dalla card: sotto l'attesa del client
/// `--notify` (`ipc::PERMISSION_REPLY_TIMEOUT`), cosi' allo scadere e' l'app a
/// rilasciare la richiesta e la card lo dice.
pub const PERMISSION_WAIT: Duration = PERMISSION_REPLY_TIMEOUT.saturating_sub(RELEASE_MARGIN);
/// Margine fra la scadenza della card e la rinuncia del client.
const RELEASE_MARGIN: Duration = Duration::from_secs(10);
/// Prefisso degli id delle card create dall'hub: la risposta va all'hook in
/// attesa, mai alla sessione dell'agente.
pub(super) const CARD_PREFIX: &str = "permission:hook:";
/// Le uniche risposte offerte: niente "consenti sempre".
const CARD_OPTIONS: [PermissionDecision; 2] = [PermissionDecision::Once, PermissionDecision::Reject];
/// Cosa legge l'agente quando l'utente nega (testo per il modello).
const DENY_MESSAGE: &str = "The user denied this permission from the cli-companion chat.";
/// Come `DENY_MESSAGE`, per una decisione presa lontano dal PC.
const REMOTE_DENY_MESSAGE: &str = "The user denied this permission remotely, away from the computer.";

/// Cosa chiede l'agente, per la card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPrompt {
    pub tool: String,
    /// Riassunto dell'input del tool (comando, path); puo' essere vuoto.
    pub summary: String,
    /// Il riassunto dice tutto cio' che il tool fara'.
    pub complete: bool,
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

/// La decisione da consegnare all'hook per una scelta fatta lontano dal PC.
pub(super) fn remote_verdict(decision: RemoteDecision) -> PermissionVerdict {
    match decision {
        RemoteDecision::AllowOnce => PermissionVerdict::Allow,
        RemoteDecision::Deny => PermissionVerdict::Deny { message: REMOTE_DENY_MESSAGE.to_string() },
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
