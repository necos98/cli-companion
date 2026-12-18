//! La storia della conversazione dal transcript JSONL di Claude Code. Il
//! formato e' interno e instabile: si legge tollerando tutto (righe rotte, tipi
//! sconosciuti, forme inattese) e non si fallisce mai per il contenuto.

use super::bound::bounded;
use super::diff::file_diff;
use super::frame::NAME_MAX_BYTES;
use super::todo::{entry_text, is_todo_tool, todo_change, TaskList, TaskStatus, TodoChange};
use super::tool_text::{input_text, response_text, title, OUTPUT_MAX_BYTES};
use super::transcript_lines::for_each_line;
use crate::agents::claude_code::questions;
use crate::chat::{
    question_card_id, ChatItem, ChatOrigin, QuestionState, ToolStatus, TurnOutcome, MAX_ID_BYTES, MAX_ITEMS,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead};

/// Righe piu' lunghe di cosi' (immagini incollate, risposte enormi) si saltano.
const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
/// Righe utente iniettate da Claude Code, non scritte dall'utente.
const INJECTED_PREFIXES: [&str; 10] = [
    "<command-name>",
    "<command-message>",
    "<command-args>",
    "<local-command-stdout>",
    "<local-command-caveat>",
    "<system-reminder>",
    "<bash-input>",
    "<bash-stdout>",
    "<bash-stderr>",
    "<task-notification>",
];
/// Inizio del testo che Claude Code scrive quando l'utente interrompe.
const INTERRUPT_MARKER: &str = "[Request interrupted by user";
/// Byte dell'id preso dal transcript: oltre si numera la riga.
const UUID_MAX_BYTES: usize = 64;

/// Una chiamata in attesa del risultato.
struct Pending {
    at: usize,
    input: Value,
}

#[derive(Default)]
struct History {
    items: Vec<ChatItem>,
    pending: HashMap<String, Pending>,
    /// Chiamate gia' mostrate come domande: alcune si ripetono nel file, senza piu' l'input.
    questions: HashSet<String>,
    todos: TaskList,
    /// Posizione dell'elemento lista del turno, se l'ha gia' toccata.
    todo_at: Option<usize>,
    turn: u64,
    created_tasks: u64,
    line: u64,
}

fn text_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?.as_str()
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn is_injected(text: &str) -> bool {
    let text = text.trim_start();
    INJECTED_PREFIXES.iter().any(|prefix| text.starts_with(prefix))
}

impl History {
    fn parse_line(&mut self, raw: &str) {
        self.line += 1;
        let Ok(v) = serde_json::from_str::<Value>(raw) else { return };
        if flag(&v, "isSidechain") {
            return;
        }
        match text_of(&v, "type") {
            Some("user") if !flag(&v, "isMeta") => self.user(&v),
            Some("assistant") => self.assistant(&v),
            _ => {}
        }
    }

    /// Id per gli elementi di una riga: l'uuid, o il numero di riga.
    fn line_id(&self, v: &Value) -> String {
        match text_of(v, "uuid") {
            Some(uuid) if !uuid.is_empty() && uuid.len() <= UUID_MAX_BYTES => uuid.to_string(),
            _ => format!("n{}", self.line),
        }
    }

    fn push(&mut self, item: ChatItem) -> usize {
        self.items.push(item);
        self.items.len() - 1
    }

    fn user(&mut self, v: &Value) {
        let id = self.line_id(v);
        match v.pointer("/message/content") {
            Some(Value::String(text)) => self.user_text(&id, text),
            Some(Value::Array(blocks)) => {
                let results: Vec<&Value> =
                    blocks.iter().filter(|b| text_of(b, "type") == Some("tool_result")).collect();
                let structured = if results.len() == 1 { v.get("toolUseResult") } else { None };
                for block in results {
                    self.tool_result(block, structured);
                }
                let texts: Vec<&str> = blocks
                    .iter()
                    .filter(|b| text_of(b, "type") == Some("text"))
                    .filter_map(|b| text_of(b, "text"))
                    .collect();
                if !texts.is_empty() {
                    self.user_text(&id, &texts.join("\n"));
                }
            }
            _ => {}
        }
    }

    fn user_text(&mut self, id: &str, text: &str) {
        let text = text.trim();
        if text.is_empty() || is_injected(text) {
            return;
        }
        if text.starts_with(INTERRUPT_MARKER) {
            self.expire_questions();
            self.push(ChatItem::TurnEnd { id: format!("turn:t:{id}"), outcome: TurnOutcome::Interrupted, usage: None });
            return;
        }
        self.expire_questions();
        self.turn += 1;
        self.todo_at = None;
        self.push(ChatItem::User {
            id: format!("prompt:t:{id}"),
            text: text.to_string(),
            origin: ChatOrigin::Terminal,
            truncated: false,
        });
    }

