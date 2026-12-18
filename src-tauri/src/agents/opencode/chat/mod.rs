//! Contratto `ChatBridge` di OpenCode: la sessione di un tab come chat, con
//! l'architettura del "server condiviso".
//!
//! L'app avvia per ogni tab un `opencode serve` privato (`server`, `launch`):
//! il TUI nel terminale (`opencode --server <url> --session <id>`, riga
//! riscritta da `command`) e la chat (`session`: HTTP + SSE, via `api`/`http`)
//! sono due client dello stesso server e quindi della stessa sessione. Un
//! messaggio scritto da una parte compare nell'altra; i permessi si
//! rispondono da qualunque client. Il frontend non parla mai con il server:
//! la password resta nel processo Rust e nell'ambiente del terminale.
//!
//! L'API HTTP di OpenCode si dichiara sperimentale: il formato dei messaggi si
//! legge con tolleranza (`wire`, `mapping`, `history`) e gli eventi che non si
//! conoscono si ignorano. In WSL non c'e' chat (task a parte): il terminale
//! parte come sempre con `--standalone`.

mod api;
mod command;
mod diff;
mod forms;
mod history;
mod http;
mod launch;
mod mapping;
mod server;
mod session;
mod sse;
#[cfg(test)]
mod tests;
mod tools;
mod wire;

use super::OpenCode;
use crate::agents::{ChatBridge, ChatContext, ChatSession, ChatSink, LaunchContext};
use crate::chat::ChatFeatures;
use serde_json::Value;
use session::OpenCodeChat;

impl ChatBridge for OpenCode {
    /// Permessi e moduli rispondono al server (`permission/{id}/reply`, `form/{id}/reply`) e
    /// `/interrupt` ferma il turno.
    fn features(&self) -> ChatFeatures {
        ChatFeatures { permission_reply: true, question_reply: true, interrupt: true, types_in_terminal: false }
    }

    /// Il plugin non manda frame della chat: la sorgente e' il server.
    fn hook_frame(&self, _raw: &str) -> Option<Value> {
        None
    }

    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String> {
        let (server, session) = launch::open_server(&ctx.tab_id)?;
        Ok(Box::new(OpenCodeChat::start(server, session, sink)))
    }

    fn prepare_launch(&self, ctx: &LaunchContext) -> Result<Vec<(String, String)>, String> {
        launch::prepare(ctx)
    }

    fn launch_command(&self, tab_id: &str, command: &str) -> Result<String, String> {
        launch::command(tab_id, command)
    }

    fn release_launch(&self, tab_id: &str) {
        launch::release(tab_id);
    }
}
