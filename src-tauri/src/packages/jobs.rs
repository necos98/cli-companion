//! Lavori lunghi annullabili, uno per posto: un'installazione, una trascrizione.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Il segnale di annullamento di un lavoro, condiviso con chi lo puo' fermare.
#[derive(Debug, Clone, Default)]
struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Posto per un solo lavoro alla volta.
#[derive(Debug, Default)]
pub(crate) struct JobSlot(Mutex<Option<CancelToken>>);

impl JobSlot {
    fn lock(&self) -> MutexGuard<'_, Option<CancelToken>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Occupa il posto; `None` se un altro lavoro e' in corso.
    pub fn try_start(&self) -> Option<Job<'_>> {
        let mut slot = self.lock();
        if slot.is_some() {
            return None;
        }
        Some(self.occupy(&mut slot))
    }

    /// Annulla il lavoro in corso, se c'e', e ne prende il posto.
    pub fn replace(&self) -> Job<'_> {
        let mut slot = self.lock();
        if let Some(previous) = slot.as_ref() {
            previous.cancel();
        }
        self.occupy(&mut slot)
    }

    fn occupy(&self, slot: &mut Option<CancelToken>) -> Job<'_> {
        let token = CancelToken::default();
        *slot = Some(token.clone());
        Job { slot: self, token }
    }

    /// Chiede al lavoro in corso di fermarsi; senza lavori non fa nulla.
    pub fn cancel(&self) {
        if let Some(token) = self.lock().as_ref() {
            token.cancel();
        }
    }

    pub fn is_busy(&self) -> bool {
        self.lock().is_some()
    }
}

/// Un lavoro in corso: libera il posto quando finisce, comunque finisca.
#[derive(Debug)]
pub(crate) struct Job<'a> {
    slot: &'a JobSlot,
    token: CancelToken,
}

impl Job<'_> {
    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        let mut slot = self.slot.lock();
        // Un lavoro gia' sostituito non libera il posto di chi gli e' subentrato.
        if slot.as_ref().is_some_and(|current| Arc::ptr_eq(&current.0, &self.token.0)) {
            *slot = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_job_at_a_time_and_the_slot_is_freed_at_the_end() {
        let slot = JobSlot::default();
        let job = slot.try_start().unwrap();
        assert!(slot.is_busy());
        assert!(slot.try_start().is_none());
        drop(job);
        assert!(!slot.is_busy());
        assert!(slot.try_start().is_some());
    }

    #[test]
    fn cancelling_reaches_only_the_running_job() {
        let slot = JobSlot::default();
        slot.cancel();
        let first = slot.try_start().unwrap();
        assert!(!first.is_cancelled(), "un annullamento a vuoto non colpisce il lavoro dopo");
        slot.cancel();
        assert!(first.is_cancelled());
    }

    #[test]
    fn a_replaced_job_is_cancelled_and_leaves_the_slot_to_the_new_one() {
        let slot = JobSlot::default();
        let old = slot.replace();
        let new = slot.replace();
        assert!(old.is_cancelled() && !new.is_cancelled());
        drop(old);
        assert!(slot.is_busy());
        drop(new);
        assert!(!slot.is_busy());
    }
}
