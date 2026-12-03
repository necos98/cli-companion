//! Testo di uno strumento (titolo, input, risposta) da un JSON arbitrario:
//! condiviso fra gli hook e il transcript, cosi' la chat mostra lo stesso
//! elemento qualunque sia la sorgente. Tollerante: ogni forma e' accettata.

use super::bound::bounded;
use serde_json::{Map, Value};

/// Byte dell'input di uno strumento nel frame.
pub(super) const INPUT_MAX_BYTES: usize = 16 * 1024;
/// Byte dell'output di uno strumento nel frame.
pub(super) const OUTPUT_MAX_BYTES: usize = 32 * 1024;
/// Caratteri del titolo di uno strumento.
const TITLE_MAX_CHARS: usize = 200;
/// Chiavi dell'input che meglio riassumono la chiamata, in ordine di preferenza.
const TITLE_KEYS: [&str; 7] = ["command", "file_path", "notebook_path", "url", "pattern", "query", "description"];
/// Chiavi dei flussi di un comando.
const STREAM_KEYS: [&str; 2] = ["stdout", "stderr"];

/// Riassunto di una riga della chiamata (comando, file, URL, pattern...).
pub(super) fn title(input: &Value) -> Option<String> {
    let raw = TITLE_KEYS.iter().find_map(|key| input.get(*key).and_then(Value::as_str))?;
    let one_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = one_line.chars().take(TITLE_MAX_CHARS).collect();
    (!title.is_empty()).then_some(title)
}

/// L'input come JSON leggibile, tagliato a `INPUT_MAX_BYTES`.
pub(super) fn input_text(input: &Value) -> String {
    bounded(&pretty(input), INPUT_MAX_BYTES)
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

/// La risposta e' una modifica a un file: ha un diff, il testo non serve (e
/// conterrebbe il file intero).
fn is_patch(response: &Value) -> bool {
    response.get("structuredPatch").is_some()
}

/// Stdout e stderr di un comando, se la risposta ha la loro forma.
fn command_output(map: &Map<String, Value>) -> Option<String> {
    STREAM_KEYS.iter().any(|key| map.contains_key(*key)).then(|| {
        let streams = STREAM_KEYS.iter().filter_map(|key| map.get(*key)?.as_str());
        streams.filter(|stream| !stream.trim().is_empty()).collect::<Vec<_>>().join("\n")
    })
}

/// Il testo dei blocchi `{"text": ..}` di una risposta a blocchi (MCP), se lo sono tutti.
fn block_texts(blocks: &[Value]) -> Option<String> {
    let texts: Option<Vec<&str>> = blocks.iter().map(|block| block.get("text").and_then(Value::as_str)).collect();
    texts.map(|texts| texts.join("\n"))
}

/// La risposta di uno strumento come testo (non tagliato); `None` se non c'e'
/// niente da mostrare.
pub(super) fn response_text(response: &Value) -> Option<String> {
    if is_patch(response) {
        return None;
    }
    let text = match response {
        Value::Null => return None,
        Value::String(text) => text.clone(),
        Value::Array(blocks) => block_texts(blocks).unwrap_or_else(|| pretty(response)),
        Value::Object(map) => command_output(map).unwrap_or_else(|| pretty(response)),
        other => other.to_string(),
    };
    (!text.trim().is_empty()).then_some(text)
}
