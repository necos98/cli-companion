//! Le modifiche a un file di uno strumento, come diff unificato in testo: dagli
//! hook e dal transcript (`structuredPatch`) con lo stesso formato.

use crate::chat::{cut, FileDiff};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Byte del diff di un frame.
pub(super) const DIFF_MAX_BYTES: usize = 96 * 1024;

/// Il diff di un file dentro un frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct DiffFrame {
    pub path: String,
    pub patch: String,
    pub truncated: bool,
}

impl DiffFrame {
    pub fn into_file_diff(self) -> FileDiff {
        FileDiff { path: self.path, patch: self.patch, truncated: self.truncated }
    }
}

fn count(hunk: &Value, key: &str) -> u64 {
    hunk.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// `@@ -a,b +c,d @@` seguito dalle righe dell'hunk, ognuna a capo.
fn push_hunk(out: &mut String, hunk: &Value) {
    out.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        count(hunk, "oldStart"),
        count(hunk, "oldLines"),
        count(hunk, "newStart"),
        count(hunk, "newLines")
    ));
    let lines = hunk.get("lines").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
}

/// Gli hunk in un solo testo; si smette di accumulare oltre il tetto.
fn from_hunks(hunks: &[Value]) -> (String, bool) {
    let mut out = String::new();
    for hunk in hunks {
        if out.len() >= DIFF_MAX_BYTES {
            return (out, true);
        }
        push_hunk(&mut out, hunk);
    }
    (out, false)
}

/// Un file nuovo: tutto il contenuto come righe aggiunte.
fn created(content: &str) -> (String, bool) {
    let mut out = format!("@@ -0,0 +1,{} @@\n", content.lines().count());
    for line in content.lines() {
        if out.len() >= DIFF_MAX_BYTES {
            return (out, true);
        }
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    (out, false)
}

/// Il diff che la risposta di uno strumento di modifica descrive, se c'e'.
/// `input` e' l'input della chiamata (serve al contenuto di un file creato).
pub(super) fn file_diff(input: &Value, response: &Value) -> Option<DiffFrame> {
    let path = response
        .get("filePath")
        .or_else(|| input.get("file_path"))
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())?;
    let hunks = response.get("structuredPatch")?.as_array()?;
    let (mut patch, mut truncated) = if hunks.is_empty() {
        let is_create = response.get("type").and_then(Value::as_str) == Some("create");
        created(input.get("content").and_then(Value::as_str).filter(|_| is_create)?)
    } else {
        from_hunks(hunks)
    };
    patch.truncate(patch.trim_end_matches('\n').len());
    truncated |= cut(&mut patch, DIFF_MAX_BYTES);
    Some(DiffFrame { path: path.to_string(), patch, truncated })
}
