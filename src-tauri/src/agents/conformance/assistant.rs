//! Conformita' del contratto `assistant`.

use super::super::contracts::{AgentIntegration, AssistantRuntime};

/// Un testo che spezzerebbe un protocollo a righe.
const HOSTILE_TEXT: &str = "prima riga\nseconda \"riga\"\r\n{}";

pub(super) fn assistant(i: &dyn AgentIntegration, runtime: &dyn AssistantRuntime) -> Vec<String> {
    let mut v = Vec::new();
    if i.capabilities().chat_bridge.is_none() {
        v.push("assistant: richiede il contratto chat_bridge, per parlare con le sue sessioni".to_string());
    }
    let mut lines = runtime.opening();
    lines.extend([runtime.question(HOSTILE_TEXT), runtime.interrupt()]);
    for line in lines {
        if line.is_empty() || line.contains(['\n', '\r']) {
            v.push(format!("assistant: una riga per messaggio, ottenuto {line:?}"));
        }
    }
    for junk in ["", "{}", "[]", "\u{0}"] {
        let signals = runtime.read(junk, &[]);
        if !signals.is_empty() {
            v.push(format!("assistant: la riga {junk:?} non dovrebbe dire nulla: {signals:?}"));
        }
    }
    v
}
