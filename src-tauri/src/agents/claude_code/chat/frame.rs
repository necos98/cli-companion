//! Lato client (`cli-companion --notify chat claude-code`): lo stdin grezzo di
//! un hook diventa un frame compatto, con ogni campo limitato. Pura e
//! tollerante: ogni stdin sconosciuto o malformato da' `None`.

use super::bound::{bounded, bounded_flag};
use super::diff::{file_diff, DiffFrame};
use super::todo::{entry_text, is_todo_tool, task_id, todo_change, TaskStatus, TodoChange};
use super::tool_text::{input_text, response_text, title, OUTPUT_MAX_BYTES};
use crate::agents::claude_code::questions;
use crate::chat::{QuestionReply, QuestionRequest};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Byte del testo di un messaggio (prompt, risposta finale).
const TEXT_MAX_BYTES: usize = 32 * 1024;
/// Byte di un gruppo di righe di `MessageDisplay`.
const DELTA_MAX_BYTES: usize = 16 * 1024;
/// Byte di un errore.
const ERROR_MAX_BYTES: usize = 4 * 1024;
/// Byte del nome di uno strumento.
pub(super) const NAME_MAX_BYTES: usize = 128;
/// Byte di un id (lascia posto ai prefissi entro `MAX_ID_BYTES` della chat).
const ID_MAX_BYTES: usize = 100;
/// Byte di un frame serializzato: il canale ha un tetto per riga.
const FRAME_MAX_BYTES: usize = 384 * 1024;
const ERROR_FALLBACK: &str = "Errore sconosciuto";

/// Una chiamata a uno strumento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ToolCall {
    pub id: String,
    pub name: String,
    pub title: Option<String>,
    pub input: String,
}

/// Cio' che serve della chat da ogni hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub(super) enum HookFrame {
    /// `UserPromptSubmit`.
    Prompt { text: String },
    /// `PreToolUse`.
    ToolStart { call: ToolCall },
    /// `PostToolUse`.
    ToolDone { call: ToolCall, output: Option<String>, diffs: Vec<DiffFrame>, truncated: bool },
    /// `PostToolUseFailure`.
    ToolFailed { call: ToolCall, error: String, interrupt: bool },
    /// `PreToolUse` di uno strumento che chiede all'utente: la card e' dell'hook della domanda.
    Asked { request: QuestionRequest },
    /// La domanda si e' chiusa, con la risposta se c'e' stata.
    Settled { request: QuestionRequest, reply: Option<QuestionReply> },
    /// `TaskCreated`, `TaskCompleted` e gli strumenti della lista.
    Todo { change: TodoChange },
    /// `MessageDisplay`: un gruppo di righe della risposta in corso.
    Text { message_id: String, index: u32, delta: String, last: bool },
    /// `Stop`: la risposta finale, se c'e'.
    Stop { text: Option<String> },
    /// `StopFailure`.
    StopFailed { error: String, details: Option<String> },
}

fn text_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?.as_str()
}

fn id_field(v: &Value, key: &str) -> Option<String> {
    let id = text_field(v, key)?;
    (!id.is_empty() && id.len() <= ID_MAX_BYTES).then(|| id.to_string())
}

/// Gli eventi di un sotto-agente hanno `agent_id`: i suoi interni non si mostrano
/// (la sua chiamata nel thread principale si').
fn is_subagent(v: &Value) -> bool {
    text_field(v, "agent_id").is_some_and(|id| !id.is_empty())
}

fn tool_call(v: &Value) -> Option<ToolCall> {
    let name = text_field(v, "tool_name").filter(|name| !name.is_empty())?;
    let input = v.get("tool_input").unwrap_or(&Value::Null);
    Some(ToolCall {
        id: id_field(v, "tool_use_id")?,
        name: bounded(name, NAME_MAX_BYTES),
        title: title(input),
        input: input_text(input),
    })
}

fn prompt(v: &Value) -> Option<HookFrame> {
    let text = text_field(v, "prompt").filter(|text| !text.trim().is_empty())?;
    Some(HookFrame::Prompt { text: bounded(text, TEXT_MAX_BYTES) })
}

fn tool_start(v: &Value) -> Option<HookFrame> {
    let call = tool_call(v)?;
    let input = v.get("tool_input").unwrap_or(&Value::Null);
    if let Some(request) = questions::from_tool(&call.name, Some(&call.id), input) {
        return Some(HookFrame::Asked { request });
    }
    (!is_todo_tool(&call.name)).then_some(HookFrame::ToolStart { call })
}

