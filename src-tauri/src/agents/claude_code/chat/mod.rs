//! Contratto `ChatBridge` di Claude Code: la conversazione di un tab come chat.
//!
//! La sorgente sono gli hook del plugin (`--notify chat claude-code`): ogni
//! hook diventa un frame compatto (`frame`) che l'app trasforma in elementi
//! (`mapping`). Il testo vivo arriva da `MessageDisplay`; il transcript JSONL
//! si legge una volta sola, all'apertura, per la storia (`transcript`).

mod bound;
mod diff;
mod frame;
mod mapping;
mod messages;
mod session;
#[cfg(test)]
mod tests;
mod todo;
mod tool_text;
mod tools;
mod transcript;
mod transcript_file;
mod transcript_lines;

use super::ClaudeCode;
use crate::agents::{ChatBridge, ChatContext, ChatSession, ChatSink};
use crate::chat::ChatFeatures;
use serde_json::Value;
use session::ClaudeChat;

impl ChatBridge for ClaudeCode {
    /// I permessi si rispondono dalle card che l'hub crea per il
    /// `PermissionRequest` hook (vedi `HookEvents::permission_output`).
    fn features(&self) -> ChatFeatures {
        ChatFeatures { permission_reply: true, interrupt: true }
    }

    fn hook_frame(&self, raw: &str) -> Option<Value> {
        frame::from_hook_stdin(raw)
    }

    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String> {
        Ok(Box::new(ClaudeChat::new(ctx, sink)))
    }
}
