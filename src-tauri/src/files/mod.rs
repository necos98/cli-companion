//! Tab File: un esplora risorse di sola lettura sulla radice di un repository del
//! workspace o sul worktree di un task. Nulla scrive sul disco.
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
mod testing;
mod viewable;
mod wsl;

pub use commands::*;
