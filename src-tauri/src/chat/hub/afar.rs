//! La chat guidata lontano dalla finestra: aprirla senza un destinatario, inviare un
//! messaggio aspettandone la risposta finale, sapere se si puo' scrivere adesso.

use super::{lock, open_tab, ChatHub};
use crate::agents::{ChatBridge, ChatContext, WaitKind};
use crate::chat::terminal_gate::Writing;
use crate::chat::turns::TurnWatch;
use crate::ipc::{NotifyPayload, EVENT_CHAT, EVENT_NEEDS_INPUT};
use std::collections::hash_map::Entry;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// Quanto un permesso aspetta le scritture in corso nel terminale: molto piu' della
/// pausa fra un incolla e il suo Invio.
const SETTLE_MAX: Duration = Duration::from_secs(5);

/// Perche' un messaggio da lontano non e' partito.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfarError {
    /// L'agente aspetta una risposta a un permesso o a una domanda: il testo potrebbe darla.
    Dialog,
    /// Si aspetta ancora la risposta a un altro messaggio.
    Busy,
    /// La chat non c'e', non e' pronta o ha rifiutato.
    Unavailable(String),
}

impl fmt::Display for AfarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            AfarError::Dialog => "L'agente aspetta una risposta nel terminale.",
            AfarError::Busy => "L'agente sta ancora rispondendo a un altro messaggio.",
            AfarError::Unavailable(reason) => reason,
        })
    }
}

impl ChatHub {
    /// Apre la chat del tab se nessuno l'ha gia' aperta. Un canale del frontend gia'
    /// agganciato resta com'e'; uno che arriva dopo riceve lo stato per intero (`open`).
    pub fn open_unattended(&self, bridge: &dyn ChatBridge, agent_id: &str, ctx: ChatContext) -> Result<(), String> {
        let tab_id = ctx.tab_id.clone();
        if self.tab(&tab_id).is_some() {
            return self.live_tab(&tab_id).map(drop);
        }
        let tab = Arc::new(open_tab(bridge, agent_id, ctx, self.afar.clone())?);
        if let Entry::Vacant(free) = lock(&self.tabs).entry(tab_id) {
            free.insert(tab);
            return Ok(());
        }
        // Nel frattempo l'ha aperta il frontend: vale la sua.
        tab.session.close();
        Ok(())
    }

    /// Invia `text` all'agente e restituisce l'attesa della risposta. Non scrive se un
    /// permesso o una domanda aspettano nel tab, e finche' scrive nessun permesso nuovo
    /// arriva al terminale (`settle_writes`).
    pub fn send_from_afar(&self, tab_id: &str, text: &str) -> Result<TurnWatch, AfarError> {
        let _writing = self.enter_terminal(tab_id)?;
        let tab = self.live_tab(tab_id).map_err(AfarError::Unavailable)?;
        // L'attesa comincia prima dell'invio: la sorgente puo' rispondere subito.
        let watch = {
            let state = lock(&tab.live.state);
            if state.has_open_permission() {
                return Err(AfarError::Dialog);
            }
            self.afar.watchers.watch(tab_id, text, state.items()).ok_or(AfarError::Busy)?
        };
        self.send(tab_id, text).map_err(AfarError::Unavailable)?;
        Ok(watch)
    }

    fn enter_terminal(&self, tab_id: &str) -> Result<Writing, AfarError> {
        let writing = self.afar.gate.enter(tab_id).ok_or(AfarError::Dialog)?;
        if self.permissions.is_waiting(tab_id) {
            return Err(AfarError::Dialog);
        }
        Ok(writing)
    }

    /// La conversazione dice che l'ultimo turno e' finito.
    pub fn is_at_rest(&self, tab_id: &str) -> bool {
        self.live_tab(tab_id).is_ok_and(|tab| lock(&tab.live.state).is_at_rest())
    }

    /// L'agente della chat aperta sa interrompere il turno.
    pub fn can_interrupt(&self, tab_id: &str) -> bool {
        self.live_tab(tab_id).is_ok_and(|tab| tab.features.interrupt)
    }

    /// Un hook ammesso del tab dice se l'agente si e' fermato su un dialogo. Lo sblocca
    /// cio' che lo esclude: la fine del turno o della sessione, l'attesa di un messaggio.
    /// Un agente che parla con gli hook non e' piu' fermo prima di cominciare.
    pub fn note_hook(&self, tab_id: &str, payload: &NotifyPayload) {
        if payload.event != EVENT_CHAT {
            let waits = payload.event == EVENT_NEEDS_INPUT && payload.wait_kind() != Some(WaitKind::Idle);
            self.startups.restart(tab_id);
            self.afar.gate.set_dialog(tab_id, waits);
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

    /// Le risposte che qualcuno sta aspettando.
    #[cfg(test)]
    pub fn watched_turns(&self) -> usize {
        self.afar.watchers.count()
    }

    #[cfg(test)]
    pub(in crate::chat) fn remembered_terminals(&self) -> usize {
        self.afar.gate.remembered()
    }
}
