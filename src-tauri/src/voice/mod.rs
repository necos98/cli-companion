//! Conversazione a voce con l'assistente: ascolto e voce, tutti su questo PC. Solo il testo
//! capito arriva all'assistente, dall'interfaccia. I turni, le interruzioni e le conferme
//! sono in `src/lib/voice`; qui c'e' cio' che il browser non sa fare.
//!
//! - I componenti si scaricano solo con il consenso dell'utente, in `<data_dir>/voice`
//!   (`files`), con versione, SHA-256 e licenza fissate nel codice (`catalog`).
//! - `engine`: il processo che ascolta, con motore e modelli; `session`: lo stesso processo
//!   visto dall'app. Vive solo durante la conversazione.
//! - `speech`: la voce che parla, quella di Windows.
//! - `shortcut`: la scorciatoia globale, facoltativa; `settings`, `commands`.
//!
//! L'audio resta in memoria e il testo non finisce nei log.

mod catalog;
pub mod commands;
pub mod engine;
mod files;
mod session;
mod settings;
mod shortcut;
mod speech;

pub use commands::{close, init, settings_replaced, stop_on_exit, VoiceState};
pub(crate) use settings::file;
#[cfg(test)]
pub use settings::VoiceMode;
pub use settings::{load_from_disk, new_store, VoiceSettings, VoiceStore};
