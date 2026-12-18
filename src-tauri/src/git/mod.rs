//! Comandi Git per la UI, quasi tutti di sola lettura: stato del checkout, storia, branch e
//! dettaglio dei commit di un repository del workspace. Le uniche
//! scritture sono la consegna dal pannello della sessione (`publish`: commit, push,
//! pull request); niente fetch, checkout, reset.
//!
//! - `commands`: i comandi Tauri (validano, risolvono il workspace, delegano).
//! - `status`, `log`, `branches`, `commit`: una query ciascuno, con il parsing
//!   dell'output di git in funzioni pure.
//! - `gh`, `pull_requests`, `pr_cache`: la storia delle pull request letta con
//!   GitHub CLI (esecuzione e esiti tipizzati, parsing puro, cache con TTL).
//! - `identity`, `gh_accounts`, `workspace_identities`: l'identita' git dei repository di un workspace
//!   e il login GitHub che se ne ricava (mai token; l'email non esce dal backend).
//! - `input`: validazione di repo, riferimenti, hash e percorsi.
//! - `runner`: l'esecuzione di git (stessi timeout e kill dell'automazione,
//!   WSL compreso) dietro il trait `GitRunner`, sostituibile nei test.

mod branches;
mod commands;
mod commit;
mod dto;
mod gh;
mod gh_accounts;
mod identity;
mod input;
#[cfg(test)]
mod integration_tests;
mod log;
mod pr_cache;
mod publish;
mod pull_requests;
pub(crate) mod runner;
mod status;
#[cfg(test)]
pub(crate) mod testing;
mod workspace_identities;

pub use commands::*;
pub use publish::*;
