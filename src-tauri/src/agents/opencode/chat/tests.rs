//! Test della chat di OpenCode. Gli eventi sono nella forma dell'esperimento
//! 7.1 di `docs/analisi/chat-unificata.md` (OpenCode 2.4.0): le fixture in
//! `tests/fixtures/` vanno sostituite con registrazioni vere dello stesso
//! flusso (`CLI_COMPANION_OPENCODE_SSE_LOG`, solo build di sviluppo) quando se ne hanno. Il server e'
//! finto (`fake_server`) e gira su `127.0.0.1`: nessun processo di OpenCode.

mod api;
mod command;
pub(super) mod fake_server;
mod forms;
mod history;
mod http;
mod mapping;
mod server;
mod session;
mod sse;

use super::mapping::Conversation;
use super::sse::SseParser;
use super::wire::parse_event;
use crate::chat::{ChatEvent, ChatItem};

/// Gli eventi di un flusso SSE (testo come lo manda il server) applicati a `conversation`.
fn feed(conversation: &mut Conversation, stream: &str) -> Vec<ChatEvent> {
    let mut parser = SseParser::default();
    parser.feed(stream.as_bytes()).iter().filter_map(parse_event).flat_map(|event| conversation.apply(&event)).collect()
}

/// Un evento solo, scritto come JSON, applicato a `conversation`.
fn apply_json(conversation: &mut Conversation, json: &str) -> Vec<ChatEvent> {
    feed(conversation, &format!("data: {json}\n\n"))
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
