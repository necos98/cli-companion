//! Test della chat di Claude Code: frame, mappatura, transcript e sessione.
//! Gli stdin degli hook e le righe del transcript sono della forma reale di
//! Claude Code 2.1.x.

use super::frame::{from_hook_stdin, HookFrame};
use crate::chat::{ChatEvent, ChatItem};
use serde_json::{json, Value};

mod frame;
mod mapping;
mod session;
mod transcript;

/// Lo stdin di un hook: i campi comuni piu' quelli dell'evento.
fn stdin(event: &str, fields: Value) -> String {
    let mut v = json!({
        "session_id": "s1",
        "prompt_id": "p1",
        "transcript_path": "C:/Users/me/.claude/projects/proj/s1.jsonl",
        "cwd": "C:/proj",
        "permission_mode": "default",
        "hook_event_name": event,
    });
    v.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    v.to_string()
}

/// Il frame di un hook, com'e' arrivato all'app.
fn frame_of(event: &str, fields: Value) -> HookFrame {
    let wire = from_hook_stdin(&stdin(event, fields)).expect("frame");
    serde_json::from_value(wire).expect("frame valido")
}

/// Gli elementi degli upsert, in ordine.
fn upserts(events: &[ChatEvent]) -> Vec<&ChatItem> {
    events
        .iter()
        .filter_map(|event| match event {
            ChatEvent::Upsert { item } => Some(item),
            _ => None,
        })
        .collect()
}
