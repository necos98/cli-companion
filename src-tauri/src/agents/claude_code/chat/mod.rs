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
mod outcomes;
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
use crate::agents::{ChatBridge, ChatContext, ChatSession, ChatSink, LiveControls, PermissionMode};
use crate::chat::ChatFeatures;
use serde_json::Value;
use session::ClaudeChat;

impl ChatBridge for ClaudeCode {
    /// A permessi e domande si risponde dalle card che l'hub crea per i loro
    /// hook (vedi `HookEvents::permission_output` e `question_output`).
    fn features(&self) -> ChatFeatures {
        ChatFeatures { permission_reply: true, question_reply: true, interrupt: true, types_in_terminal: true }
    }

    fn hook_frame(&self, raw: &str) -> Option<Value> {
        frame::from_hook_stdin(raw)
    }

    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String> {
        Ok(Box::new(ClaudeChat::new(ctx, sink)))
    }

    /// Modello e ragionamento si cambiano con i comandi `/model` e `/effort`,
    /// che il terminale esegue anche mentre l'agente lavora. La modalita' no:
    /// nel terminale si cambia solo ciclando con Maiusc+Tab, e l'app non sa da
    /// quale si parte.
    fn live_controls(&self) -> LiveControls {
        LiveControls { model: None, effort: None, mode: Some(MODE_ONLY_IN_TERMINAL) }
    }

    /// I tab interattivi partono con `--dangerously-skip-permissions` (`INTERACTIVE_COMMAND`).
    fn interactive_mode(&self) -> Option<PermissionMode> {
        Some(PermissionMode::Bypass)
    }
}

const MODE_ONLY_IN_TERMINAL: &str = "Claude Code cambia modalità solo nel terminale, con Maiusc+Tab";
