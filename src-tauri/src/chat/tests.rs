//! Test della chat: lo stato (logica pura) e l'hub con un agente finto.

use super::model::*;

mod afar;
mod asking;
mod dialogs;
mod hub;
mod launch_book;
mod permissions;
mod question_rules;
mod startup;
mod state;

fn assistant(id: &str, text: &str) -> ChatItem {
    ChatItem::Assistant { id: id.to_string(), text: text.to_string(), streaming: true, truncated: false }
}

fn notice(id: &str) -> ChatItem {
    ChatItem::Notice { id: id.to_string(), level: NoticeLevel::Info, text: format!("avviso {id}") }
}

fn permission(id: &str, options: &[PermissionDecision], state: PermissionState) -> ChatItem {
    ChatItem::Permission {
        id: id.to_string(),
        tool: "edit".to_string(),
        summary: "modifica un file".to_string(),
        resources: vec!["a.txt".to_string()],
        options: options.to_vec(),
        state,
    }
}

fn upsert(item: ChatItem) -> ChatEvent {
    ChatEvent::Upsert { item }
}

fn append(id: &str, delta: &str) -> ChatEvent {
    ChatEvent::AppendText { id: id.to_string(), delta: delta.to_string() }
}

fn remove(id: &str) -> ChatEvent {
    ChatEvent::Remove { id: id.to_string() }
}
