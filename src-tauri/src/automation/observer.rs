//! Chi osserva cio' che succede nelle code senza che `automation` lo conosca: si
//! registra all'avvio, come la sorgente dei task del Progetto.

use crate::board::BoardView;
use std::sync::{PoisonError, RwLock};
use tauri::{AppHandle, Manager};

/// Le chiamate arrivano sotto i lock dell'automazione: devono essere brevi, senza
/// rete, e non tornare nell'automazione.
pub trait ActivityObserver: Send + Sync {
    /// Una vista nuova della board, nell'ordine delle revisioni.
    fn board_changed(&self, view: &BoardView);
    /// Un agente ha proposto modifiche al Progetto del workspace.
    fn project_proposed(&self, _ws_id: &str, _reason: &str) {}
}

/// Stato Tauri: gli osservatori, nell'ordine in cui si sono registrati.
#[derive(Default)]
pub struct Observers(RwLock<Vec<Box<dyn ActivityObserver>>>);

impl Observers {
    fn add(&self, observer: Box<dyn ActivityObserver>) {
        self.0.write().unwrap_or_else(PoisonError::into_inner).push(observer);
    }

    fn each(&self, f: impl Fn(&dyn ActivityObserver)) {
        for observer in self.0.read().unwrap_or_else(PoisonError::into_inner).iter() {
            f(observer.as_ref());
        }
    }
}

/// Registra un osservatore, all'avvio.
pub fn add_observer(app: &AppHandle, observer: Box<dyn ActivityObserver>) {
    app.state::<Observers>().add(observer);
}

/// Esegue `f` su ogni osservatore.
pub(super) fn notify(app: &AppHandle, f: impl Fn(&dyn ActivityObserver)) {
    app.state::<Observers>().each(f);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{AgentGate, Board};
    use std::sync::{Arc, Mutex};

    struct Recorder(&'static str, Arc<Mutex<Vec<String>>>);

    impl ActivityObserver for Recorder {
        fn board_changed(&self, view: &BoardView) {
            self.1.lock().unwrap().push(format!("{} {}", self.0, view.workspace_id));
        }
    }

    #[test]
    fn every_observer_is_told() {
        let (observers, told) = (Observers::default(), Arc::default());
        for name in ["primo", "secondo"] {
            observers.add(Box::new(Recorder(name, Arc::clone(&told))));
        }
        let view = Board::new("ws-1").view_with(None, false, &AgentGate::default());
        observers.each(|observer| observer.board_changed(&view));
        assert_eq!(*told.lock().unwrap(), ["primo ws-1", "secondo ws-1"]);
    }
}
