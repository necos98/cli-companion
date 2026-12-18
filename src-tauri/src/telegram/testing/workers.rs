//! I thread su cui l'app finta esegue le azioni. Di solito le azioni finiscono subito; un
//! test puo' trattenerle e farle partire dopo, nell'ordine peggiore.

use std::sync::Mutex;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub struct Workers {
    /// Le azioni trattenute; `None`: si eseguono subito, sul thread che le chiede.
    held: Mutex<Option<Vec<Job>>>,
}

impl Workers {
    pub fn run(&self, job: Job) {
        let mut held = self.held.lock().unwrap();
        match held.as_mut() {
            Some(jobs) => jobs.push(job),
            None => {
                drop(held);
                job();
            }
        }
    }

    /// Da qui in poi le azioni aspettano `release_newest_first`: i thread dell'app sono lenti.
    pub fn hold(&self) {
        self.held.lock().unwrap().get_or_insert_default();
    }

    /// Esegue le azioni trattenute, e quelle che ne nascono, su altri thread: una alla volta,
    /// prima l'ultima arrivata. E' l'ordine che l'app vera non esclude.
    pub fn release_newest_first(&self) {
        while let Some(job) = self.newest() {
            std::thread::spawn(job).join().unwrap();
        }
    }

    fn newest(&self) -> Option<Job> {
        self.held.lock().unwrap().as_mut().and_then(Vec::pop)
    }
}
