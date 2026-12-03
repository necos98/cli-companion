//! Ricostruzione del testo di una risposta dai gruppi di righe di
//! `MessageDisplay`, che arrivano asincroni: fuori ordine, ripetuti o con buchi.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};

/// Messaggi seguiti insieme: oltre, si scartano i piu' vecchi.
const MAX_MESSAGES: usize = 32;
/// Byte di testo accettati per messaggio: oltre, i gruppi si ignorano.
const MAX_MESSAGE_BYTES: usize = 256 * 1024;

/// Il testo di un messaggio dopo un gruppo di righe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Message {
    pub id: String,
    pub text: String,
    pub streaming: bool,
}

struct Tracked {
    id: String,
    parts: BTreeMap<u32, String>,
    bytes: usize,
    /// L'ultimo gruppo e' arrivato.
    last_seen: bool,
    /// La risposta e' definitiva (Stop o interruzione): niente piu' gruppi.
    closed: bool,
}

impl Tracked {
    /// I gruppi consecutivi a partire dal primo: un buco ferma il testo.
    fn text(&self) -> String {
        let run = self.parts.iter().zip(0u32..).take_while(|((index, _), expected)| *index == expected);
        run.map(|((_, delta), _)| delta.as_str()).collect()
    }

    fn message(&self) -> Message {
        Message { id: self.id.clone(), text: self.text(), streaming: !self.last_seen && !self.closed }
    }
}

#[derive(Default)]
pub(super) struct Assembler {
    messages: VecDeque<Tracked>,
}

impl Assembler {
    /// Aggiunge un gruppo di righe; ritorna il messaggio aggiornato, se c'e'
    /// qualcosa da mostrare. Un indice ripetuto vale una volta.
    pub fn push(&mut self, id: &str, index: u32, delta: &str, last: bool) -> Option<Message> {
        let at = match self.messages.iter().position(|m| m.id == id) {
            Some(at) => at,
            None => {
                if self.messages.len() >= MAX_MESSAGES {
                    self.messages.pop_front();
                }
                self.messages.push_back(Tracked {
                    id: id.to_string(),
                    parts: BTreeMap::new(),
                    bytes: 0,
                    last_seen: false,
                    closed: false,
                });
                self.messages.len() - 1
            }
        };
        let tracked = &mut self.messages[at];
        if tracked.closed || tracked.bytes + delta.len() > MAX_MESSAGE_BYTES {
            return None;
        }
        if let Entry::Vacant(slot) = tracked.parts.entry(index) {
            slot.insert(delta.to_string());
            tracked.bytes += delta.len();
        }
        tracked.last_seen |= last;
        let message = tracked.message();
        (!message.text.is_empty()).then_some(message)
    }

    /// Chiude tutti i messaggi aperti (fine del turno): ritorna quelli che
    /// avevano testo, ormai non piu' in streaming.
    pub fn close_all(&mut self) -> Vec<Message> {
        let mut closed = Vec::new();
        for tracked in self.messages.iter_mut().filter(|m| !m.closed) {
            tracked.closed = true;
            let message = tracked.message();
            if !message.text.is_empty() {
                closed.push(message);
            }
        }
        closed
    }
}
