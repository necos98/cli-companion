//! I collegamenti e i cloni in corso: uno alla volta per repository, annullabili.

use crate::automation::{lock, CancelFlag};
use std::collections::HashMap;
use std::sync::Mutex;

/// Workspace e repository (`"."` = root).
pub(crate) type LinkKey = (String, String);

#[derive(Default)]
pub struct LinkOperations(Mutex<HashMap<LinkKey, CancelFlag>>);

/// Un collegamento in corso: finisce quando il valore viene rilasciato.
pub(crate) struct Running<'a> {
    operations: &'a LinkOperations,
    key: LinkKey,
    pub cancel: CancelFlag,
}

impl LinkOperations {
    /// Errore se lo stesso repository si sta gia' collegando (per esempio per un doppio clic).
    pub(crate) fn begin(&self, key: LinkKey) -> Result<Running<'_>, String> {
        let mut running = lock(&self.0);
        if running.contains_key(&key) {
            return Err("un'operazione su questo repository è già in corso".to_string());
        }
        let cancel = CancelFlag::default();
        running.insert(key.clone(), cancel.clone());
        Ok(Running { operations: self, key, cancel })
    }

    /// Chiede di fermare un collegamento; niente da fare se e' gia' finito.
    pub(crate) fn cancel(&self, key: &LinkKey) {
        if let Some(flag) = lock(&self.0).get(key) {
            flag.cancel();
        }
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        lock(&self.operations.0).remove(&self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(repo: &str) -> LinkKey {
        ("ws".to_string(), repo.to_string())
    }

    #[test]
    fn a_repository_is_linked_once_at_a_time_and_again_when_it_ends() {
        let operations = LinkOperations::default();
        let first = operations.begin(key(".")).unwrap();
        assert!(operations.begin(key(".")).is_err());
        assert!(operations.begin(key("api")).is_ok());
        drop(first);
        assert!(operations.begin(key(".")).is_ok());
    }

    #[test]
    fn cancelling_stops_only_that_repository_and_not_the_next_attempt() {
        let operations = LinkOperations::default();
        operations.cancel(&key("."));
        let (root, api) = (operations.begin(key(".")).unwrap(), operations.begin(key("api")).unwrap());
        operations.cancel(&key("."));
        assert!(root.cancel.is_cancelled() && !api.cancel.is_cancelled());
        drop(root);
        assert!(!operations.begin(key(".")).unwrap().cancel.is_cancelled());
    }
}
