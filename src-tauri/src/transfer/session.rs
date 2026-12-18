//! I file preparati o aperti, fra l'anteprima e la conferma. Si salva cio' che si e' mostrato e si
//! applica cio' che si e' letto: il contenuto resta qui, l'interfaccia ne conosce solo l'id.

use super::config::Config;
use super::export::Export;
use super::pending::{self, PendingStore};
use crate::automation::lock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const EXPIRED: &str = "l'anteprima non è più valida: ricomincia";

/// Un valore solo, con il suo id: aprirne un altro lo sostituisce.
struct Slot<T>(Mutex<Option<(String, Arc<T>)>>);

impl<T> Slot<T> {
    fn new() -> Self {
        Self(Mutex::new(None))
    }

    fn put(&self, id: String, value: T) {
        *lock(&self.0) = Some((id, Arc::new(value)));
    }

    fn get(&self, id: &str) -> Result<Arc<T>, String> {
        let slot = lock(&self.0);
        slot.as_ref().filter(|(current, _)| current == id).map(|(_, v)| v.clone()).ok_or_else(|| EXPIRED.to_string())
    }

    fn clear(&self) {
        *lock(&self.0) = None;
    }
}

pub struct TransferState {
    pub(super) pending: PendingStore,
    export: Slot<Export>,
    import: Slot<Config>,
    sequence: AtomicU64,
}

impl Default for TransferState {
    fn default() -> Self {
        Self { pending: pending::new_store(), export: Slot::new(), import: Slot::new(), sequence: AtomicU64::new(0) }
    }
}

impl TransferState {
    pub(super) fn next_id(&self) -> String {
        self.sequence.fetch_add(1, Ordering::Relaxed).to_string()
    }

    pub(super) fn keep_export(&self, id: String, export: Export) {
        self.export.put(id, export);
    }

    pub(super) fn export(&self, id: &str) -> Result<Arc<Export>, String> {
        self.export.get(id)
    }

    pub(super) fn keep_import(&self, id: String, config: Config) {
        self.import.put(id, config);
    }

    pub(super) fn import(&self, id: &str) -> Result<Arc<Config>, String> {
        self.import.get(id)
    }

    /// Salvato o applicato: il contenuto non serve piu' in memoria.
    pub(super) fn forget_export(&self) {
        self.export.clear();
    }

    pub(super) fn forget_import(&self) {
        self.import.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_opened_file_can_be_applied() {
        let state = TransferState::default();
        let (first, second) = (state.next_id(), state.next_id());
        state.keep_import(first.clone(), Config::default());
        assert!(state.import(&first).is_ok());
        state.keep_import(second.clone(), Config::default());
        assert!(state.import(&first).is_err() && state.import(&second).is_ok());
        state.forget_import();
        assert!(state.import(&second).is_err());
    }
}
