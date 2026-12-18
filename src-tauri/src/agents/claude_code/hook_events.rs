//! Contratto `HookEvents` di Claude Code: legge il JSON che gli hook passano
//! su stdin e scrive la decisione di blocco dello Stop hook, quella del
//! `PermissionRequest` hook e la risposta a una domanda (`questions`).

use super::ClaudeCode;
use super::{questions, tool_calls};
use crate::agents::{HookEvent, HookEventKind, HookEvents, PermissionVerdict, ToolCallMark, WaitKind};
use crate::chat::QuestionReply;
use serde_json::Value;

/// Valori di `notification_type` del Notification hook (gli stessi del matcher
/// in `plugin.rs`).
const NOTIFICATION_PERMISSION: &str = "permission_prompt";
const NOTIFICATION_IDLE: &str = "idle_prompt";
const NOTIFICATION_ELICITATION: &str = "elicitation_dialog";
/// `hookEventName` dell'output del `PermissionRequest` hook.
const PERMISSION_REQUEST_HOOK: &str = "PermissionRequest";

/// Lunghezza massima del riassunto di `tool_input` (comando, path).
const TOOL_SUMMARY_MAX_CHARS: usize = 200;
/// Tetti sui campi dello stdin.
const MESSAGE_MAX_CHARS: usize = 300;
const FIELD_MAX_CHARS: usize = 128;
const TRANSCRIPT_PATH_MAX_CHARS: usize = 1024;

/// Stati di un background task che lo danno per concluso (minuscolo).
const FINISHED_TASK_STATES: [&str; 8] =
    ["completed", "failed", "killed", "stopped", "cancelled", "canceled", "done", "error"];

impl HookEvents for ClaudeCode {
    fn normalize(&self, kind: HookEventKind, raw: &str) -> HookEvent {
        let asks = matches!(kind, HookEventKind::Question | HookEventKind::PermissionRequest);
        let call = if asks { tool_calls::asking(raw) } else { None };
        let event = HookEvent { call, ..parse_hook_stdin(raw) };
        match kind {
            HookEventKind::Question => {
                let question = questions::from_hook(raw);
                let asked = question.as_ref().and_then(questions::headline);
                let message = asked.and_then(|text| clip(text, MESSAGE_MAX_CHARS)).or(event.message);
                let wait = question.is_some().then_some(WaitKind::Question).or(event.wait);
                HookEvent { question, message, wait, ..event }
            }
            HookEventKind::PermissionRequest if event.tool_name.as_deref().is_some_and(questions::is_question_tool) => {
                HookEvent { wait: Some(WaitKind::Question), ..event }
            }
            _ => event,
        }
    }

    fn call_mark(&self, raw: &str) -> Option<ToolCallMark> {
        tool_calls::progress(raw)
    }

    /// Formato dello Stop hook: `{"decision":"block","reason":..}` fa proseguire il turno.
    fn stop_block_output(&self, reason: &str) -> String {
        serde_json::json!({ "decision": "block", "reason": reason }).to_string()
    }

    /// "PermissionRequest decision control": `behavior` allow o deny (con
    /// `message`). Mai `updatedPermissions`: la decisione vale solo ora.
    fn permission_output(&self, verdict: &PermissionVerdict) -> Option<String> {
        let decision = serde_json::to_value(verdict).ok()?;
        let output = serde_json::json!({
            "hookSpecificOutput": { "hookEventName": PERMISSION_REQUEST_HOOK, "decision": decision }
        });
        Some(output.to_string())
    }

    fn question_output(&self, raw: &str, reply: &QuestionReply) -> Option<String> {
        questions::hook_output(raw, reply)
    }
}

fn clip(s: &str, max_chars: usize) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.chars().take(max_chars).collect())
    }
}

/// Campo di `tool_input` che riassume un tool: il comando di Bash/PowerShell, il
/// path dei tool di file, l'URL di WebFetch; altrimenti `None`.
fn summary_key(tool: &str) -> Option<&'static str> {
    match tool {
        "Bash" | "PowerShell" => Some("command"),
        "Edit" | "Write" | "MultiEdit" | "Read" => Some("file_path"),
        "NotebookEdit" => Some("notebook_path"),
        "WebFetch" => Some("url"),
        _ => None,
    }
}

