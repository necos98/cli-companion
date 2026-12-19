//! L'assistente: un interlocutore unico a cui chiedere con parole proprie cosa succede e
//! cosa fare nell'app. Risponde una sessione dedicata di un agente (contratto `assistant`)
//! che ha solo gli strumenti di questo modulo. Cio' che tocca un agente diventa una
//! richiesta, e la esegue l'app solo dopo la conferma dell'utente.
//!
//! Logica pura:
//! - `names`: da un nome detto a quello vero; `requests`: le richieste aperte;
//! - `summary`, `outline`: in due frasi, cosa fara' un task proposto;
//! - `events`, `journal`: la conversazione e i suoi cambiamenti;
//! - `prompt`: cosa legge il modello; `problems`: i problemi detti all'utente.
//!
//! Sopra la porta (`port`), con un'app finta nei test:
//! - `tools`: gli strumenti; `decisions`: le azioni da confermare; `restore`: quella sui workspace archiviati;
//! - `service`, `state`: domande e risposte; `session`: la vita del processo;
//! - `desk`: le chiamate del modello e le conferme dell'utente;
//! - `announce`: le proposte che l'app annuncia da sola a chi sta parlando con l'assistente.
//!
//! Effetti: `process`, `settings`, `ui` (cio' che sa fare solo l'interfaccia), `app`, `commands`.

mod announce;
mod app;
mod commands;
mod decisions;
mod desk;
mod events;
mod journal;
mod names;
mod outline;
mod port;
mod problems;
mod process;
mod prompt;
mod requests;
mod restore;
mod service;
mod session;
mod settings;
mod state;
mod summary;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
mod tools;
mod ui;

pub use app::{close, init};
pub use commands::*;
pub use settings::{load_from_disk, new_store};
pub use tools::{MESSAGE_MAX, NAME_MAX};
pub use ui::UiCalls;

use std::sync::{Mutex, MutexGuard, PoisonError};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
