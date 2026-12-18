//! La configurazione dell'app in un file solo, per ritrovarla su un altro PC (vedi docs/DESIGN.MD).
//!
//! - `data_files`: ogni file della cartella dati, incluso o escluso (un test obbliga a dichiararlo);
//! - `config`: la configurazione in memoria, gli store che la contengono;
//! - `bundle`: il formato del file, letto come input non fidato;
//! - `suspects`: possibili segreti nei testi scritti dall'utente;
//! - `export`: cosa si salva, con l'anteprima;
//! - `places`: cartelle di un altro PC riportate a quelle di questo;
//! - `plan`: l'esito di ogni workspace; `preview`: cio' che si mostra prima di applicare;
//! - `merge`: la configurazione che risulta dall'import, pura;
//! - `backup`, `apply`: scrittura tutto-o-niente, con ripristino anche dopo una chiusura a meta';
//! - `pending`: i workspace importati che aspettano la loro cartella;
//! - `session`: i file aperti fra l'anteprima e l'applicazione; `commands`: comandi Tauri.
//!
//! L'import scrive solo configurazione: non esegue comandi e non avvia task, agenti o terminali.

mod apply;
mod backup;
mod bundle;
pub mod commands;
mod config;
mod data_files;
mod export;
mod merge;
mod parallel;
mod pending;
mod places;
mod plan;
mod preview;
mod session;
mod suspects;
#[cfg(test)]
mod tests;

pub use backup::recover_at_startup;
pub use pending::load_from_disk as load_pending_from_disk;
pub use session::TransferState;
