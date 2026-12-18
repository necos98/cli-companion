//! Chi osserva cio' che succede nelle code senza che `automation` lo conosca: si
//! registra una volta all'avvio, come la sorgente dei task del Progetto.

use crate::board::BoardView;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

/// Le chiamate arrivano sotto i lock dell'automazione: devono essere brevi, senza
/// rete, e non tornare nell'automazione.
pub trait ActivityObserver: Send + Sync {
    /// Una vista nuova della board, nell'ordine delle revisioni.
    fn board_changed(&self, view: &BoardView);
    /// Un agente ha proposto modifiche al Progetto del workspace.
    fn project_proposed(&self, ws_id: &str, reason: &str);
}

/// Stato Tauri: l'osservatore, se registrato.
#[derive(Default)]
pub struct ObserverSlot(OnceLock<Box<dyn ActivityObserver>>);

/// Registra l'osservatore (una volta, all'avvio).
pub fn set_observer(app: &AppHandle, observer: Box<dyn ActivityObserver>) {
    if app.state::<ObserverSlot>().0.set(observer).is_err() {
        log::warn!("automazione: osservatore gia' registrato, tengo il primo");
    }
}

/// Esegue `f` sull'osservatore, se c'e'.
pub(super) fn notify(app: &AppHandle, f: impl FnOnce(&dyn ActivityObserver)) {
    if let Some(observer) = app.state::<ObserverSlot>().0.get() {
        f(observer.as_ref());
    }
}
