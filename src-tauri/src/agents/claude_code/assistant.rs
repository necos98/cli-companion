//! Contratto `AssistantRuntime` di Claude Code: `claude -p` con righe JSON in ingresso e
//! in uscita (il protocollo dei suoi SDK), verificato con la versione 2.1.353.
//!
//! La sessione non ha nulla oltre agli strumenti MCP dell'app:
//! - `--tools ""` e `--restricted` tolgono shell, file e web;
//! - `--strict-mcp-config` ignora ogni altro server MCP;
//! - `--setting-sources ""` non legge impostazioni, hook e istruzioni dell'utente o dei
//!   progetti, e `disableAllHooks` spegne anche quelli dei plugin;
//! - `--permission-prompts none`: cio' che non e' gia' permesso e' negato.
//!
//! Un'opzione puo' cambiare significato con una versione nuova, quindi non ci si fida: la
//! riga `init` di ogni turno elenca gli strumenti veri, e uno in piu' ferma la sessione
//! prima che il modello lo usi (`AssistantTrouble::UnexpectedTools`).

use super::models::HAIKU;
use super::ClaudeCode;
use crate::agents::{AssistantDialogue, AssistantRuntime, AssistantSetup, AssistantSignal, AssistantTrouble};
use crate::platform::Target;
use crate::store::write_atomic;
use serde_json::{json, Value};
use std::process::Command;

/// Il server MCP dell'app in questa sessione: gli strumenti si chiamano `mcp__<server>__<nome>`.
const SERVER: &str = "companion";
const MCP_FILE: &str = "mcp.json";
const SETTINGS_FILE: &str = "settings.json";
const INSTRUCTIONS_FILE: &str = "instructions.md";
/// Domande brevi e strumenti semplici: conta la prontezza.
const EFFORT: &str = "low";
const OPENING_ID: &str = "opening";
const INTERRUPT_ID: &str = "interrupt";
/// Variabili che dicono "sei dentro una sessione di Claude Code": l'app puo' essere stata
/// lanciata da una, ma la sua sessione e' a parte.
const OUTER_SESSION_VARS: [&str; 2] = ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"];

fn tool_name(name: &str) -> String {
    format!("mcp__{SERVER}__{name}")
}

impl AssistantRuntime for ClaudeCode {
    fn prepare(&self, setup: &AssistantSetup) -> Result<Command, String> {
        let file = |name: &str, content: &str| -> Result<String, String> {
            let path = setup.files_dir.join(name);
            write_atomic(&path, content).map_err(|e| format!("{name} non scritto: {e}"))?;
            Ok(path.to_string_lossy().into_owned())
        };
        // Su file e non sulla riga di comando: `cmd /c` non porta gli a capo.
        let server = json!({ "command": setup.exe, "args": ["--mcp"], "alwaysLoad": true });
        let mcp = file(MCP_FILE, &json!({ "mcpServers": { SERVER: server } }).to_string())?;
        let settings = file(SETTINGS_FILE, &json!({ "disableAllHooks": true }).to_string())?;
        let instructions = file(INSTRUCTIONS_FILE, &setup.instructions)?;
        let allowed = setup.tools.iter().map(|tool| tool_name(&tool.name)).collect::<Vec<_>>().join(",");

        let mut command = Target::Windows.command("claude");
        command
            .args(["-p", "--verbose", "--include-partial-messages"])
            .args(["--input-format", "stream-json", "--output-format", "stream-json"])
            .args(["--model", HAIKU, "--effort", EFFORT])
            .args(["--tools", "", "--restricted", "--strict-mcp-config", "--setting-sources", ""])
            .args(["--permission-prompts", "none", "--disable-slash-commands", "--no-session-persistence"])
            .args(["--settings", &settings, "--system-prompt-file", &instructions])
            .args(["--mcp-config", &mcp, "--allowedTools", &allowed]);
        for name in OUTER_SESSION_VARS {
            command.env_remove(name);
        }
        Ok(command)
    }

    fn dialogue(&self, setup: &AssistantSetup) -> Box<dyn AssistantDialogue> {
        Box::new(ClaudeDialogue { tools: setup.tools.iter().map(|tool| tool_name(&tool.name)).collect() })
    }
}

/// Il protocollo non chiede di ricordare nulla: solo i nomi attesi, come li chiama Claude Code.
struct ClaudeDialogue {
    tools: Vec<String>,
}

impl AssistantDialogue for ClaudeDialogue {
    fn opening(&mut self) -> Vec<String> {
        vec![control(OPENING_ID, "initialize")]
    }

    fn question(&mut self, text: &str) -> String {
        json!({ "type": "user", "message": { "role": "user", "content": text } }).to_string()
    }

