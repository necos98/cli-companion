//! Dettatura vocale locale: la voce registrata nel composer della chat diventa
//! testo sul PC, con `whisper.cpp` eseguito come processo separato.
//!
//! - Motore e modelli non stanno nell'installer: si scaricano solo con il consenso
//!   dell'utente, in `<data_dir>/dictation` (`install`), con versione e SHA-256
//!   fissati nel codice (`catalog`) e ricontrollati prima dell'uso (`verify`).
//! - L'audio arriva dal frontend, passa al motore su stdin e non tocca mai il disco;
//!   ne' l'audio ne' il testo finiscono nei log.
//! - Una trascrizione e un'installazione alla volta, annullabili; i processi
//!   sono legati alla vita dell'app.
//!
//! Download, estrazione e impronte sono in `crate::packages`.
//! Le impostazioni sono in `settings`, la cartella su disco in `layout`, il lancio del
//! motore in `engine`, i comandi Tauri in `commands`.

mod audio;
mod catalog;
pub mod commands;
mod engine;
mod install;
mod layout;
mod settings;
mod verify;

#[cfg(test)]
mod testing;

pub use commands::{clean_up_in_background, stop_on_exit, DictationState};
pub(crate) use settings::file;
pub use settings::{load_from_disk, new_store, DictationSettings, DictationStore};