    fn assistant(&mut self, v: &Value) {
        let id = self.line_id(v);
        let Some(blocks) = v.pointer("/message/content").and_then(Value::as_array) else { return };
        for (index, block) in blocks.iter().enumerate() {
            match text_of(block, "type") {
                Some("text") => self.text(block, format!("text:t:{id}:{index}")),
                Some("thinking") => self.thinking(block, format!("think:t:{id}:{index}")),
                Some("tool_use") => self.tool_use(block),
                _ => {}
            }
        }
    }

    fn text(&mut self, block: &Value, id: String) {
        if let Some(text) = text_of(block, "text").filter(|text| !text.trim().is_empty()) {
            self.push(ChatItem::Assistant { id, text: text.to_string(), streaming: false, truncated: false });
        }
    }

    fn thinking(&mut self, block: &Value, id: String) {
        if let Some(text) = text_of(block, "thinking").filter(|text| !text.trim().is_empty()) {
            self.push(ChatItem::Reasoning { id, text: text.to_string(), streaming: false, truncated: false });
        }
    }

    fn tool_use(&mut self, block: &Value) {
        let Some(name) = text_of(block, "name").filter(|name| !name.is_empty()) else { return };
        let input = block.get("input").unwrap_or(&Value::Null);
        if is_todo_tool(name) {
            if name == "TaskCreate" {
                self.created_tasks += 1;
                let subject = entry_text(input.get("subject"));
                let (id, status) = (self.created_tasks.to_string(), Some(TaskStatus::Pending));
                self.todo(TodoChange::Upsert { id, subject, status });
            } else if let Some(change) = todo_change(name, input) {
                self.todo(change);
            }
            return;
        }
        let Some(id) = text_of(block, "id").filter(|id| !id.is_empty() && id.len() + 5 <= MAX_ID_BYTES) else {
            return;
        };
        if self.questions.contains(id) {
            return;
        }
        if let Some(request) = questions::from_tool(name, Some(id), input) {
            let card = ChatItem::Question { id: question_card_id(id), request, state: QuestionState::InTerminal };
            let at = self.push(card);
            self.questions.insert(id.to_string());
            self.pending.insert(id.to_string(), Pending { at, input: Value::Null });
            return;
        }
        let at = self.push(ChatItem::Tool {
            id: format!("tool:{id}"),
            name: bounded(name, NAME_MAX_BYTES),
            title: title(input),
            input: input_text(input),
            status: ToolStatus::Running,
            output: None,
            diffs: Vec::new(),
            truncated: false,
        });
        self.pending.insert(id.to_string(), Pending { at, input: input.clone() });
    }

    /// L'utente e' andato avanti: le domande rimaste senza risposta non ne aspettano piu'.
    fn expire_questions(&mut self) {
        let items = &mut self.items;
        self.pending.retain(|_, pending| match &mut items[pending.at] {
            ChatItem::Question { state, .. } => {
                *state = QuestionState::Expired;
                false
            }
            _ => true,
        });
    }

    /// Un elemento lista per turno: la prima modifica lo crea, le altre lo aggiornano.
    fn todo(&mut self, change: TodoChange) {
        self.todos.apply(change);
        let item = ChatItem::Todo { id: format!("todo:t:{}", self.turn), items: self.todos.entries() };
        match self.todo_at {
            Some(at) => self.items[at] = item,
            None => self.todo_at = Some(self.push(item)),
        }
    }

    /// Il risultato di una chiamata: chiude l'elemento aperto da `tool_use`.
    /// `structured` e' il `toolUseResult` della riga, con le modifiche ai file.
    fn tool_result(&mut self, block: &Value, structured: Option<&Value>) {
        let Some(Pending { at, input }) = text_of(block, "tool_use_id").and_then(|id| self.pending.remove(id)) else {
            return;
        };
        let is_error = flag(block, "is_error");
        if let ChatItem::Question { request, state, .. } = &mut self.items[at] {
            let error = is_error.then(|| block.get("content").and_then(response_text).unwrap_or_default());
            let reply = questions::reply_of(request, structured, error.as_deref());
            *state = reply.map_or(QuestionState::Expired, |reply| QuestionState::Answered { reply });
            return;
        }
        let diff = structured.and_then(|result| file_diff(&input, result));
        let text = block.get("content").and_then(response_text).map(|t| bounded(&t, OUTPUT_MAX_BYTES));
        if let ChatItem::Tool { status, output, diffs, .. } = &mut self.items[at] {
            *status = if is_error { ToolStatus::Error } else { ToolStatus::Done };
            *output = if diff.is_some() { None } else { text };
            diffs.extend(diff.map(|diff| diff.into_file_diff()));
        }
    }

    fn finish(mut self) -> Vec<ChatItem> {
        let excess = self.items.len().saturating_sub(MAX_ITEMS);
        self.items.drain(..excess);
        self.items
    }
}

/// Gli elementi della conversazione scritta in `reader`, gli ultimi `MAX_ITEMS`.
/// L'unico errore possibile e' di lettura: il contenuto non fa mai fallire.
pub(super) fn parse_history(reader: impl BufRead) -> io::Result<Vec<ChatItem>> {
    let mut history = History::default();
    for_each_line(reader, MAX_LINE_BYTES, |line| history.parse_line(line))?;
    Ok(history.finish())
}
