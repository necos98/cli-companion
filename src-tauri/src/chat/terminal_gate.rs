//! Quando si puo' scrivere a un agente senza guardare il suo terminale. Un testo con
//! l'Invio finito in un dialogo aperto lo confermerebbe: qui si ricorda quali tab hanno
//! un dialogo (`dialogs`) e quali hanno una scrittura in corso.
//!
//! Le due cose si escludono: con un dialogo aperto la scrittura dell'app non comincia
//! (`enter`), e l'hook di un permesso, prima di lasciare che l'agente mostri il suo,
//! aspetta che le scritture cominciate siano arrivate nel terminale (`settle`).

use super::dialogs::OpenDialogs;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Ricerche dell'esito di un dialogo dopo un tasto: l'agente lo scrive poco dopo la risposta.
const OUTCOME_CHECKS: u8 = 4;

#[derive(Default)]
struct TabGate {
    /// Su cosa l'agente aspetta una risposta, nel terminale o in una card.
    dialogs: OpenDialogs,
    /// Quante volte cercare ancora l'esito dei dialoghi dopo l'ultimo tasto dell'utente.
    checks: u8,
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
        if tab.dialogs.is_empty() && tab.writes == 0 {
            tabs.remove(tab_id);
        }
    }

    /// Cambia cio' che si sa dei dialoghi del tab.
    pub fn dialogs(&self, tab_id: &str, change: impl FnOnce(&mut OpenDialogs)) {
        self.change(tab_id, |tab| change(&mut tab.dialogs));
    }

    /// L'agente e' fermo su un dialogo di cui non si sa altro, o ha finito il turno.
    #[cfg(test)]
    pub fn set_dialog(&self, tab_id: &str, open: bool) {
        self.dialogs(tab_id, |dialogs| if open { dialogs.ask(None, None) } else { dialogs.turn_over() });
    }

    pub fn has_dialog(&self, tab_id: &str) -> bool {
        self.tabs().get(tab_id).is_some_and(|tab| tab.dialogs.any())
    }

    /// Le chiamate del tab che aspettano l'utente, per cercarne l'esito.
    pub fn asking(&self, tab_id: &str) -> Vec<String> {
        self.tabs().get(tab_id).map(|tab| tab.dialogs.asking_ids()).unwrap_or_default()
    }

    /// L'utente ha premuto un tasto nel terminale: se risponde a un dialogo, l'esito va
    /// cercato fra poco. `true` = bisogna cominciare (altrimenti qualcuno lo cerca gia').
    pub fn typed(&self, tab_id: &str) -> bool {
        let mut tabs = self.tabs();
        let Some(tab) = tabs.get_mut(tab_id).filter(|tab| !tab.dialogs.asking_ids().is_empty()) else { return false };
        std::mem::replace(&mut tab.checks, OUTCOME_CHECKS) == 0
    }

    /// Una ricerca dell'esito e' finita. `true` = va ripetuta.
    pub fn checked(&self, tab_id: &str) -> bool {
        let mut tabs = self.tabs();
        let Some(tab) = tabs.get_mut(tab_id) else { return false };
        let waits = !tab.dialogs.asking_ids().is_empty();
        tab.checks = if waits { tab.checks.saturating_sub(1) } else { 0 };
        tab.checks > 0
    }

    /// Comincia una scrittura nel terminale. `None`: nel tab c'e' un dialogo aperto.
    pub fn enter(self: &Arc<Self>, tab_id: &str) -> Option<Writing> {
        let mut free = false;
        self.change(tab_id, |tab| {
            free = !tab.dialogs.any();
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
