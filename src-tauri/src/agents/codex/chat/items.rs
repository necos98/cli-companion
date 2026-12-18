//! Dagli elementi di una conversazione di Codex (`ThreadItem`) agli elementi
//! della chat. Usato dalle notifiche in diretta (`item/started`,
//! `item/completed`) e dalla storia (`history`), cosi' lo stesso elemento ha lo
//! stesso aspetto in entrambi. Logica pura e tollerante: un campo che manca
//! lascia l'elemento piu' povero, un tipo che non si conosce non e' un elemento.
//!
//! I nomi degli strumenti sono quelli che il frontend riconosce per categoria
//! (`src/lib/chatBlocks.ts`): `exec_command` e' un comando, `apply_patch` una
//! modifica ai file (si raggruppano nella scheda dei file), `web_search` una
//! ricerca, `mcp__<server>__<tool>` uno strumento MCP.

use super::wire::{str_of, CLIENT_ID_PREFIX};
use crate::chat::{ChatItem, ChatOrigin, FileDiff, NoticeLevel, ToolStatus};
use serde_json::Value;

/// Caratteri del titolo di uno strumento.
const TITLE_CHARS: usize = 120;
pub(super) const IMAGE_PLACEHOLDER: &str = "[immagine]";
const DECLINED: &str = "Rifiutato";
const COMPACTED: &str = "Contesto compattato";

/// Id dell'elemento di un messaggio dell'utente.
pub(super) fn user_id(item_id: &str) -> String {
    format!("user:{item_id}")
}

/// Id dell'elemento della risposta dell'agente.
pub(super) fn text_id(item_id: &str) -> String {
    format!("text:{item_id}")
}

/// Id dell'elemento del ragionamento.
pub(super) fn reasoning_id(item_id: &str) -> String {
    format!("reasoning:{item_id}")
}

/// Id dell'elemento di uno strumento (comando, modifica ai file, MCP...).
pub(super) fn tool_id(item_id: &str) -> String {
    format!("tool:{item_id}")
}

/// L'elemento della chat per un `ThreadItem`. `streaming`: l'elemento e' in
/// corso (`item/started`); `false` per quelli finiti e per la storia. `None` =
/// niente da mostrare (tipo sconosciuto, o testo ancora vuoto: un messaggio o
/// un ragionamento senza testo nasce al primo delta).
pub(super) fn chat_item(item: &Value, streaming: bool, cwd: Option<&str>) -> Option<ChatItem> {
    let id = str_of(item, "id")?;
    match str_of(item, "type")? {
        "userMessage" => user_item(id, item),
        "agentMessage" => {
            let text = str_of(item, "text")?.to_string();
            Some(ChatItem::Assistant { id: text_id(id), text, streaming, truncated: false })
        }
        "plan" => {
            let text = str_of(item, "text")?.to_string();
            Some(ChatItem::Assistant { id: format!("plan:{id}"), text, streaming: false, truncated: false })
        }
        "reasoning" => {
            let text = reasoning_text(item).filter(|text| !text.trim().is_empty())?;
            Some(ChatItem::Reasoning { id: reasoning_id(id), text, streaming, truncated: false })
        }
        "commandExecution" => Some(command_item(id, item)),
        "fileChange" => Some(file_change_item(id, item, cwd)),
        "mcpToolCall" => Some(mcp_item(id, item)),
        "dynamicToolCall" => Some(dynamic_item(id, item)),
        "webSearch" => Some(web_search_item(id, item, streaming)),
        "imageView" => Some(image_view_item(id, item)),
        "collabAgentToolCall" => Some(agent_item(id, item)),
        "contextCompaction" => {
            let text = COMPACTED.to_string();
            Some(ChatItem::Notice { id: format!("compaction:{id}"), level: NoticeLevel::Info, text })
        }
        _ => None,
    }
}

/// Il messaggio dell'utente. L'origine: un messaggio con l'id che la chat
/// assegna ai suoi viene dalla chat, tutto il resto dal terminale.
fn user_item(id: &str, item: &Value) -> Option<ChatItem> {
    let parts: Vec<&str> = item
        .get("content")?
        .as_array()?
        .iter()
        .filter_map(|part| match str_of(part, "type")? {
            "text" => str_of(part, "text"),
            "image" | "localImage" => Some(IMAGE_PLACEHOLDER),
            _ => None,
        })
        .collect();
    let text = parts.join("\n");
    if text.trim().is_empty() {
        return None;
    }
    let from_chat = str_of(item, "clientId").is_some_and(|client| client.starts_with(CLIENT_ID_PREFIX));
    let origin = if from_chat { ChatOrigin::Chat } else { ChatOrigin::Terminal };
    Some(ChatItem::User { id: user_id(id), text, origin, truncated: false })
}

