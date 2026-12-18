//! Progetti non ancora collegati: le sottocartelle dirette delle cartelle di ricerca
//! che non sono gia' un workspace, proposte da "Nuovo workspace".
//!
//! - `folders`: le cartelle di ricerca (scelte dall'utente o ricavate dai workspace);
//! - `disk`: lettura di una cartella (sola lettura, nessun comando Git, un livello);
//! - `shared_read`: letture con un limite di tempo, mai doppie sulla stessa cartella;
//! - `new_projects`: dal contenuto del disco a cio' che si propone;
//! - `commands`: comandi Tauri e stato dell'app.

mod commands;
mod disk;
mod folders;
mod new_projects;
mod shared_read;

pub use commands::*;
pub(crate) use folders::{SavedFolders, SEARCH_FOLDERS_FILE};
