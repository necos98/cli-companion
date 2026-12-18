//! Quando si puo' scrivere a un agente senza guardare il suo terminale. Un testo con
//! l'Invio finito in un dialogo aperto lo confermerebbe: qui si ricorda quali tab hanno
//! un dialogo e quali hanno una scrittura in corso.
//!
//! Le due cose si escludono: con un dialogo aperto la scrittura da lontano non comincia
//! (`enter`), e l'hook di un permesso, prima di lasciare che l'agente mostri il suo,
//! aspetta che le scritture cominciate siano arrivate nel terminale (`settle`).

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

#[derive(Default)]
struct TabGate {
    /// L'agente aspetta una risposta nel terminale, o in una card.
    dialog: bool,
    /// Scritture cominciate e non ancora arrivate nel terminale.
    writes: usize,
}

#[derive(Default)]
pub(super) struct TerminalGate {
    tabs: Mutex<HashMap<String, TabGate>>,
    written: Condvar,
}

/// Una scrittura in corso: finisce quando si lascia cadere.
pub(super) struct Writing {
    gate: Arc<TerminalGate>,
    tab_id: String,
}

impl Drop for Writing {
    fn drop(&mut self) {
        self.gate.change(&self.tab_id, |tab| tab.writes = tab.writes.saturating_sub(1));
        self.gate.written.notify_all();
    }
}

impl TerminalGate {
    fn tabs(&self) -> MutexGuard<'_, HashMap<String, TabGate>> {
        self.tabs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Un tab senza nulla da ricordare non resta in memoria.
    fn change(&self, tab_id: &str, change: impl FnOnce(&mut TabGate)) {
        let mut tabs = self.tabs();
        let tab = tabs.entry(tab_id.to_string()).or_default();
        change(tab);
        if !tab.dialog && tab.writes == 0 {
            tabs.remove(tab_id);
        }
    }

    pub fn set_dialog(&self, tab_id: &str, open: bool) {
        self.change(tab_id, |tab| tab.dialog = open);
    }

    /// Comincia una scrittura da lontano. `None`: nel tab c'e' un dialogo aperto.
    pub fn enter(self: &Arc<Self>, tab_id: &str) -> Option<Writing> {
        let mut free = false;
        self.change(tab_id, |tab| {
            free = !tab.dialog;
            tab.writes += usize::from(free);
        });
        free.then(|| self.handle(tab_id))
    }

    /// Conta una scrittura gia' decisa (l'Invio che segue un incolla).
    pub fn writing(self: &Arc<Self>, tab_id: &str) -> Writing {
        self.change(tab_id, |tab| tab.writes += 1);
        self.handle(tab_id)
    }

    fn handle(self: &Arc<Self>, tab_id: &str) -> Writing {
        Writing { gate: Arc::clone(self), tab_id: tab_id.to_string() }
    }

    /// Aspetta, al massimo `max`, che nel tab non ci siano scritture in corso.
    /// `false` = tempo scaduto.
    pub fn settle(&self, tab_id: &str, max: Duration) -> bool {
        let busy = |tabs: &mut HashMap<String, TabGate>| tabs.get(tab_id).is_some_and(|tab| tab.writes > 0);
        let (_tabs, timeout) =
            self.written.wait_timeout_while(self.tabs(), max, busy).unwrap_or_else(PoisonError::into_inner);
        !timeout.timed_out()
    }

    /// Quanti tab si ricordano.
    #[cfg(test)]
    pub fn remembered(&self) -> usize {
        self.tabs().len()
    }
}