fn tool_done(v: &Value) -> Option<HookFrame> {
    let call = tool_call(v)?;
    let input = v.get("tool_input").unwrap_or(&Value::Null);
    if is_todo_tool(&call.name) {
        return todo_change(&call.name, input).map(|change| HookFrame::Todo { change });
    }
    let response = v.get("tool_response").unwrap_or(&Value::Null);
    if let Some(request) = questions::from_finished(&call.name, &call.id, input, response) {
        let reply = questions::reply_of(&request, Some(response), None);
        return Some(HookFrame::Settled { request, reply });
    }
    let (output, truncated) = match response_text(response) {
        Some(text) => {
            let (text, truncated) = bounded_flag(&text, OUTPUT_MAX_BYTES);
            (Some(text), truncated)
        }
        None => (None, false),
    };
    Some(HookFrame::ToolDone { call, output, diffs: file_diff(input, response).into_iter().collect(), truncated })
}

fn tool_failed(v: &Value) -> Option<HookFrame> {
    let call = tool_call(v)?;
    if is_todo_tool(&call.name) {
        return None;
    }
    let error = text_field(v, "error").filter(|e| !e.trim().is_empty()).unwrap_or(ERROR_FALLBACK);
    let interrupt = v.get("is_interrupt").and_then(Value::as_bool).unwrap_or(false);
    let input = v.get("tool_input").unwrap_or(&Value::Null);
    if let Some(request) = questions::from_tool(&call.name, Some(&call.id), input) {
        let reply = if interrupt { None } else { questions::reply_of(&request, None, Some(error)) };
        return Some(HookFrame::Settled { request, reply });
    }
    Some(HookFrame::ToolFailed { call, error: bounded(error, ERROR_MAX_BYTES), interrupt })
}

fn task_event(v: &Value, status: TaskStatus) -> Option<HookFrame> {
    let id = task_id(v.get("task_id")?)?;
    let subject = entry_text(v.get("task_subject"));
    Some(HookFrame::Todo { change: TodoChange::Upsert { id, subject, status: Some(status) } })
}

fn text_batch(v: &Value) -> Option<HookFrame> {
    let index = u32::try_from(v.get("index")?.as_u64()?).ok()?;
    Some(HookFrame::Text {
        message_id: id_field(v, "message_id")?,
        index,
        delta: bounded(text_field(v, "delta").unwrap_or_default(), DELTA_MAX_BYTES),
        last: v.get("final").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn stop(v: &Value) -> HookFrame {
    let text = text_field(v, "last_assistant_message").filter(|text| !text.trim().is_empty());
    HookFrame::Stop { text: text.map(|text| bounded(text, TEXT_MAX_BYTES)) }
}

fn stop_failed(v: &Value) -> Option<HookFrame> {
    let error = text_field(v, "error").filter(|e| !e.trim().is_empty())?;
    let details = text_field(v, "error_details").filter(|d| !d.trim().is_empty());
    Some(HookFrame::StopFailed {
        error: bounded(error, ERROR_MAX_BYTES),
        details: details.map(|d| bounded(d, ERROR_MAX_BYTES)),
    })
}

fn parse(raw: &str) -> Option<HookFrame> {
    let v: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    if is_subagent(&v) {
        return None;
    }
    match text_field(&v, "hook_event_name")? {
        "UserPromptSubmit" => prompt(&v),
        "PreToolUse" => tool_start(&v),
        "PostToolUse" => tool_done(&v),
        "PostToolUseFailure" => tool_failed(&v),
        "Stop" => Some(stop(&v)),
        "StopFailure" => stop_failed(&v),
        "TaskCreated" => task_event(&v, TaskStatus::Pending),
        "TaskCompleted" => task_event(&v, TaskStatus::Completed),
        "MessageDisplay" => text_batch(&v),
        _ => None,
    }
}

fn size(frame: &HookFrame) -> usize {
    serde_json::to_vec(frame).map_or(usize::MAX, |bytes| bytes.len())
}

/// Porta il frame sotto il tetto: via prima i diff, poi l'output (con il flag `truncated`).
fn fit(mut frame: HookFrame) -> HookFrame {
    if size(&frame) <= FRAME_MAX_BYTES {
        return frame;
    }
    if let HookFrame::ToolDone { diffs, truncated, .. } = &mut frame {
        diffs.clear();
        *truncated = true;
    }
    if size(&frame) > FRAME_MAX_BYTES {
        if let HookFrame::ToolDone { output, .. } = &mut frame {
            *output = None;
        }
    }
    frame
}

/// Il frame per lo stdin di un hook (`ChatBridge::hook_frame`).
pub(super) fn from_hook_stdin(raw: &str) -> Option<Value> {
    serde_json::to_value(fit(parse(raw)?)).ok()
}
