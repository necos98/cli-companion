//! Chat unificata: il modello dei messaggi, lo stato normalizzato per tab e
//! l'hub che lo collega alle sessioni degli agenti (contratto `ChatBridge`).
//! Il core non sa quale agente c'e' dietro: parla solo con il contratto.

mod commands;
mod controls;
mod hub;
mod launch;
mod launch_book;
mod limits;
mod model;
mod normalize;
pub(crate) mod outgoing;
mod permissions;
mod remote;
mod state;
mod terminal;
#[cfg(test)]
mod tests;

pub use commands::*;
pub use hub::ChatHub;
pub use launch::*;
pub use limits::{MAX_ID_BYTES, MAX_ITEMS, MAX_TODO_ITEMS};
pub use model::{
    ChatCommand, ChatEvent, ChatFeatures, ChatItem, ChatOrigin, ChatSessionUsage, ChatUsage, FileDiff, NoticeLevel,
    PermissionDecision, PermissionState, TodoEntry, TodoStatus, ToolStatus, TurnOutcome,
};
pub use normalize::cut;
pub use outgoing::OutgoingMessage;
#[cfg(test)]
pub use permissions::PermissionPrompt;
pub use remote::{HeldOutcome, HeldPermission, RemoteApprover, RemoteDecision};
