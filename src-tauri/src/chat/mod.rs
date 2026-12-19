//! Chat unificata: il modello dei messaggi, lo stato normalizzato per tab e
//! l'hub che lo collega alle sessioni degli agenti (contratto `ChatBridge`).
//! Il core non sa quale agente c'e' dietro: parla solo con il contratto.

mod commands;
mod controls;
mod dialog_watch;
mod dialogs;
mod held;
mod hub;
mod launch;
mod launch_book;
mod limits;
mod model;
mod normalize;
mod opening;
pub(crate) mod outgoing;
mod permissions;
mod question;
mod question_commands;
mod question_rules;
mod remote;
mod sessions;
mod startup;
mod startup_commands;
mod state;
mod terminal;
mod terminal_gate;
#[cfg(test)]
mod tests;
mod turns;

pub use commands::*;
pub use dialog_watch::on_terminal_input;
pub use hub::{AfarError, ChatHub, Reading};
pub use launch::*;
pub use limits::{MAX_ID_BYTES, MAX_ITEMS, MAX_TODO_ITEMS};
pub use model::{
    ChatCommand, ChatEvent, ChatFeatures, ChatItem, ChatOrigin, ChatSessionUsage, ChatUsage, FileDiff, NoticeLevel,
    PermissionDecision, PermissionState, TodoEntry, TodoStatus, ToolStatus, TurnOutcome,
};
pub use normalize::{cut, permission_is_shown_whole};
pub use opening::open_unattended;
pub use outgoing::OutgoingMessage;
#[cfg(test)]
pub use permissions::PermissionPrompt;
pub use question::{
    question_card_id, QuestionAnswer, QuestionField, QuestionInput, QuestionKind, QuestionOption, QuestionReply,
    QuestionRequest, QuestionState, TextFormat,
};
pub use question_commands::*;
pub use question_rules::{check_request, looks_secret};
pub use remote::{HeldOutcome, HeldPermission, RemoteApprover, RemoteDecision};
pub use sessions::*;
#[cfg(test)]
pub use startup::{ChatStartup, StartupProbe};
pub use startup_commands::*;
pub use turns::{TurnReply, TurnWatch, WatchCancel, WatchEnd, WatchLimits};