    fn interrupt(&mut self) -> Option<String> {
        Some(control(INTERRUPT_ID, "interrupt"))
    }

    fn read(&mut self, line: &str) -> Vec<AssistantSignal> {
        let Ok(message) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        match message["type"].as_str() {
            Some("control_response") if message["response"]["request_id"] == OPENING_ID => vec![AssistantSignal::Ready],
            Some("system") if message["subtype"] == "init" => {
                vec![check_tools(&message, &self.tools)]
            }
            Some("stream_event") => text_of(&message["event"]).into_iter().collect(),
            Some("assistant") => trouble_of(&message).map(AssistantSignal::Trouble).into_iter().collect(),
            Some("rate_limit_event") => rejected(&message).map(AssistantSignal::Trouble).into_iter().collect(),
            Some("result") => vec![AssistantSignal::TurnEnded { failed: message["is_error"] != false }],
            _ => Vec::new(),
        }
    }
}

fn control(id: &str, subtype: &str) -> String {
    json!({ "type": "control_request", "request_id": id, "request": { "subtype": subtype } }).to_string()
}

/// Gli strumenti veri della sessione sono tutti e soli quelli dell'assistente?
fn check_tools(init: &Value, expected: &[String]) -> AssistantSignal {
    let listed: Option<Vec<&str>> =
        init["tools"].as_array().and_then(|all| all.iter().map(Value::as_str).collect::<Option<Vec<_>>>());
    match init["mcp_servers"].as_array() {
        Some(servers) if servers.iter().all(|server| server["name"] == SERVER) => {
            AssistantSignal::of_tools(listed.as_deref(), expected)
        }
        // Senza l'elenco non si puo' sapere: vale come un server di troppo.
        _ => AssistantSignal::Trouble(AssistantTrouble::UnexpectedTools),
    }
}

fn text_of(event: &Value) -> Option<AssistantSignal> {
    match event["type"].as_str()? {
        "content_block_start" if event["content_block"]["type"] == "text" => Some(AssistantSignal::TextStarted),
        "content_block_delta" if event["delta"]["type"] == "text_delta" => {
            Some(AssistantSignal::Text(event["delta"]["text"].as_str()?.to_string()))
        }
        _ => None,
    }
}

/// Il motivo di una risposta sintetica: la scrive Claude Code quando il servizio rifiuta.
fn trouble_of(message: &Value) -> Option<AssistantTrouble> {
    match message["error"].as_str()? {
        "authentication_failed" | "oauth_org_not_allowed" => Some(AssistantTrouble::SignedOut),
        "rate_limit" | "billing_error" => Some(AssistantTrouble::LimitReached { resets_at: None }),
        "server_error" | "overloaded" => Some(AssistantTrouble::ServiceUnavailable),
        _ => None,
    }
}

