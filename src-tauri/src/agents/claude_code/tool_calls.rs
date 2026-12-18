//! Riconosce la stessa chiamata a uno strumento negli hook di Claude Code. `PermissionRequest`
//! non porta `tool_use_id`: lo lega al suo `PreToolUse`, che lo precede, un'impronta di
//! agente, strumento e input. Dell'input esce solo l'impronta.

use super::questions::ELICITATION_HOOK;
use crate::agents::{ToolCallMark, ToolCallStep};
use serde_json::Value;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Byte degli id di Claude Code: piu' lunghi non si seguono.
const ID_MAX_BYTES: usize = 100;
/// Fra l'id di un sotto-agente e quello della sua chiamata, nell'id dato al core.
const AGENT_SEPARATOR: char = '/';

/// Un id che puo' anche finire nel nome di un file.
fn is_plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= ID_MAX_BYTES && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn print_of(agent: Option<&str>, tool: &str, input: &Value) -> String {
    let mut hasher = DefaultHasher::new();
    (agent, tool, input.to_string()).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn mark(raw: &str, step_of: impl Fn(&str) -> Option<ToolCallStep>) -> Option<ToolCallMark> {
    let v: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let field = |key: &str| v.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
    let step = step_of(field("hook_event_name")?)?;
    let agent = field("agent_id");
    let call = field("tool_use_id").filter(|id| is_plain_id(id));
    let id = match agent {
        None => call.map(str::to_string),
        Some(agent) => call.filter(|_| is_plain_id(agent)).map(|call| format!("{agent}{AGENT_SEPARATOR}{call}")),
    };
    let print = print_of(agent, field("tool_name")?, v.get("tool_input").unwrap_or(&Value::Null));
    Some(ToolCallMark { step, id, print, detached: agent.is_some() })
}

/// La chiamata che aspetta l'utente, dallo stdin di `PermissionRequest` o del `PreToolUse` di
/// una domanda. Il modulo di un server MCP non dice per quale chiamata e' (`None`).
pub(super) fn asking(raw: &str) -> Option<ToolCallMark> {
    mark(raw, |event| (event != ELICITATION_HOOK).then_some(ToolCallStep::Asks))
}

/// La chiamata che un hook della chat dice cominciata o finita.
pub(super) fn progress(raw: &str) -> Option<ToolCallMark> {
    let step_of = |event: &str| match event {
        "PreToolUse" => Some(ToolCallStep::Started),
        "PostToolUse" | "PostToolUseFailure" => Some(ToolCallStep::Ended),
        _ => None,
    };
    mark(raw, step_of).filter(|mark| mark.id.is_some())
}

/// Il sotto-agente, se c'e', e l'id della chiamata, da un id dato al core.
pub(super) fn split_id(id: &str) -> Option<(Option<&str>, &str)> {
    let (agent, call) = match id.split_once(AGENT_SEPARATOR) {
        Some((agent, call)) => (Some(agent), call),
        None => (None, id),
    };
    (is_plain_id(call) && agent.is_none_or(is_plain_id)).then_some((agent, call))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stdin(event: &str, extra: Value) -> String {
        let mut v = json!({ "hook_event_name": event, "tool_name": "Write", "tool_input": { "file_path": "a", "content": "hi" } });
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v.to_string()
    }

    #[test]
    fn the_permission_is_tied_to_the_call_that_started() {
        let started = progress(&stdin("PreToolUse", json!({ "tool_use_id": "toolu_1" }))).unwrap();
        let asks = asking(&stdin("PermissionRequest", json!({}))).unwrap();
        let ended =
            progress(&stdin("PostToolUse", json!({ "tool_use_id": "toolu_1", "tool_response": "ok" }))).unwrap();
        assert_eq!(
            (started.step, asks.step, ended.step),
            (ToolCallStep::Started, ToolCallStep::Asks, ToolCallStep::Ended)
        );
        assert_eq!((started.id.as_deref(), asks.id), (Some("toolu_1"), None));
        assert_eq!((&started.print, &started.print), (&asks.print, &ended.print));
        assert!(!started.detached && !started.print.contains("hi"));

        let other = asking(&stdin("PermissionRequest", json!({ "tool_input": { "file_path": "b" } }))).unwrap();
        assert_ne!(other.print, started.print);
    }

    #[test]
    fn a_sub_agent_has_its_own_calls() {
        let extra = json!({ "tool_use_id": "toolu_1", "agent_id": "a1" });
        let sub = progress(&stdin("PreToolUse", extra)).unwrap();
        assert!(sub.detached);
        assert_eq!(split_id(sub.id.as_deref().unwrap()), Some((Some("a1"), "toolu_1")));
        assert_eq!(asking(&stdin("PermissionRequest", json!({ "agent_id": "a1" }))).unwrap().print, sub.print);
        assert_ne!(asking(&stdin("PermissionRequest", json!({}))).unwrap().print, sub.print);
    }

    #[test]
    fn other_hooks_and_strange_ids_are_not_calls() {
        for raw in ["", "{}", "[]", &stdin("Stop", json!({})), &stdin("PreToolUse", json!({}))] {
            assert_eq!(progress(raw), None, "{raw}");
        }
        for id in ["../x", "a b", "", &"x".repeat(ID_MAX_BYTES + 1)] {
            assert_eq!(progress(&stdin("PreToolUse", json!({ "tool_use_id": id }))), None, "{id}");
            assert_eq!(split_id(&format!("{id}/toolu_1")), None, "{id}");
        }
        assert_eq!(asking(&stdin(ELICITATION_HOOK, json!({}))), None);
    }
}
