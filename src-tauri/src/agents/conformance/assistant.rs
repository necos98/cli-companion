//! Conformita' del contratto `assistant`.

use super::super::contracts::{AgentIntegration, AssistantRuntime};
use super::super::testing::assistant_setup;
use std::path::Path;

/// Un testo che spezzerebbe un protocollo a righe.
const HOSTILE_TEXT: &str = "prima riga\nseconda \"riga\"\r\n{}";

pub(super) fn assistant(i: &dyn AgentIntegration, runtime: &dyn AssistantRuntime) -> Vec<String> {
    let mut v = Vec::new();
    if i.capabilities().chat_bridge.is_none() {
        v.push("assistant: richiede il contratto chat_bridge, per parlare con le sue sessioni".to_string());
    }
    // Una cartella che non esiste: il dialogo non tocca file.
    let mut dialogue = runtime.dialogue(&assistant_setup(Path::new("assistant-conformance")));
    let mut lines = dialogue.opening();
    if lines.is_empty() {
        v.push("assistant: nessuna riga di apertura, quindi nessun segno che la sessione e' pronta".to_string());
    }
    lines.push(dialogue.question(HOSTILE_TEXT));
    lines.extend(dialogue.interrupt());
    lines.extend(dialogue.tool_answer("1", Ok(HOSTILE_TEXT)));
    lines.extend(dialogue.farewell());
    for line in lines {
        if line.is_empty() || line.contains(['\n', '\r']) {
            v.push(format!("assistant: una riga per messaggio, ottenuto {line:?}"));
        }
    }
    for junk in ["", "{}", "[]", "\u{0}"] {
        let signals = dialogue.read(junk);
        if !signals.is_empty() {
            v.push(format!("assistant: la riga {junk:?} non dovrebbe dire nulla: {signals:?}"));
        }
    }
    v
}
