//! Quanto aspettare dopo un errore (puro): il doppio a ogni errore di fila, entro un
//! massimo. Se Telegram chiede un'attesa piu' lunga vale la sua.

use std::time::Duration;

const FIRST: Duration = Duration::from_secs(3);
const MAX: Duration = Duration::from_secs(5 * 60);
/// Tetto all'attesa chiesta da Telegram: oltre sarebbe una risposta anomala.
const REQUESTED_MAX: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Default)]
pub struct Backoff {
    failures: u32,
}

impl Backoff {
    pub fn reset(&mut self) {
        self.failures = 0;
    }

    /// Registra un errore e dice quanto aspettare prima di riprovare.
    pub fn failure(&mut self, requested: Option<Duration>) -> Duration {
        let wait = FIRST.saturating_mul(2u32.saturating_pow(self.failures)).min(MAX);
        self.failures = self.failures.saturating_add(1);
        requested.map_or(wait, |requested| requested.min(REQUESTED_MAX).max(wait))
    }

    /// Errori di fila finora.
    pub fn failures(&self) -> u32 {
        self.failures
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_up_to_five_minutes_and_a_success_resets_it() {
        let mut backoff = Backoff::default();
        let waits: Vec<u64> = (0..9).map(|_| backoff.failure(None).as_secs()).collect();
        assert_eq!(waits, [3, 6, 12, 24, 48, 96, 192, 300, 300]);
        (0..100).for_each(|_| assert_eq!(backoff.failure(None), MAX));
        backoff.reset();
        assert_eq!(backoff.failure(None), FIRST);
    }

    #[test]
    fn the_wait_requested_by_telegram_wins_when_longer_within_an_hour() {
        let mut backoff = Backoff::default();
        assert_eq!(backoff.failure(Some(Duration::from_secs(40))).as_secs(), 40);
        assert_eq!(backoff.failure(Some(Duration::from_secs(1))).as_secs(), 6);
        assert_eq!(backoff.failure(Some(Duration::from_secs(u64::MAX))), REQUESTED_MAX);
    }
}
