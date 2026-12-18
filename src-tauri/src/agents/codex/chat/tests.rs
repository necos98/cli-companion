//! Test della chat di Codex. I messaggi in `tests/fixtures/` sono flussi veri
//! di Codex 0.178.0 (`codex app-server` con un provider finto locale,
//! registrati come descritto da `CLI_COMPANION_CODEX_RPC_LOG`, con i percorsi
//! ripuliti): vanno sostituiti con nuove registrazioni quando si prova una
//! versione nuova. Il server e' finto (`fake_server`) e gira su `127.0.0.1`:
//! nessun processo di Codex.

mod catalog;
mod command;
pub(super) mod fake_server;
mod history;
mod items;
mod mapping;
mod overrides;
mod requests;
mod rpc;
mod session;
mod wire;
mod ws;

use super::mapping::Conversation;
use crate::chat::{ChatEvent, ChatItem};
use serde_json::Value;

/// La cartella di lavoro dei flussi registrati (ripulita dai percorsi veri).
const WORK_DIR: &str = r"C:\work\proj";

/// Le righe di un file registrato (un messaggio JSON per riga).
fn lines(text: &str) -> Vec<Value> {
    text.lines().filter(|line| !line.trim().is_empty()).map(|line| serde_json::from_str(line).expect("JSON")).collect()
}

/// Il thread dei messaggi registrati.
fn thread_of(text: &str) -> String {
    let first = lines(text).into_iter().find_map(|message| message["params"]["threadId"].as_str().map(str::to_string));
    first.expect("un messaggio con threadId")
}

/// Una conversazione che segue il thread dei messaggi registrati.
fn conversation_for(text: &str) -> Conversation {
    let mut conversation = Conversation::new();
    assert!(conversation.follow(&thread_of(text), Some(WORK_DIR)));
    conversation
}

/// Un messaggio registrato applicato a `conversation`: con `id` e `method` e'
/// una richiesta del server, senza `id` una notifica.
fn apply(conversation: &mut Conversation, message: &Value) -> Vec<ChatEvent> {
    let method = message["method"].as_str().unwrap_or_default();
    match message.get("id") {
        Some(id) => conversation.apply_request(id, method, &message["params"]),
        None => conversation.apply_notification(method, &message["params"]),
    }
}

/// Tutti i messaggi registrati applicati a `conversation`.
fn feed(conversation: &mut Conversation, text: &str) -> Vec<ChatEvent> {
    lines(text).iter().flat_map(|message| apply(conversation, message)).collect()
}

fn kinds(items: &[ChatItem]) -> Vec<&'static str> {
    items
        .iter()
        .map(|item| match item {
            ChatItem::User { .. } => "user",
            ChatItem::Assistant { .. } => "assistant",
            ChatItem::Reasoning { .. } => "reasoning",
            ChatItem::Tool { .. } => "tool",
            ChatItem::Permission { .. } => "permission",
            ChatItem::Question { .. } => "question",
            ChatItem::Todo { .. } => "todo",
            ChatItem::Notice { .. } => "notice",
            ChatItem::TurnEnd { .. } => "turn-end",
        })
        .collect()
}