/// Il testo di un ragionamento: il riassunto (parti separate da una riga
/// vuota) o, se non c'e', il testo grezzo.
fn reasoning_text(item: &Value) -> Option<String> {
    let join = |key: &str| {
        let parts: Vec<&str> = item.get(key)?.as_array()?.iter().filter_map(Value::as_str).collect();
        Some(parts.join("\n\n")).filter(|text| !text.trim().is_empty())
    };
    join("summary").or_else(|| join("content"))
}

/// Stato di uno strumento dalla parola del server.
fn status_of(item: &Value) -> ToolStatus {
    match str_of(item, "status") {
        Some("completed") => ToolStatus::Done,
        Some("failed" | "declined") => ToolStatus::Error,
        _ => ToolStatus::Running,
    }
}

fn is_declined(item: &Value) -> bool {
    str_of(item, "status") == Some("declined")
}

/// La prima riga non vuota di `text`, accorciata a `TITLE_CHARS`.
fn first_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(line.chars().take(TITLE_CHARS).collect())
}

/// Il comando come lo leggerebbe una persona: i comandi delle azioni che
/// Codex ha riconosciuto (`echo ciao > a.txt`) invece della riga completa con
/// la shell (`"C:\...\pwsh.exe" -Command '...'`); senza azioni, la riga stessa.
pub(super) fn readable_command(value: &Value) -> Option<String> {
    let actions: Vec<&str> = value
        .get("commandActions")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(|action| str_of(action, "command")).collect())
        .unwrap_or_default();
    if actions.is_empty() {
        str_of(value, "command").map(str::to_string)
    } else {
        Some(actions.join(" ; "))
    }
}

fn command_item(id: &str, item: &Value) -> ChatItem {
    let exit_failed = item.get("exitCode").and_then(Value::as_i64).is_some_and(|code| code != 0);
    let status = match status_of(item) {
        ToolStatus::Done if exit_failed => ToolStatus::Error,
        other => other,
    };
    let output = str_of(item, "aggregatedOutput")
        .map(str::to_string)
        .or_else(|| is_declined(item).then(|| DECLINED.to_string()));
    ChatItem::Tool {
        id: tool_id(id),
        name: "exec_command".to_string(),
        title: readable_command(item).and_then(|command| first_line(&command)),
        input: str_of(item, "command").unwrap_or_default().to_string(),
        status,
        output,
        diffs: Vec::new(),
        truncated: false,
    }
}

fn file_change_item(id: &str, item: &Value, cwd: Option<&str>) -> ChatItem {
    let diffs = file_diffs(item.get("changes"), cwd);
    let title = match diffs.as_slice() {
        [] => None,
        [only] => Some(only.path.clone()),
        [first, rest @ ..] => Some(format!("{} (+{} file)", first.path, rest.len())),
    };
    let input = diffs.iter().map(|diff| diff.path.as_str()).collect::<Vec<_>>().join("\n");
    ChatItem::Tool {
        id: tool_id(id),
        name: "apply_patch".to_string(),
        title,
        input,
        status: status_of(item),
        output: is_declined(item).then(|| DECLINED.to_string()),
        diffs,
        truncated: false,
    }
}

/// Le modifiche ai file di un elemento `fileChange` (o di `item/fileChange/patchUpdated`).
pub(super) fn file_diffs(changes: Option<&Value>, cwd: Option<&str>) -> Vec<FileDiff> {
    let Some(list) = changes.and_then(Value::as_array) else { return Vec::new() };
    list.iter().filter_map(|change| file_diff(change, cwd)).collect()
}

/// Una modifica come diff unificato. Il server manda il contenuto intero per
/// un file aggiunto o tolto e l'elenco dei blocchi (`@@ ... @@`, senza
/// intestazione) per uno modificato: l'intestazione si aggiunge qui.
pub(super) fn file_diff(change: &Value, cwd: Option<&str>) -> Option<FileDiff> {
    let path = display_path(str_of(change, "path")?, cwd);
    let kind = change.get("kind");
    let diff = change.get("diff").and_then(Value::as_str).unwrap_or_default();
    let moved_to = kind.and_then(|kind| str_of(kind, "move_path")).map(|to| display_path(to, cwd));
    let patch = match kind.and_then(|kind| str_of(kind, "type")) {
        Some("add") => added_patch(&path, diff),
        Some("delete") => deleted_patch(&path, diff),
        _ => updated_patch(&path, moved_to.as_deref(), diff),
    };
    Some(FileDiff { path: moved_to.unwrap_or(path), patch, truncated: false })
}

/// Righe di `text` come le conta un diff (senza l'ultimo a capo).
fn lines_of(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.strip_suffix('\n').unwrap_or(text).split('\n').collect()
}

fn added_patch(path: &str, content: &str) -> String {
    let lines = lines_of(content);
    let mut patch = format!("--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n", lines.len());
    for line in lines {
        patch.push('+');
        patch.push_str(line);
        patch.push('\n');
    }
    patch
}

fn deleted_patch(path: &str, content: &str) -> String {
    let lines = lines_of(content);
    let mut patch = format!("--- a/{path}\n+++ /dev/null\n@@ -1,{} +0,0 @@\n", lines.len());
    for line in lines {
        patch.push('-');
        patch.push_str(line);
        patch.push('\n');
    }
    patch
}

