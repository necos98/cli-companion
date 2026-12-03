//! La lista di cose da fare di Claude Code (strumenti `TaskCreate`/`TaskUpdate`,
//! hook `TaskCreated`/`TaskCompleted` e vecchio `TodoWrite`) come modifiche a
//! una lista ordinata.

use super::bound::bounded;
use crate::chat::{TodoEntry, TodoStatus, MAX_TODO_ITEMS};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Strumenti che la lista sostituisce: non si mostrano come strumenti.
const TODO_TOOLS: [&str; 3] = ["TaskCreate", "TaskUpdate", "TodoWrite"];
/// Byte del testo di una voce.
const TEXT_MAX_BYTES: usize = 1024;
/// Byte dell'id di un task.
const TASK_ID_MAX_BYTES: usize = 100;

/// Stato di un task come lo scrive Claude Code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TaskStatus {
    Pending,
    InProgress,
    Completed,
    Deleted,
}

impl TaskStatus {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "pending" => Some(Self::Pending),
            "in_progress" => Some(Self::InProgress),
            "completed" => Some(Self::Completed),
            "deleted" => Some(Self::Deleted),
            _ => None,
        }
    }

    /// Lo stato mostrato; `None` per un task tolto.
    fn shown(self) -> Option<TodoStatus> {
        match self {
            Self::Pending => Some(TodoStatus::Pending),
            Self::InProgress => Some(TodoStatus::InProgress),
            Self::Completed => Some(TodoStatus::Done),
            Self::Deleted => None,
        }
    }
}

/// Una voce di una lista sostituita per intero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct TodoItem {
    pub text: String,
    pub status: TaskStatus,
}

/// Una modifica alla lista.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(super) enum TodoChange {
    /// Crea o aggiorna il task `id`; cio' che manca resta com'e'.
    Upsert { id: String, subject: Option<String>, status: Option<TaskStatus> },
    /// Sostituisce tutta la lista (`TodoWrite`).
    Replace { items: Vec<TodoItem> },
}

pub(super) fn is_todo_tool(name: &str) -> bool {
    TODO_TOOLS.contains(&name)
}

/// L'id di un task (stringa o numero), se valido.
pub(super) fn task_id(value: &Value) -> Option<String> {
    let id = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    (!id.is_empty() && id.len() <= TASK_ID_MAX_BYTES).then_some(id)
}

/// Un testo non vuoto, rifilato e limitato.
pub(super) fn entry_text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(|t| bounded(t, TEXT_MAX_BYTES))
}

fn status(value: Option<&Value>) -> Option<TaskStatus> {
    value.and_then(Value::as_str).and_then(TaskStatus::parse)
}

/// La modifica alla lista che la chiamata `tool` con `input` descrive; `None`
/// se non e' uno strumento della lista o non cambia niente. `TaskCreate` non
/// c'e': l'id lo assegna Claude Code e lo porta l'hook `TaskCreated`.
pub(super) fn todo_change(tool: &str, input: &Value) -> Option<TodoChange> {
    match tool {
        "TaskUpdate" => {
            let id = task_id(input.get("taskId")?)?;
            let (subject, status) = (entry_text(input.get("subject")), status(input.get("status")));
            (subject.is_some() || status.is_some()).then_some(TodoChange::Upsert { id, subject, status })
        }
        "TodoWrite" => {
            let todos = input.get("todos")?.as_array()?;
            let items = todos
                .iter()
                .take(MAX_TODO_ITEMS)
                .filter_map(|todo| {
                    let text = entry_text(todo.get("content").or_else(|| todo.get("subject")))?;
                    Some(TodoItem { text, status: status(todo.get("status")).unwrap_or(TaskStatus::Pending) })
                })
                .collect();
            Some(TodoChange::Replace { items })
        }
        _ => None,
    }
}

struct Entry {
    key: String,
    text: String,
    status: TodoStatus,
}

/// La lista di cose da fare della sessione.
#[derive(Default)]
pub(super) struct TaskList {
    entries: Vec<Entry>,
}

impl TaskList {
    pub fn apply(&mut self, change: TodoChange) {
        match change {
            TodoChange::Upsert { id, subject, status } => self.upsert(id, subject, status),
            TodoChange::Replace { items } => {
                self.entries = items
                    .into_iter()
                    .take(MAX_TODO_ITEMS)
                    .enumerate()
                    .filter_map(|(at, item)| {
                        Some(Entry { key: at.to_string(), text: item.text, status: item.status.shown()? })
                    })
                    .collect();
            }
        }
    }

    fn upsert(&mut self, id: String, subject: Option<String>, status: Option<TaskStatus>) {
        let at = self.entries.iter().position(|entry| entry.key == id);
        if status == Some(TaskStatus::Deleted) {
            if let Some(at) = at {
                self.entries.remove(at);
            }
            return;
        }
        let shown = status.and_then(TaskStatus::shown);
        match at {
            Some(at) => {
                let entry = &mut self.entries[at];
                if let Some(subject) = subject {
                    entry.text = subject;
                }
                entry.status = shown.unwrap_or(entry.status);
            }
            None if self.entries.len() < MAX_TODO_ITEMS => self.entries.push(Entry {
                text: subject.unwrap_or_else(|| format!("Attivita' {id}")),
                key: id,
                status: shown.unwrap_or(TodoStatus::Pending),
            }),
            None => {}
        }
    }

    pub fn entries(&self) -> Vec<TodoEntry> {
        self.entries.iter().map(|e| TodoEntry { text: e.text.clone(), status: e.status }).collect()
    }
}
