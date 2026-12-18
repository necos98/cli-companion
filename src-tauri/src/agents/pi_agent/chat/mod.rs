//! Contratto `ChatBridge` di Pi: la sessione del TUI mostrata come chat.
//!
//! Architettura "specchio dall'estensione": l'estensione di cli-companion
//! gira dentro il processo del TUI, riceve gli eventi della sessione
//! (`message_update` con i delta, `tool_execution_*`, `agent_settled`...) e li
//! manda a un processo ponte (`cli-companion --chat-bridge pi-agent`, `relay`)
//! su stdin; dal suo stdout riceve i comandi della chat (`pi.sendUserMessage`,
//! `ctx.abort()`). Il ponte apre una porta su 127.0.0.1 e la annuncia all'app
//! con il segreto del tab; la chat del tab vi si collega (`session`, `link`)
//! e traduce gli eventi in elementi (`mapping`). Il ponte e' un exe dell'host
//! dell'app (in WSL lo lancia l'interop, come `--notify`), quindi nessun
//! socket parte da Node e la porta e' sempre sul loopback dell'app.
//!
//! Pi non chiede permessi: nessuna card. I dialoghi delle estensioni
//! (`ctx.ui.*`) restano nel terminale e la chat li segnala come domanda.

mod frame;
mod link;
mod mapping;
mod protocol;
mod relay;
mod session;
#[cfg(test)]
mod tests;
mod tools;

use super::PiAgent;
use crate::agents::{ChatBridge, ChatContext, ChatSession, ChatSink, ChatUplink};
use crate::chat::ChatFeatures;
use protocol::LinkFrame;
use serde_json::Value;
use session::PiChat;

impl ChatBridge for PiAgent {
    /// Si interrompe con `ctx.abort()`; niente permessi da rispondere.
    fn features(&self) -> ChatFeatures {
        ChatFeatures { permission_reply: false, question_reply: false, interrupt: true, types_in_terminal: false }
    }

    /// Pi non usa gli hook di `--notify chat`: l'unico frame e' l'`hello` del
    /// ponte, che qui si convalida (porta e chiave ben formate).
    fn hook_frame(&self, raw: &str) -> Option<Value> {
        let value: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
        serde_json::to_value(LinkFrame::parse(&value)?).ok()
    }

    /// Il terminale non serve: la sessione si legge dal ponte, che si annuncia da solo.
    fn open(&self, _ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String> {
        Ok(Box::new(PiChat::new(sink)))
    }

    fn relay(&self, uplink: &dyn ChatUplink) -> Result<(), String> {
        relay::run(uplink)
    }
}