fn updated_patch(path: &str, moved_to: Option<&str>, diff: &str) -> String {
    if diff.starts_with("--- ") || diff.starts_with("diff --git") {
        return diff.to_string();
    }
    let mut patch = format!("--- a/{path}\n+++ b/{}\n{diff}", moved_to.unwrap_or(path));
    if !patch.ends_with('\n') {
        patch.push('\n');
    }
    patch
}

/// Il percorso come lo mostra la chat: con slash dritti e, se sta sotto la
/// cartella di lavoro `cwd`, relativo ad essa.
pub(super) fn display_path(path: &str, cwd: Option<&str>) -> String {
    let normal = path.replace('\\', "/");
    let Some(root) = cwd.map(|cwd| cwd.replace('\\', "/")) else { return normal };
    let root = root.trim_end_matches('/');
    let under_root = !root.is_empty()
        && normal.get(..root.len()).is_some_and(|head| head.eq_ignore_ascii_case(root))
        && normal[root.len()..].starts_with('/');
    if under_root {
        normal[root.len() + 1..].to_string()
    } else {
        normal
    }
}

/// Un testo dentro un valore: una stringa, il `text` di un oggetto o i testi di un elenco.
fn text_content(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().filter_map(text_content).collect::<Vec<_>>().join("\n"),
        Value::Object(_) => value.get("text").and_then(text_content)?,
        _ => return None,
    };
    (!text.trim().is_empty()).then_some(text)
}

/// Gli argomenti di uno strumento come testo: una stringa com'e', altrimenti il JSON.
fn arguments_text(arguments: &Value) -> String {
    match arguments {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Un titolo breve per uno strumento: il primo argomento che lo descrive.
fn arguments_title(arguments: &Value) -> Option<String> {
    ["description", "command", "path", "file_path", "query", "url", "pattern"]
        .iter()
        .find_map(|key| str_of(arguments, key))
        .and_then(first_line)
}

fn mcp_item(id: &str, item: &Value) -> ChatItem {
    let server = str_of(item, "server").unwrap_or("mcp");
    let tool = str_of(item, "tool").unwrap_or("tool");
    let arguments = item.get("arguments").cloned().unwrap_or(Value::Null);
    let error = item.get("error").and_then(|error| str_of(error, "message")).map(str::to_string);
    let result = item.get("result").filter(|result| !result.is_null());
    let output = error.or_else(|| {
        result.and_then(|result| {
            let structured = || result.get("structuredContent").map(Value::to_string);
            result.get("content").and_then(text_content).or_else(structured)
        })
    });
    ChatItem::Tool {
        id: tool_id(id),
        name: format!("mcp__{server}__{tool}"),
        title: arguments_title(&arguments),
        input: arguments_text(&arguments),
        status: status_of(item),
        output,
        diffs: Vec::new(),
        truncated: false,
    }
}

fn dynamic_item(id: &str, item: &Value) -> ChatItem {
    let arguments = item.get("arguments").cloned().unwrap_or(Value::Null);
    let status = match (status_of(item), item.get("success").and_then(Value::as_bool)) {
        (ToolStatus::Done, Some(false)) => ToolStatus::Error,
        (other, _) => other,
    };
    ChatItem::Tool {
        id: tool_id(id),
        name: str_of(item, "tool").unwrap_or("tool").to_string(),
        title: arguments_title(&arguments),
        input: arguments_text(&arguments),
        status,
        output: item.get("contentItems").and_then(text_content),
        diffs: Vec::new(),
        truncated: false,
    }
}

/// La ricerca web non ha uno stato: e' in corso finche' l'elemento e' in corso.
fn web_search_item(id: &str, item: &Value, in_progress: bool) -> ChatItem {
    let query = str_of(item, "query").unwrap_or_default();
    ChatItem::Tool {
        id: tool_id(id),
        name: "web_search".to_string(),
        title: first_line(query),
        input: query.to_string(),
        status: if in_progress { ToolStatus::Running } else { ToolStatus::Done },
        output: None,
        diffs: Vec::new(),
        truncated: false,
    }
}

fn image_view_item(id: &str, item: &Value) -> ChatItem {
    let path = str_of(item, "path").unwrap_or_default();
    ChatItem::Tool {
        id: tool_id(id),
        name: "view_image".to_string(),
        title: first_line(path),
        input: path.to_string(),
        status: ToolStatus::Done,
        output: None,
        diffs: Vec::new(),
        truncated: false,
    }
}

fn agent_item(id: &str, item: &Value) -> ChatItem {
    let prompt = str_of(item, "prompt").unwrap_or_default();
    ChatItem::Tool {
        id: tool_id(id),
        name: "subagent".to_string(),
        title: first_line(prompt),
        input: prompt.to_string(),
        status: status_of(item),
        output: None,
        diffs: Vec::new(),
        truncated: false,
    }
}
