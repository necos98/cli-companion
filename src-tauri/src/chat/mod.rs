//! Chat unificata: il modello dei messaggi, lo stato normalizzato per tab e
//! l'hub che lo collega alle sessioni degli agenti (contratto `ChatBridge`).
//! Il core non sa quale agente c'e' dietro: parla solo con il contratto.

mod commands;
mod hub;
mod limits;
#[cfg_attr(not(test), expect(dead_code, reason = "nessun adattatore costruisce ancora questi tipi"))]
mod model;
mod normalize;
mod state;
#[cfg(test)]
mod tests;

pub use commands::*;
pub use hub::ChatHub;
pub use model::{ChatCommand, ChatEvent, ChatFeatures, ChatItem};
