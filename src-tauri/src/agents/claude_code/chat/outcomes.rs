//! L'esito di una chiamata a uno strumento nel transcript: la prova che il suo dialogo e'
//! finito quando nessun hook lo dice (un "No" o un Esc dato nel terminale).

use super::transcript_file::open_tail;
use super::transcript_lines::for_each_line;
use crate::agents::claude_code::session_usage::resolve_transcript_path;
use crate::agents::claude_code::tool_calls::split_id;
use crate::platform::Target;
use serde_json::Value;
use std::io::BufRead;
use std::path::{Path, PathBuf};

/// Byte letti dalla coda del file: il dialogo fermava l'agente, quindi l'esito e' in fondo.
const MAX_READ_BYTES: u64 = 4 * 1024 * 1024;
const MAX_LINE_BYTES: usize = 1024 * 1024;

/// La chiamata `call` (id dato al core) ha un esito nella sessione con transcript
/// `transcript_path`. Un file che manca o non si legge non prova nulla.
pub(super) fn has_outcome(target: &Target, transcript_path: &str, call: &str) -> bool {
    let Some((agent, call)) = split_id(call) else { return false };
    let Ok(main) = resolve_transcript_path(target, transcript_path) else { return false };
    let path = agent.map_or_else(|| main.clone(), |agent| agent_transcript(&main, agent));
    open_tail(&path, MAX_READ_BYTES).is_ok_and(|reader| settles(reader, call))
}

/// Un sotto-agente ha il suo transcript: `<sessione>/subagents/agent-<id>.jsonl`.
fn agent_transcript(main: &Path, agent: &str) -> PathBuf {
    main.with_extension("").join("subagents").join(format!("agent-{agent}.jsonl"))
}

fn settles(reader: impl BufRead, call: &str) -> bool {
    let mut found = false;
    let read = for_each_line(reader, MAX_LINE_BYTES, |line| found = found || is_result_of(line, call));
    read.is_ok() && found
}

fn is_result_of(line: &str, call: &str) -> bool {
    // Quasi nessuna riga nomina la chiamata: si legge solo quella.
    if !line.contains(call) {
        return false;
    }
    let Ok(v) = serde_json::from_str::<Value>(line) else { return false };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    let blocks = v.pointer("/message/content").and_then(Value::as_array);
    text(&v, "type").as_deref() == Some("user")
        && blocks.into_iter().flatten().any(|block| {
            text(block, "type").as_deref() == Some("tool_result") && text(block, "tool_use_id").as_deref() == Some(call)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(kind: &str, block: Value) -> String {
        json!({ "type": kind, "message": { "content": [block] } }).to_string()
    }

    #[test]
    fn only_the_result_of_that_call_is_an_outcome() {
        let asked = line("assistant", json!({ "type": "tool_use", "id": "toolu_1", "name": "Write" }));
        let other = line("user", json!({ "type": "tool_result", "tool_use_id": "toolu_2", "content": "dopo toolu_1" }));
        let refused = line("user", json!({ "type": "tool_result", "tool_use_id": "toolu_1", "is_error": true }));
        let settled = |lines: &[&str]| settles(lines.join("\n").as_bytes(), "toolu_1");
        assert!(!settled(&[&asked, &other, "non json toolu_1", ""]));
        assert!(settled(&[&asked, &other, &refused]));
    }

    #[test]
    fn the_outcome_of_a_sub_agent_is_in_its_own_file() {
        let root = std::env::temp_dir().join(format!("cc-outcomes-{}", std::process::id()));
        let dir = root.join("projects").join("slug");
        std::fs::create_dir_all(dir.join("s1").join("subagents")).unwrap();
        let refused = line("user", json!({ "type": "tool_result", "tool_use_id": "toolu_1" }));
        let main = dir.join("s1.jsonl");
        std::fs::write(&main, "").unwrap();
        std::fs::write(dir.join("s1").join("subagents").join("agent-a1.jsonl"), refused).unwrap();
        let has = |call: &str| has_outcome(&Target::Windows, main.to_str().unwrap(), call);
        let found = ["a1/toolu_1", "toolu_1", "a2/toolu_1", "../a1/toolu_1"].map(has);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, [true, false, false, false]);
    }
}
