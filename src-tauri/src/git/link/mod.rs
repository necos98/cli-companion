//! Collegamento della cartella di un workspace a un repository remoto: uno esistente o uno nuovo su GitHub.
//!
//! Scritture ammesse, tutte nel solo repository della cartella: `.git` in una cartella che non lo ha,
//! `origin`, la configurazione locale dell'account, i riferimenti `origin/*` (fetch). Su GitHub: la
//! creazione di un repository vuoto. Mai checkout, reset, commit, push, modifiche ai file dell'utente,
//! alla configurazione Git globale o all'account attivo di `gh`; mai un token in un file, in un
//! argomento o in un errore.
//!
//! - `commands`: i comandi Tauri; `dto`: i loro tipi; `operations`: un collegamento alla volta, annullabile.
//! - `address`: validazione di indirizzi, proprietari e nomi; indirizzi mostrati senza credenziali.
//! - `inspect`, `state`: la situazione della cartella (repository, `origin`, utente), in sola lettura.
//! - `github`: account, repository, proprietari e creazione con `gh`.
//! - `remote`: prova di accesso e storia del repository remoto.
//! - `connect`: il collegamento; `staging`: quello di una cartella senza Git.
//! - `credentials`: l'account nella configurazione locale; `failure`: gli errori detti all'utente.
//! - `env`: processi e disco (Windows e WSL) dietro `LinkEnv`, sostituibile nei test.

mod address;
mod commands;
mod connect;
mod credentials;
mod dto;
mod env;
mod failure;
mod github;
mod inspect;
mod operations;
mod remote;
mod staging;
mod state;
#[cfg(test)]
mod tests;

pub use commands::*;
pub use operations::LinkOperations;
