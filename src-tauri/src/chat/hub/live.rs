//! La conversazione viva di un tab: lo stato, il canale del frontend e chi aspetta una
//! risposta, aggiornati nell'ordine in cui la sorgente parla.

use super::{lock, ChatOutput};
use crate::chat::dialogs::OpenDialogs;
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
    /// La chat scrive nel terminale: un dialogo aperto la ferma.
    types_in_terminal: bool,
    /// Se il frontend sa di un dialogo aperto.
    dialog_told: Mutex<bool>,
}

impl Live {
    pub(super) fn new(tab_id: String, afar: Afar, types_in_terminal: bool) -> Self {
        Self {
            tab_id,
            afar,
            state: Mutex::default(),
            output: Mutex::new(None),
            types_in_terminal,
            dialog_told: Mutex::default(),
        }
    }

    /// Applica un evento della sorgente e inoltra il risultato. L'inoltro avviene
    /// col lock dello stato in mano: e' quello che mantiene l'ordine fra thread
    /// diversi, e l'invio sul canale non blocca.
    pub(super) fn dispatch(&self, event: ChatEvent) {
        let mut state = lock(&self.state);
        let events = state.apply(event);
        let turn_over = self.tell_watchers(&state, &events);
        self.forward(events);
        if turn_over {
            self.publish_dialog(&state);
        }
    }

    /// Dice al frontend se un dialogo e' aperto, se non lo sa gia'.
    pub(super) fn tell_dialog(&self) {
        self.publish_dialog(&lock(&self.state));
    }

    fn has_dialog(&self) -> bool {
        self.types_in_terminal && self.afar.gate.has_dialog(&self.tab_id)
    }

    /// Con il lock dello stato in mano: chi pubblica per ultimo legge la situazione attuale.
    fn publish_dialog(&self, _state: &ChatState) {
        let open = self.has_dialog();
        let told = std::mem::replace(&mut *lock(&self.dialog_told), open);
        if told != open {
            self.forward(vec![ChatEvent::DialogChanged { open }]);
        }
    }

    /// Aggiorna chi aspetta una risposta: solo memoria, non blocca e non tocca il canale.
    /// `true` = il turno e' finito.
    fn tell_watchers(&self, state: &ChatState, events: &[ChatEvent]) -> bool {
        let is_turn_end = |event: &ChatEvent| matches!(event, ChatEvent::Upsert { item: ChatItem::TurnEnd { .. } });
        let turn_over = events.iter().any(is_turn_end);
        if turn_over {
            // Con il turno finisce anche il dialogo che lo fermava.
            self.afar.gate.dialogs(&self.tab_id, OpenDialogs::turn_over);
        }
        self.afar.watchers.see(&self.tab_id, state.items(), events);
        turn_over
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
        let open = self.has_dialog();
        *lock(&self.dialog_told) = open;
        if open {
            output(ChatEvent::DialogChanged { open });
        }
    }
}
