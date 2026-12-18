//! La conversazione viva di un tab: lo stato, il canale del frontend e chi aspetta una
//! risposta, aggiornati nell'ordine in cui la sorgente parla.

use super::{lock, ChatOutput};
use crate::chat::model::{ChatEvent, ChatItem};
use crate::chat::state::ChatState;
use crate::chat::terminal_gate::TerminalGate;
use crate::chat::turns::TurnWatchers;
use std::sync::{Arc, Mutex};

/// Cio' che serve a chi guida le chat da lontano, condiviso con tutti i tab.
#[derive(Clone, Default)]
pub(super) struct Afar {
    pub gate: Arc<TerminalGate>,
    pub watchers: Arc<TurnWatchers>,
}

/// Stato di un tab condiviso col sink dell'adattatore, che vive su altri thread.
pub(super) struct Live {
    tab_id: String,
    afar: Afar,
    pub state: Mutex<ChatState>,
    /// `None` finche' il primo `Snapshot` non e' partito: niente deve precederlo.
    output: Mutex<Option<ChatOutput>>,
}

impl Live {
    pub(super) fn new(tab_id: String, afar: Afar) -> Self {
        Self { tab_id, afar, state: Mutex::default(), output: Mutex::new(None) }
    }

    /// Applica un evento della sorgente e inoltra il risultato. L'inoltro avviene
    /// col lock dello stato in mano: e' quello che mantiene l'ordine fra thread
    /// diversi, e l'invio sul canale non blocca.
    pub(super) fn dispatch(&self, event: ChatEvent) {
        let mut state = lock(&self.state);
        let events = state.apply(event);
        self.tell_watchers(&state, &events);
        self.forward(events);
    }

    /// Aggiorna chi aspetta una risposta: solo memoria, non blocca e non tocca il canale.
    fn tell_watchers(&self, state: &ChatState, events: &[ChatEvent]) {
        let turn_over = |event: &ChatEvent| matches!(event, ChatEvent::Upsert { item: ChatItem::TurnEnd { .. } });
        if events.iter().any(turn_over) {
            // Con il turno finisce anche il dialogo che lo fermava.
            self.afar.gate.set_dialog(&self.tab_id, false);
        }
        self.afar.watchers.see(&self.tab_id, state.items(), events);
    }

    /// Da chiamare con il lock dello stato in mano.
    fn forward(&self, events: Vec<ChatEvent>) {
        let Some(output) = lock(&self.output).clone() else { return };
        events.into_iter().for_each(|event| output(event));
    }

    /// Il nuovo canale sostituisce il vecchio e riceve subito lo stato attuale.
    pub(super) fn attach(&self, output: ChatOutput) {
        let state = lock(&self.state);
        *lock(&self.output) = Some(Arc::clone(&output));
        output(state.snapshot());
        if let Some(event) = state.usage_update() {
            output(event);
        }
    }
}
