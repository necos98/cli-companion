//! L'ordine di fermarsi, dato una volta sola ai thread del collegamento.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

#[derive(Default)]
pub struct StopSignal {
    raised: Mutex<bool>,
    changed: Condvar,
}

impl StopSignal {
    fn flag(&self) -> MutexGuard<'_, bool> {
        self.raised.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn raise(&self) {
        *self.flag() = true;
        self.changed.notify_all();
    }

    /// Aspetta `delay`, o meno se arriva l'ordine. `true` = bisogna fermarsi.
    pub fn wait(&self, delay: Duration) -> bool {
        let result = self.changed.wait_timeout_while(self.flag(), delay, |raised| !*raised);
        *result.unwrap_or_else(PoisonError::into_inner).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_ends_by_itself_or_as_soon_as_the_order_arrives() {
        let stop = StopSignal::default();
        assert!(!stop.wait(Duration::from_millis(1)));
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| stop.wait(Duration::from_secs(3600)));
            stop.raise();
            assert!(waiting.join().unwrap());
        });
        assert!(stop.wait(Duration::ZERO), "l'ordine resta");
    }
}