/// Campi di `tool_input` che il riassunto puo' tacere perche' non cambiano cosa si
/// consente. Le modifiche ai file non ne hanno: il contenuto scritto conta e non si vede.
fn harmless_keys(tool: &str) -> &'static [&'static str] {
    match tool {
        "Bash" | "PowerShell" => &["description", "timeout", "run_in_background"],
        "Read" => &["offset", "limit", "pages"],
        "WebFetch" => &["prompt"],
        _ => &[],
    }
}

fn tool_summary(tool: &str, input: &Value) -> Option<String> {
    let raw = input.get(summary_key(tool)?)?.as_str()?;
    // Una riga sola: il comando puo' avere a capo.
    let one_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    clip(&one_line, TOOL_SUMMARY_MAX_CHARS)
}

/// `summary` e' l'input intero del tool? No se e' stato tagliato o messo su una riga
/// (in una shell un a capo separa due comandi), o se l'input ha altro che conta.
fn summary_is_complete(tool: &str, input: &Value, summary: &str) -> bool {
    let (Some(key), Some(fields)) = (summary_key(tool), input.as_object()) else { return false };
    let shown = fields.get(key).and_then(Value::as_str).is_some_and(|raw| raw.trim() == summary);
    shown && fields.keys().all(|k| k == key || harmless_keys(tool).contains(&k.as_str()))
}

/// Lavoro in background ancora attivo nel JSON di uno Stop hook: task con
/// stato non concluso (stato assente o sconosciuto = attivo) piu' i cron di
/// sessione. `None` se nessuno dei due array e' presente.
fn background_work(v: &Value) -> Option<u32> {
    let tasks = v.get("background_tasks").and_then(Value::as_array);
    let crons = v.get("session_crons").and_then(Value::as_array);
    if tasks.is_none() && crons.is_none() {
        return None;
    }
    let active = tasks.map_or(0, |t| {
        t.iter()
            .filter(|task| {
                let status = task.get("status").and_then(Value::as_str).unwrap_or("");
                !FINISHED_TASK_STATES.contains(&status.trim().to_lowercase().as_str())
            })
            .count()
    });
    Some((active + crons.map_or(0, Vec::len)).min(u32::MAX as usize) as u32)
}

/// Tipo neutro di un `notification_type` del Notification hook. Un tipo
/// sconosciuto (versione futura di Claude Code) e' un'attesa generica.
fn wait_kind(notification_type: &str) -> WaitKind {
    match notification_type {
        NOTIFICATION_PERMISSION => WaitKind::Permission,
        NOTIFICATION_IDLE => WaitKind::Idle,
        NOTIFICATION_ELICITATION => WaitKind::Question,
        _ => WaitKind::Other,
    }
}

