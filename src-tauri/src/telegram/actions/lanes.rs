//! Le file di cio' che va consegnato a una sessione: nella stessa fila un lavoro comincia
//! quando il precedente e' finito, file diverse non si aspettano. I thread li mette chi
//! le usa.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

pub type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub struct Lanes {
    /// I lavori in attesa, per fila. Una fila c'e' finche' qualcuno la sta svolgendo.
    waiting: Mutex<HashMap<String, VecDeque<Job>>>,
}

impl Lanes {
    fn waiting(&self) -> MutexGuard<'_, HashMap<String, VecDeque<Job>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Mette `job` in fila. `true`: la fila era ferma e chi chiama deve svolgerla (`work`).
    #[must_use]
    pub fn join(&self, lane: &str, job: Job) -> bool {
        let mut waiting = self.waiting();
        let idle = !waiting.contains_key(lane);
        waiting.entry(lane.to_string()).or_default().push_back(job);
        idle
    }

    /// Svolge la fila finche' e' vuota, senza lock durante i lavori.
    pub fn work(&self, lane: &str) {
        while let Some(job) = self.next(lane) {
            job();
        }
    }

    fn next(&self, lane: &str) -> Option<Job> {
        let mut waiting = self.waiting();
        let job = waiting.get_mut(lane)?.pop_front();
        if job.is_none() {
            waiting.remove(lane);
        }
        job
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_lane_is_worked_by_one_caller_in_order_and_then_starts_again() {
        let (lanes, done) = (Arc::new(Lanes::default()), Arc::new(Mutex::new(Vec::new())));
        let job = |n: i32| -> Job {
            let done = done.clone();
            Box::new(move || done.lock().unwrap().push(n))
        };
        let late = job(3);
        let within = lanes.clone();
        // Chi arriva mentre la fila e' al lavoro la trova gia' presa, e non si perde.
        let first: Job = Box::new(move || assert!(!within.join("a", late)));
        assert!(lanes.join("a", first));
        assert!(!lanes.join("a", job(1)) && !lanes.join("a", job(2)));
        assert!(lanes.join("b", job(9)), "un'altra fila non aspetta");
        lanes.work("a");
        assert_eq!(*done.lock().unwrap(), [1, 2, 3]);
        assert!(lanes.join("a", job(4)), "svolta, la fila e' di nuovo ferma");
    }
}
