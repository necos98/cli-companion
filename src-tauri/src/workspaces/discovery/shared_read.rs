//! Letture bloccanti con un limite di tempo. Una lettura su una cartella di rete assente
//! non si puo' interrompere: chi la aspetta rinuncia, il suo thread finisce quando il
//! sistema risponde. Finche' gira, una nuova richiesta della stessa chiave aspetta quella
//! invece di avviarne un'altra: premere "Aggiorna" non accumula thread bloccati.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub(super) const NOT_RESPONDING: &str = "la cartella non risponde";

struct Pending<T> {
    outcome: Mutex<Option<T>>,
    done: Condvar,
}

type Running<T> = Arc<Mutex<HashMap<String, Arc<Pending<T>>>>>;

pub(super) struct SharedReads<T> {
    running: Running<T>,
}

impl<T> Default for SharedReads<T> {
    fn default() -> Self {
        Self { running: Arc::default() }
    }
}

impl<T: Clone + Send + 'static> SharedReads<T> {
    /// L'esito di `work`, o di quello gia' in corso per `key`; errore dopo `timeout`.
    pub(super) fn read(
        &self,
        key: &str,
        timeout: Duration,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, String> {
        let pending = self.join_or_start(key, work)?;
        let outcome = pending.outcome.lock().unwrap();
        let (outcome, _) = pending.done.wait_timeout_while(outcome, timeout, |o| o.is_none()).unwrap();
        outcome.clone().ok_or_else(|| NOT_RESPONDING.to_string())
    }

    fn join_or_start(&self, key: &str, work: impl FnOnce() -> T + Send + 'static) -> Result<Arc<Pending<T>>, String> {
        let mut running = self.running.lock().unwrap();
        if let Some(pending) = running.get(key) {
            return Ok(pending.clone());
        }
        let pending = Arc::new(Pending { outcome: Mutex::new(None), done: Condvar::new() });
        let (shared, owned, all) = (pending.clone(), key.to_string(), self.running.clone());
        std::thread::Builder::new()
            .name("project-discovery".to_string())
            .spawn(move || {
                let value = work();
                // Prima si toglie dall'elenco: chi arriva da ora legge di nuovo.
                all.lock().unwrap().remove(&owned);
                *shared.outcome.lock().unwrap() = Some(value);
                shared.done.notify_all();
            })
            .map_err(|e| format!("lettura non avviata: {e}"))?;
        running.insert(key.to_string(), pending.clone());
        Ok(pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// Attesa abbondante: scade solo se il codice e' rotto.
    const LONG: Duration = Duration::from_secs(10);
    const SHORT: Duration = Duration::from_millis(20);

    #[test]
    fn a_finished_read_is_not_reused() {
        let reads = SharedReads::default();
        assert_eq!(reads.read("a", LONG, || 1), Ok(1));
        assert_eq!(reads.read("a", LONG, || 2), Ok(2));
    }

    #[test]
    fn a_stuck_folder_times_out_without_stopping_the_others_or_starting_twice() {
        let reads = SharedReads::default();
        let (release, stuck) = mpsc::channel::<()>();
        let blocked = move || {
            let _ = stuck.recv();
            1
        };
        assert_eq!(reads.read("lenta", SHORT, blocked), Err(NOT_RESPONDING.to_string()));
        assert_eq!(reads.read("veloce", LONG, || 2), Ok(2));
        let second = || panic!("la lettura in corso va riusata");
        assert_eq!(reads.read("lenta", SHORT, second), Err(NOT_RESPONDING.to_string()));
        // Sbloccata, la stessa lettura risponde a chi la sta aspettando.
        std::thread::scope(|s| {
            let waiting = s.spawn(|| reads.read("lenta", LONG, || 1));
            release.send(()).unwrap();
            assert_eq!(waiting.join().unwrap(), Ok(1));
        });
    }
}
