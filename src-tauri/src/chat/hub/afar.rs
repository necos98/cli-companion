//! La chat guidata lontano dalla finestra: aprirla senza un destinatario, inviare un
//! messaggio aspettandone la risposta finale, sapere se si puo' scrivere adesso.

use super::{deliver, lock, open_tab, ChatHub};
use crate::agents::{ChatBridge, ChatContext};
use crate::chat::model::ChatItem;
use crate::chat::outgoing::OutgoingMessage;
use crate::chat::turns::TurnWatch;
use std::collections::hash_map::Entry;
use std::fmt;
use std::sync::Arc;

/// Perche' un messaggio non e' partito.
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
            AfarError::Dialog => {
                "L'agente aspetta una risposta: rispondi alla sua richiesta nella chat o nel terminale, poi riprova."
            }
            AfarError::Busy => "L'agente sta ancora rispondendo a un altro messaggio.",
            AfarError::Unavailable(reason) => reason,
        })
    }
}

/// Dove e' arrivata una conversazione.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// L'ultimo testo dell'agente.
    pub last_reply: Option<String>,
    /// Cambia quando la conversazione va avanti.
    pub mark: String,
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

    /// Invia `text` all'agente e restituisce l'attesa della risposta, con la stessa regola di
    /// chi scrive nella chat (`enter_terminal`). Finche' scrive nessun permesso nuovo arriva
    /// al terminale (`settle_writes`).
    pub fn send_from_afar(&self, tab_id: &str, text: &str) -> Result<TurnWatch, AfarError> {
        let (tab, _writing) = self.enter_terminal(tab_id)?;
        // L'attesa comincia prima dell'invio: la sorgente puo' rispondere subito.
        let watch = {
            let state = lock(&tab.live.state);
            self.afar.watchers.watch(tab_id, text, state.items()).ok_or(AfarError::Busy)?
        };
        deliver(&tab, OutgoingMessage::text(text)).map_err(AfarError::Unavailable)?;
        Ok(watch)
    }

    /// La conversazione di una chat aperta, com'e' adesso.
    pub fn read_from_afar(&self, tab_id: &str) -> Result<Reading, String> {
        let tab = self.live_tab(tab_id)?;
        let state = lock(&tab.live.state);
        let items = state.items();
        let last_reply = items.iter().rev().find_map(|item| match item {
            ChatItem::Assistant { text, .. } if !text.trim().is_empty() => Some(text.clone()),
            _ => None,
        });
        let last_id = items.last().map(ChatItem::id).unwrap_or_default();
        Ok(Reading { last_reply, mark: format!("{}:{last_id}", items.len()) })
    }

    /// La conversazione dice che l'ultimo turno e' finito.
    pub fn is_at_rest(&self, tab_id: &str) -> bool {
        self.live_tab(tab_id).is_ok_and(|tab| lock(&tab.live.state).is_at_rest())
    }

    /// L'agente della chat aperta sa interrompere il turno.
    pub fn can_interrupt(&self, tab_id: &str) -> bool {
        self.live_tab(tab_id).is_ok_and(|tab| tab.features.interrupt)
    }

    /// Le risposte che qualcuno sta aspettando.
    #[cfg(test)]
    pub fn watched_turns(&self) -> usize {
        self.afar.watchers.count()
    }
}
