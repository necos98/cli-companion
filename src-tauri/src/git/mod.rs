//! Comandi Git di sola lettura per la UI: stato del checkout, storia, branch e
//! dettaglio dei commit di un repository del workspace. Nulla che modifichi il
//! repository (niente fetch, checkout, reset).
//!
//! - `commands`: i comandi Tauri (validano, risolvono il workspace, delegano).
//! - `status`, `log`, `branches`, `commit`: una query ciascuno, con il parsing
//!   dell'output di git in funzioni pure.
//! - `gh`, `pull_requests`, `pr_cache`: la storia delle pull request letta con
//!   GitHub CLI (esecuzione e esiti tipizzati, parsing puro, cache con TTL).
//! - `input`: validazione di repo, riferimenti, hash e percorsi.
//! - `runner`: l'esecuzione di git (stessi timeout e kill dell'automazione,
//!   WSL compreso) dietro il trait `GitRunner`, sostituibile nei test.

mod branches;
mod commands;
mod commit;
mod dto;
mod gh;
mod input;
#[cfg(test)]
mod integration_tests;
mod log;
mod pr_cache;
mod pull_requests;
pub(crate) mod runner;
mod status;
#[cfg(test)]
pub(crate) mod testing;

pub use commands::*;
