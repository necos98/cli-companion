//! L'unica regola su quando l'app puo' scrivere nel terminale di un tab: mai con un dialogo
//! dell'agente aperto, dove un testo con il suo Invio risponderebbe al posto dell'utente.
//! Vale per i messaggi e i comandi della chat e per chi scrive da lontano (`afar`). Cosa
//! apre e chiude un dialogo lo dicono gli hook (`note_hook`), le risposte date dalle schede
//! e, per un rifiuto che nessun hook segnala, la storia della sessione (`find_outcomes`).

use super::{lock, AfarError, ChatHub, ChatTab};
use crate::agents::{ToolCallMark, WaitKind};
use crate::chat::terminal_gate::Writing;
use crate::ipc::{
    NotifyPayload, EVENT_CHAT, EVENT_FINISHED, EVENT_NEEDS_INPUT, EVENT_SESSION_END, EVENT_SESSION_START,
};
use std::sync::Arc;
use std::time::Duration;

/// Quanto un permesso aspetta le scritture in corso nel terminale: molto piu' della
/// pausa fra un incolla e il suo Invio.
const SETTLE_MAX: Duration = Duration::from_secs(5);
/// `source` di una sessione che ha solo riassunto la conversazione: e' ancora la stessa.
const SOURCE_COMPACT: &str = "compact";

impl ChatHub {
    /// La chat del tab per chi vuole scriverci, con la scrittura gia' contata finche' non
    /// la si lascia cadere. Se l'agente riceve i messaggi senza il suo terminale un dialogo
    /// aperto non c'entra: nessun tasto puo' rispondergli.
    pub(super) fn enter_terminal(&self, tab_id: &str) -> Result<(Arc<ChatTab>, Option<Writing>), AfarError> {
        let tab = self.writable_tab(tab_id)?;
        if !tab.features.types_in_terminal {
            return Ok((tab, None));
        }
        let writing = self.free_terminal(tab_id, &tab).or_else(|| {
            self.find_outcomes(tab_id);
            self.free_terminal(tab_id, &tab)
        });
        writing.map(|writing| (tab, Some(writing))).ok_or(AfarError::Dialog)
    }

    /// `None` = un dialogo e' aperto, nel terminale o come card.
    fn free_terminal(&self, tab_id: &str, tab: &ChatTab) -> Option<Writing> {
        let writing = self.afar.gate.enter(tab_id)?;
        let asks = self.held.is_waiting(tab_id) || lock(&tab.live.state).has_open_request();
        (!asks).then_some(writing)
    }

    /// Un hook ammesso del tab dice se l'agente si e' fermato su un dialogo, o che non lo e'
    /// piu'. Un agente che parla con gli hook non e' piu' fermo prima di cominciare.
    pub fn note_hook(&self, tab_id: &str, payload: &NotifyPayload) {
        let wait = payload.wait_kind();
        let call = payload.call.as_ref();
        self.afar.gate.dialogs(tab_id, |dialogs| match payload.event.as_str() {
            EVENT_CHAT => call.into_iter().for_each(|call| dialogs.see(call)),
            EVENT_NEEDS_INPUT if wait != Some(WaitKind::Idle) => dialogs.ask(call, wait),
            EVENT_SESSION_START if payload.source.as_deref() != Some(SOURCE_COMPACT) => dialogs.clear(),
            EVENT_SESSION_END => dialogs.clear(),
            // Il turno e' finito e nessun sotto-agente lavora ancora.
            EVENT_FINISHED if payload.background_work == Some(0) => dialogs.clear(),
            _ => dialogs.turn_over(),
        });
        if payload.event != EVENT_CHAT {
            self.startups.restart(tab_id);
        }
        self.tell_dialog(tab_id);
    }

    /// L'app ha consegnato all'agente la risposta alla richiesta della chiamata `call`.
    pub fn dialog_answered(&self, tab_id: &str, call: Option<&ToolCallMark>) {
        self.afar.gate.dialogs(tab_id, |dialogs| dialogs.answered(call));
        self.tell_dialog(tab_id);
    }

    /// Cerca nella storia della sessione l'esito delle chiamate che aspettano l'utente. Puo'
    /// leggere un file: senza lock in mano.
    pub(super) fn find_outcomes(&self, tab_id: &str) {
        let asking = self.afar.gate.asking(tab_id);
        if asking.is_empty() {
            return;
        }
        let Ok(tab) = self.live_tab(tab_id) else { return };
        for id in asking.iter().filter(|id| tab.session.has_outcome(id)) {
            self.afar.gate.dialogs(tab_id, |dialogs| {
                dialogs.ended(id);
            });
        }
        tab.live.tell_dialog();
    }

    /// L'utente ha scritto nel terminale del tab. `true` = forse ha risposto a un dialogo:
    /// fra poco va chiamata `check_outcomes`.
    pub fn typed_in_terminal(&self, tab_id: &str) -> bool {
        self.afar.gate.typed(tab_id)
    }

    /// Cerca l'esito dei dialoghi del tab. `true` = non c'e' ancora, va cercato di nuovo.
    pub fn check_outcomes(&self, tab_id: &str) -> bool {
        self.find_outcomes(tab_id);
        self.afar.gate.checked(tab_id)
    }

    fn tell_dialog(&self, tab_id: &str) {
        if let Some(tab) = self.tab(tab_id) {
            tab.live.tell_dialog();
        }
    }

    /// Conta una scrittura differita nel terminale del tab, finche' non e' arrivata.
    pub(in crate::chat) fn pending_write(&self, tab_id: &str) -> Writing {
        self.afar.gate.writing(tab_id)
    }

    /// Da chiamare prima che l'agente mostri un dialogo: un Invio gia' deciso non deve
    /// finirci dentro. Blocca per poco, senza lock in mano.
    pub fn settle_writes(&self, tab_id: &str) {
        if !self.afar.gate.settle(tab_id, SETTLE_MAX) {
            log::warn!("chat: scrittura nel tab {tab_id} ancora in corso dopo {} s", SETTLE_MAX.as_secs());
        }
    }

    #[cfg(test)]
    pub(in crate::chat) fn remembered_terminals(&self) -> usize {
        self.afar.gate.remembered()
    }
}
