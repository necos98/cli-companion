//! Tab File: un esplora risorse sulla radice di un repository del workspace o sul
//! worktree di un task, con l'editor. Solo `files_write` (vedi `write`) scrive sul disco.
//!
//! - `commands`: i comandi Tauri (risolvono workspace e radice, validano, delegano).
//! - `path`: validazione lessicale dei percorsi relativi e verifica che il percorso
//!   reale resti dentro la radice (symlink compresi); `.git` e `.worktrees` mai raggiungibili.
//! - `root`: la radice (la root o un repository configurato o rilevato del workspace, contenuto
//!   nel workspace reale, oppure il worktree di un task) e la risoluzione di un percorso al suo interno.
//! - `fs`: il confine con il disco (`FileSystem`), con `local` (Windows, `std::fs`) e
//!   `wsl` (script `sh` costanti con i percorsi come argomenti) e, nei test, un'implementazione finta.
//! - `list`, `content`, `status`, `ignored`, `open`: una funzionalita' ciascuno, con la
//!   logica in funzioni pure (ordine e tetti, classificazione, parsing di
//!   `git status`, insieme degli ignorati, percorso per Esplora risorse).
//! - `viewable`: l'allowlist dei tipi di file che si possono aprire con l'app predefinita.
//! - `write`, `text`: il salvataggio dell'editor (percorso dentro la radice, conflitto se il
//!   file e' cambiato, scrittura atomica) e impronta, fine riga e BOM del testo.
//!
//! Confine, percorsi, radice e script WSL sono riesportati per `crate::favicon`; il confine anche per `crate::git`.

mod commands;
mod content;
mod dto;
mod fs;
mod ignored;
#[cfg(test)]
mod integration_tests;
mod list;
mod local;
mod open;
mod path;
mod root;
mod status;
#[cfg(test)]
pub(crate) mod testing;
mod text;
mod viewable;
mod write;
mod wsl;

pub use commands::*;
pub(crate) use dto::FilesRoot;

// Il confine con il disco e le verifiche dei percorsi servono anche alla ricerca della
// favicon del workspace (`crate::favicon`), che legge dentro la radice con le stesse regole, e ai
// cloni (`crate::git`), che seguono i collegamenti prima di scrivere.
pub(crate) use fs::{for_workspace, FileSystem, RawBody};
pub(crate) use local::LocalFileSystem;
pub(crate) use path::{rel_path, segments_within};
pub(crate) use root::Root;
#[cfg(test)]
pub(crate) use testing::{dir_link, FakeFileSystem, TempDir};
pub(crate) use wsl::run_script;
