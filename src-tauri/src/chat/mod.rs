//! Chat unificata: il modello dei messaggi, lo stato normalizzato per tab e
//! l'hub che lo collega alle sessioni degli agenti (contratto `ChatBridge`).
//! Il core non sa quale agente c'e' dietro: parla solo con il contratto.

mod commands;
mod hub;
mod limits;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "varianti per domande e automazioni: nessun adattatore le costruisce ancora")
)]
mod model;
mod normalize;
mod permissions;
mod state;
mod terminal;
#[cfg(test)]
mod tests;

pub use commands::*;
pub use hub::ChatHub;
pub use limits::{MAX_ID_BYTES, MAX_ITEMS, MAX_TODO_ITEMS};
pub use model::{
    ChatCommand, ChatEvent, ChatFeatures, ChatItem, ChatOrigin, FileDiff, NoticeLevel, TodoEntry, TodoStatus,
    ToolStatus, TurnOutcome,
};
pub use normalize::cut;
