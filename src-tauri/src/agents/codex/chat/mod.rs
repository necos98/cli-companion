//! Contratto `ChatBridge` di Codex: la sessione di un tab come chat, con
//! l'architettura del "server condiviso".
//!
//! L'app avvia per ogni tab un `codex app-server` privato (`server`,
//! `launch`): il TUI nel terminale (`codex --remote ws://127.0.0.1:<porta>`,
//! riga riscritta da `command`) e la chat (`session`: JSON-RPC su WebSocket,
//! via `rpc`/`ws`) sono due client dello stesso server e quindi della stessa
//! sessione. Un messaggio scritto da una parte compare nell'altra; i permessi
//! si rispondono da qualunque client. Il frontend non parla mai con il server:
//! il token resta nel processo Rust e nell'ambiente del terminale.
//!
//! Il server riceve con `-c` il server MCP e gli hook del profilo
//! `cli-companion`, che il TUI remoto non porta con se' (`overrides`,
//! `trust`): MCP, stato "al lavoro"/"serve a te" e id di sessione per il
//! ripristino continuano a funzionare.
//!
//! `app-server` si dichiara sperimentale e il suo protocollo cambia fra le
//! versioni: la chat si apre solo con le minor provate (`version`), il formato
//! dei messaggi si legge con tolleranza (`wire`, `items`, `mapping`, `history`)
//! e cio' che non si conosce si ignora. In WSL non c'e' chat (task a parte): il
//! terminale parte come sempre con `--no-daemon`.

mod approvals;
mod catalog;
mod command;
mod grants;
mod history;
mod items;
mod launch;
mod mapping;
mod overrides;
mod questions;
mod rpc;
mod server;
mod session;
mod sha1;
#[cfg(test)]
mod tests;
mod trust;
mod version;
mod wire;
mod ws;

use super::Codex;
use crate::agents::{ChatBridge, ChatContext, ChatSession, ChatSink, LaunchContext, LiveControls};
use crate::chat::ChatFeatures;
use serde_json::Value;
use session::CodexChat;

pub(super) use catalog::server_models;
pub(super) use version::is_at_least;

impl ChatBridge for Codex {
    fn interactive_mode(&self) -> Option<crate::agents::PermissionMode> {
        Some(crate::agents::PermissionMode::Bypass)
    }

    /// Permessi e domande rispondono alle richieste del server e `turn/interrupt` ferma il turno.
    fn features(&self) -> ChatFeatures {
        ChatFeatures { permission_reply: true, question_reply: true, interrupt: true, types_in_terminal: false }
    }

    /// Gli hook di Codex non mandano frame della chat: la sorgente e' il server.
    fn hook_frame(&self, _raw: &str) -> Option<Value> {
        None
    }

    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String> {
        let server = launch::open_server(&ctx.tab_id)?;
        Ok(Box::new(CodexChat::start(server, sink)))
    }

    /// Modello, ragionamento e modalita' si cambiano a sessione aperta
    /// (`thread/settings/update`); il sandbox di Windows puo' limitare le modalita'.
    fn live_controls(&self) -> LiveControls {
        LiveControls { model: None, effort: None, mode: None }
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