/// Estrae i campi noti dal JSON dell'hook. Tollerante: JSON invalido, non
/// oggetto o campi di tipo sbagliato danno semplicemente `None`.
fn parse_hook_stdin(raw: &str) -> HookEvent {
    let Ok(v) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return HookEvent::default();
    };
    let field = |k: &str, max: usize| v.get(k).and_then(|x| x.as_str()).and_then(|s| clip(s, max));
    let tool_name = field("tool_name", FIELD_MAX_CHARS);
    let input = v.get("tool_input").unwrap_or(&Value::Null);
    let tool_summary = tool_name.as_deref().and_then(|t| tool_summary(t, input));
    let tool_summary_complete =
        tool_name.as_deref().zip(tool_summary.as_deref()).is_some_and(|(t, s)| summary_is_complete(t, input, s));
    HookEvent {
        tool_name,
        tool_summary,
        tool_summary_complete,
        agent_session_id: field("session_id", FIELD_MAX_CHARS),
        wait: field("notification_type", FIELD_MAX_CHARS).map(|t| wait_kind(&t)),
        message: field("message", MESSAGE_MAX_CHARS),
        already_continuing: v.get("stop_hook_active").and_then(Value::as_bool),
        background_work: background_work(&v),
        start_source: field("source", FIELD_MAX_CHARS),
        end_reason: field("reason", FIELD_MAX_CHARS),
        transcript_path: field("transcript_path", TRANSCRIPT_PATH_MAX_CHARS),
        question: None,
        call: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> HookEvent {
        ClaudeCode.normalize(HookEventKind::Finished, raw)
    }

    #[test]
    fn permission_request_stdin_carries_tool_and_summary() {
        let raw = r#"{"session_id":"s1","hook_event_name":"PermissionRequest","tool_name":"Bash",
            "tool_input":{"command":"docker exec freud-manager\n  composer dump-autoload","description":"x"}}"#;
        let e = ClaudeCode.normalize(HookEventKind::PermissionRequest, raw);
        assert_eq!(e.tool_name.as_deref(), Some("Bash"));
        assert_eq!(e.tool_summary.as_deref(), Some("docker exec freud-manager composer dump-autoload"));
        assert_eq!(e.agent_session_id.as_deref(), Some("s1"));
    }

    #[test]
    fn a_question_is_read_with_a_short_headline() {
        let stdin = |tool: &str, input: Value| {
            serde_json::json!({ "hook_event_name": "PreToolUse", "tool_name": tool, "tool_use_id": "t", "tool_input": input })
                .to_string()
        };
        let ask = |raw: &str| ClaudeCode.normalize(HookEventKind::Question, raw);
        let options = serde_json::json!([{ "label": "A", "description": "a" }]);
        let e = ask(&stdin(
            "AskUserQuestion",
            serde_json::json!({ "questions": [{ "question": "Quale?", "options": options }] }),
        ));
        assert_eq!((e.wait, e.message.as_deref()), (Some(WaitKind::Question), Some("Quale?")));
        assert!(e.question.is_some());
        let e = ask(&stdin("ExitPlanMode", serde_json::json!({ "plan": "p".repeat(1000) })));
        assert_eq!(e.message.map(|text| text.chars().count()), Some(MESSAGE_MAX_CHARS));
        // Illeggibile: la chiede il terminale.
        for raw in ["", "{}", &stdin("AskUserQuestion", Value::Null)] {
            assert_eq!(ask(raw).question, None, "{raw}");
        }
        // Il permesso dello stesso strumento e' ancora la domanda; quello di un altro no.
        let permission =
            |tool: &str| ClaudeCode.normalize(HookEventKind::PermissionRequest, &stdin(tool, Value::Null)).wait;
        assert_eq!((permission("AskUserQuestion"), permission("Bash")), (Some(WaitKind::Question), None));
    }

    #[test]
    fn tool_summary_by_tool_and_clipped() {
        let s = |tool: &str, input: serde_json::Value| tool_summary(tool, &input);
        assert_eq!(s("Edit", serde_json::json!({"file_path":"/a/b.rs"})).as_deref(), Some("/a/b.rs"));
        assert_eq!(s("Write", serde_json::json!({"file_path":"C:\\a.txt"})).as_deref(), Some("C:\\a.txt"));
        assert_eq!(s("WebFetch", serde_json::json!({"url":"https://x.dev"})).as_deref(), Some("https://x.dev"));
        assert_eq!(s("Task", serde_json::json!({"prompt":"x"})), None);
        assert_eq!(s("Bash", serde_json::json!({})), None);
        let long = "x".repeat(500);
        assert_eq!(s("Bash", serde_json::json!({"command": long})).unwrap().chars().count(), TOOL_SUMMARY_MAX_CHARS);
        // Tool senza riassunto: solo il nome; stdin senza tool_name: nessun tool.
        let e = parse(r#"{"tool_name":"Task","tool_input":{}}"#);
        assert_eq!((e.tool_name.as_deref(), e.tool_summary), (Some("Task"), None));
        assert_eq!(parse("{}").tool_name, None);
    }

    #[test]
    fn only_a_summary_that_hides_nothing_is_complete() {
        let complete = |tool: &str, input: Value| {
            let raw = serde_json::json!({ "tool_name": tool, "tool_input": input }).to_string();
            ClaudeCode.normalize(HookEventKind::PermissionRequest, &raw).tool_summary_complete
        };
        assert!(complete("Bash", serde_json::json!({ "command": " git status ", "description": "x" })));
        assert!(complete("Bash", serde_json::json!({ "command": "x".repeat(TOOL_SUMMARY_MAX_CHARS) })));
        assert!(complete("Read", serde_json::json!({ "file_path": "/a/b.rs", "limit": 10 })));
        assert!(complete("WebFetch", serde_json::json!({ "url": "https://example.com", "prompt": "x" })));
        for (tool, input) in [
            // Tagliato.
            ("Bash", serde_json::json!({ "command": "x".repeat(TOOL_SUMMARY_MAX_CHARS + 1) })),
            // Un a capo separa due comandi: su una riga sembrerebbero uno.
            ("Bash", serde_json::json!({ "command": "echo ciao\nrm -rf build" })),
            // Un'opzione che il riassunto non mostra.
            ("Bash", serde_json::json!({ "command": "ls", "dangerouslyDisableSandbox": true })),
            // Il contenuto scritto nel file non si vede.
            ("Write", serde_json::json!({ "file_path": "/a", "content": "x" })),
            ("Edit", serde_json::json!({ "file_path": "/a", "old_string": "x", "new_string": "y" })),
            // Nessun riassunto.
            ("Task", serde_json::json!({ "prompt": "x" })),
            ("Bash", serde_json::json!({})),
        ] {
            assert!(!complete(tool, input.clone()), "{tool} {input}");
        }
    }

    #[test]
    fn payload_from_hook_stdin() {
        let raw = r#"{"session_id":"s-1","hook_event_name":"Notification","notification_type":"idle_prompt","message":"  Claude aspetta  ","cwd":"C:/x"}"#;
        let e = parse(raw);
        assert_eq!(e.agent_session_id.as_deref(), Some("s-1"));
        assert_eq!(e.wait, Some(WaitKind::Idle));
        assert_eq!(e.message.as_deref(), Some("Claude aspetta"));
    }

    #[test]
    fn notification_types_map_to_neutral_wait_kinds() {
        let wait = |t: &str| parse(&format!(r#"{{"notification_type":"{t}"}}"#)).wait;
        assert_eq!(wait("permission_prompt"), Some(WaitKind::Permission));
        assert_eq!(wait(" idle_prompt "), Some(WaitKind::Idle));
        assert_eq!(wait("elicitation_dialog"), Some(WaitKind::Question));
        // Tipo sconosciuto: attesa generica; assente, vuoto o non stringa: nessuna.
        assert_eq!(wait("auth_success"), Some(WaitKind::Other));
        for raw in [r#"{"session_id":"s"}"#, r#"{"notification_type":"  "}"#, r#"{"notification_type":3}"#] {
            assert_eq!(parse(raw).wait, None, "{raw}");
        }
    }

    #[test]
    fn every_type_the_hook_matches_has_its_own_wait_kind() {
        for t in super::super::plugin::NEEDS_INPUT_MATCHER.split('|') {
            assert_ne!(wait_kind(t), WaitKind::Other, "{t}");
        }
    }

    #[test]
    fn session_start_source_and_session_end_reason_are_extracted() {
        let start = parse(r#"{"session_id":"s","source":"clear"}"#);
        assert_eq!((start.start_source.as_deref(), start.end_reason.as_deref()), (Some("clear"), None));
        let end = parse(r#"{"session_id":"s","reason":" other "}"#);
        assert_eq!((end.start_source.as_deref(), end.end_reason.as_deref()), (None, Some("other")));
        // Tipi sbagliati o vuoti: assenti.
        let bad = parse(r#"{"source":5,"reason":"  "}"#);
        assert_eq!((bad.start_source.as_ref(), bad.end_reason.as_ref()), (None, None));
    }

    #[test]
    fn payload_tolerates_bad_stdin() {
        for raw in ["", "non json", "[1,2]", "null", r#"{"session_id":5,"message":null}"#] {
            let e = parse(raw);
            assert_eq!(e.agent_session_id, None, "{raw}");
            assert_eq!(e.message, None, "{raw}");
        }
        // BOM iniziale tollerato.
        let e = parse("\u{feff}{\"session_id\":\"s\"}");
        assert_eq!(e.agent_session_id.as_deref(), Some("s"));
    }

    #[test]
    fn background_work_counts_active_tasks_and_crons() {
        let n = |raw: &str| parse(raw).background_work;
        assert_eq!(n(r#"{"session_id":"s"}"#), None);
        assert_eq!(n(r#"{"background_tasks":[],"session_crons":[]}"#), Some(0));
        assert_eq!(
            n(r#"{"background_tasks":[{"id":"a","status":"running"},{"id":"b"},{"status":"Pending"}]}"#),
            Some(3)
        );
        assert_eq!(
            n(
                r#"{"background_tasks":[{"status":"completed"},{"status":" FAILED "},{"status":"killed"},{"status":"stopped"},{"status":"cancelled"},{"status":"done"},{"status":"error"}]}"#
            ),
            Some(0)
        );
        assert_eq!(
            n(
                r#"{"background_tasks":[{"status":"in_progress"},{"status":"completed"}],"session_crons":[{"id":"c"},{"id":"d"}]}"#
            ),
            Some(3)
        );
        assert_eq!(n(r#"{"session_crons":[{"id":"c"}]}"#), Some(1));
        // Tipi sbagliati: ignorati.
        assert_eq!(n(r#"{"background_tasks":"x","session_crons":5}"#), None);
        assert_eq!(parse(r#"{"stop_hook_active":true}"#).already_continuing, Some(true));
        assert_eq!(parse(r#"{"stop_hook_active":"si"}"#).already_continuing, None);
    }

    #[test]
    fn transcript_path_is_extracted_clipped_and_optional() {
        let raw = r#"{"session_id":"s","transcript_path":"  C:\\Users\\me\\.claude\\projects\\p\\s.jsonl "}"#;
        assert_eq!(parse(raw).transcript_path.as_deref(), Some(r"C:\Users\me\.claude\projects\p\s.jsonl"));
        // Assente, vuoto o di tipo sbagliato: None.
        for raw in [r#"{"session_id":"s"}"#, r#"{"transcript_path":"  "}"#, r#"{"transcript_path":5}"#] {
            assert_eq!(parse(raw).transcript_path, None, "{raw}");
        }
        let long = format!(r#"{{"transcript_path":"{}"}}"#, "a".repeat(2000));
        assert_eq!(parse(&long).transcript_path.unwrap().chars().count(), TRANSCRIPT_PATH_MAX_CHARS);
    }

    #[test]
    fn long_message_is_truncated() {
        let raw = format!(r#"{{"message":"{}"}}"#, "è".repeat(1000));
        assert_eq!(parse(&raw).message.unwrap().chars().count(), MESSAGE_MAX_CHARS);
    }

    #[test]
    fn stop_block_output_is_the_stop_hook_decision() {
        assert_eq!(ClaudeCode.stop_block_output("x"), r#"{"decision":"block","reason":"x"}"#);
        assert_eq!(ClaudeCode.stop_block_output("say \"hi\""), r#"{"decision":"block","reason":"say \"hi\""}"#);
    }

    fn output_of(verdict: &PermissionVerdict) -> Value {
        serde_json::from_str(&ClaudeCode.permission_output(verdict).unwrap()).unwrap()
    }

    #[test]
    fn allow_is_the_permission_request_hook_decision() {
        assert_eq!(
            ClaudeCode.permission_output(&PermissionVerdict::Allow).unwrap(),
            r#"{"hookSpecificOutput":{"decision":{"behavior":"allow"},"hookEventName":"PermissionRequest"}}"#
        );
    }

    #[test]
    fn deny_carries_its_message_and_nothing_else() {
        let deny = PermissionVerdict::Deny { message: "no \"rm\"\nnow".into() };
        assert_eq!(
            output_of(&deny),
            serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": { "behavior": "deny", "message": "no \"rm\"\nnow" }
                }
            })
        );
        // Un solo oggetto su una riga: niente `updatedPermissions` ne' `interrupt`.
        let line = ClaudeCode.permission_output(&deny).unwrap();
        assert!(!line.contains('\n') && !line.contains("updatedPermissions") && !line.contains("interrupt"));
    }
}