fn rejected(message: &Value) -> Option<AssistantTrouble> {
    let info = &message["rate_limit_info"];
    let resets_at = info["resetsAt"].as_i64();
    (info["status"] == "rejected").then_some(AssistantTrouble::LimitReached { resets_at })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::testing::assistant_setup;
    use std::path::{Path, PathBuf};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cc-claude-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn dialogue() -> Box<dyn AssistantDialogue> {
        ClaudeCode.dialogue(&assistant_setup(Path::new("")))
    }

    fn read(line: Value) -> Vec<AssistantSignal> {
        dialogue().read(&line.to_string())
    }

    fn init(tools: Value, servers: Value) -> Vec<AssistantSignal> {
        read(json!({ "type": "system", "subtype": "init", "tools": tools, "mcp_servers": servers }))
    }

    #[test]
    fn the_command_leaves_only_the_tools_of_the_app() {
        let dir = temp_dir("assistant");
        let command = ClaudeCode.prepare(&assistant_setup(&dir)).unwrap();
        let args: Vec<String> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        let after =
            |flag: &str| args[args.iter().position(|a| a == flag).unwrap_or_else(|| panic!("{flag}")) + 1].as_str();
        assert_eq!((after("--tools"), after("--setting-sources")), ("", ""));
        assert_eq!(after("--permission-prompts"), "none");
        assert_eq!(after("--allowedTools"), "mcp__companion__overview,mcp__companion__go_to");
        for flag in ["--restricted", "--strict-mcp-config", "--no-session-persistence", "--disable-slash-commands"] {
            assert!(args.iter().any(|a| a == flag), "{flag}");
        }
        assert!(!args.iter().any(|a| a.contains("dangerously") || a.contains('\n')), "{args:?}");

        let saved = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(saved(INSTRUCTIONS_FILE), "Line one\nLine two");
        let mcp: Value = serde_json::from_str(&saved(MCP_FILE)).unwrap();
        assert_eq!(mcp["mcpServers"].as_object().unwrap().keys().collect::<Vec<_>>(), [SERVER]);
        assert_eq!(mcp["mcpServers"][SERVER]["args"], json!(["--mcp"]));
        assert_eq!(serde_json::from_str::<Value>(&saved(SETTINGS_FILE)).unwrap()["disableAllHooks"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lines_to_the_process_are_single_json_lines() {
        let text = "prima\nseconda \"riga\"";
        let mut dialogue = dialogue();
        for line in [dialogue.question(text), dialogue.interrupt().unwrap(), dialogue.opening().remove(0)] {
            assert!(!line.contains('\n') && serde_json::from_str::<Value>(&line).is_ok(), "{line}");
        }
        let question: Value = serde_json::from_str(&dialogue.question(text)).unwrap();
        assert_eq!(question["message"]["content"], text);
    }

    #[test]
    fn only_the_answer_to_the_opening_means_ready() {
        let response = |id: &str| json!({ "type": "control_response", "response": { "request_id": id } });
        assert_eq!(read(response(OPENING_ID)), [AssistantSignal::Ready]);
        assert!(read(response(INTERRUPT_ID)).is_empty());
    }

    #[test]
    fn an_extra_tool_or_server_is_trouble() {
        let ours = json!([{ "name": SERVER, "status": "connected" }]);
        let all = json!(["mcp__companion__overview", "mcp__companion__go_to"]);
        assert_eq!(init(all.clone(), ours.clone()), [AssistantSignal::ToolsVerified]);
        let unexpected = [AssistantSignal::Trouble(AssistantTrouble::UnexpectedTools)];
        let shell = json!(["mcp__companion__overview", "mcp__companion__go_to", "Bash"]);
        assert_eq!(init(shell, ours.clone()), unexpected);
        assert_eq!(init(json!(["mcp__other__overview"]), ours.clone()), unexpected);
        assert_eq!(init(all, json!([{ "name": SERVER }, { "name": "gmail" }])), unexpected);
        // Un elenco assente o illeggibile non rassicura.
        assert_eq!(init(Value::Null, ours.clone()), unexpected);
        assert_eq!(init(json!([{ "name": "Bash" }]), ours.clone()), unexpected);
        assert_eq!(init(json!([]), ours), [AssistantSignal::Trouble(AssistantTrouble::MissingTools)]);
    }

    #[test]
    fn only_the_text_of_the_answer_is_read() {
        let event = |event: Value| read(json!({ "type": "stream_event", "event": event }));
        let start = |kind: &str| json!({ "type": "content_block_start", "content_block": { "type": kind } });
        assert_eq!(event(start("text")), [AssistantSignal::TextStarted]);
        assert!(event(start("thinking")).is_empty());
        let delta = |delta: Value| json!({ "type": "content_block_delta", "delta": delta });
        let text = event(delta(json!({ "type": "text_delta", "text": "Ciao" })));
        assert_eq!(text, [AssistantSignal::Text("Ciao".into())]);
        assert!(event(delta(json!({ "type": "thinking_delta", "thinking": "..." }))).is_empty());
    }

    #[test]
    fn refusals_of_the_service_have_a_reason() {
        let refused = |error: &str| read(json!({ "type": "assistant", "error": error, "message": {} }));
        let trouble = |t| [AssistantSignal::Trouble(t)];
        assert_eq!(refused("authentication_failed"), trouble(AssistantTrouble::SignedOut));
        assert_eq!(refused("rate_limit"), trouble(AssistantTrouble::LimitReached { resets_at: None }));
        assert_eq!(refused("server_error"), trouble(AssistantTrouble::ServiceUnavailable));
        assert!(refused("something_new").is_empty());
        let limit = |status: &str| {
            read(
                json!({ "type": "rate_limit_event", "rate_limit_info": { "status": status, "resetsAt": 1_797_652_800 } }),
            )
        };
        assert!(limit("allowed").is_empty());
        assert_eq!(limit("rejected"), trouble(AssistantTrouble::LimitReached { resets_at: Some(1_797_652_800) }));
    }

    #[test]
    fn a_turn_ends_with_its_outcome() {
        let end = |is_error: Value| read(json!({ "type": "result", "is_error": is_error }));
        assert_eq!(end(json!(false)), [AssistantSignal::TurnEnded { failed: false }]);
        assert_eq!(end(json!(true)), [AssistantSignal::TurnEnded { failed: true }]);
        assert_eq!(end(Value::Null), [AssistantSignal::TurnEnded { failed: true }]);
    }

    #[test]
    fn unknown_or_broken_lines_say_nothing() {
        for line in ["", "not json", "[]", "null", r#"{"type":"user"}"#, r#"{"type":"stream_event"}"#] {
            assert!(dialogue().read(line).is_empty(), "{line}");
        }
    }
}
