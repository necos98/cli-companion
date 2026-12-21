//! Contratto `AssistantRuntime` di Pi: `pi --mode rpc` (righe JSON in ingresso e in uscita),
//! provato con la versione 1.10.0. Il modello e' quello che l'utente ha scelto in Pi, di
//! qualunque provider.
//!
//! La sessione non ha nulla oltre agli strumenti dell'app:
//! - `--no-builtin-tools`, `--no-extensions` e `--no-mcp` tolgono comandi, file, estensioni e
//!   server MCP dell'utente;
//! - `--no-context-files`, `--no-skills`, `--no-prompt-templates` e `--no-approve` ignorano le sue
//!   istruzioni e quelle dei progetti;
//! - la nostra estensione (`assistant.ts`) registra gli strumenti del server MCP dell'app e
//!   blocca ogni altra chiamata.
//!
//! Non ci si fida: all'inizio di ogni risposta l'estensione dice quali strumenti ha davvero il
//! modello. Con `--no-session` Pi non salva la conversazione.

use super::{version, PiAgent, PROGRAM};
use crate::agents::{AssistantDialogue, AssistantRuntime, AssistantSetup, AssistantSignal, AssistantTrouble};
use crate::platform::Target;
use crate::store::write_atomic;
use serde_json::{json, Value};
use std::process::Command;

/// Nella cartella dell'assistente.
const FILES_DIR: &str = "pi";
const EXTENSION_FILE: &str = "assistant.ts";
const INSTRUCTIONS_FILE: &str = "instructions.md";
const EXTENSION_TEMPLATE: &str = include_str!("assistant.ts");
/// L'estensione di Pi per i modelli locali: `--no-extensions` toglie anche quella.
const LOCAL_MODELS: &str = "builtin:llama.cpp";
/// Lo stato con cui l'estensione dice gli strumenti del modello.
const STATUS_KEY: &str = "cli-companion-tools";
/// Domande brevi e strumenti semplici: conta la prontezza.
const THINKING: &str = "low";
const OPENING_ID: &str = "opening";
/// Le prime 1.0 non conoscono `--no-mcp` e non partono.
const MIN_MINOR: u32 = 1;

impl AssistantRuntime for PiAgent {
    fn prepare(&self, setup: &AssistantSetup) -> Result<Command, String> {
        let dir = setup.files_dir.join(FILES_DIR);
        std::fs::create_dir_all(&dir).map_err(|e| format!("cartella di Pi non creata: {e}"))?;
        // Su file e non sulla riga di comando: `cmd /c` non porta gli a capo.
        let file = |name: &str, content: &str| -> Result<String, String> {
            let path = dir.join(name);
            write_atomic(&path, content).map_err(|e| format!("{name} non scritto: {e}"))?;
            Ok(path.to_string_lossy().into_owned())
        };
        let extension = file(EXTENSION_FILE, &extension(&setup.exe))?;
        let instructions = file(INSTRUCTIONS_FILE, &setup.instructions)?;

        let mut command = Target::Windows.command(PROGRAM);
        command
            .args(["--mode", "rpc", "--no-session", "--thinking", THINKING])
            .args(["--no-builtin-tools", "--no-extensions", "--no-mcp"])
            .args(["--no-context-files", "--no-skills", "--no-prompt-templates", "--no-themes", "--no-approve"])
            .args(["--system-prompt", &instructions, "-e", LOCAL_MODELS, "-e", &extension]);
        Ok(command)
    }

    fn dialogue(&self, setup: &AssistantSetup) -> Box<dyn AssistantDialogue> {
        Box::new(PiDialogue { tools: setup.tool_names(), failure: None })
    }

    fn supports(&self, found: Option<&str>) -> bool {
        version::is_supported(found) && found.and_then(minor).is_some_and(|minor| minor >= MIN_MINOR)
    }
}

/// Versione minore (`1.6.0` -> 6).
fn minor(version: &str) -> Option<u32> {
    version.split('.').nth(1)?.parse().ok()
}

fn extension(exe: &str) -> String {
    EXTENSION_TEMPLATE
        .replace("\r\n", "\n")
        .replace("__SERVER_COMMAND__", &json!([exe, "--mcp"]).to_string())
        .replace("__STATUS_KEY__", &json!(STATUS_KEY).to_string())
}

struct PiDialogue {
    tools: Vec<String>,
    /// L'errore dell'ultimo messaggio: la fine della risposta non lo ripete, e un nuovo tentativo
    /// di Pi puo' ancora rimediare.
    failure: Option<Failure>,
}

#[derive(Clone)]
enum Failure {
    Known(AssistantTrouble),
    Unknown,
}

impl AssistantDialogue for PiDialogue {
    fn opening(&mut self) -> Vec<String> {
        vec![json!({ "id": OPENING_ID, "type": "get_state" }).to_string()]
    }

    fn question(&mut self, text: &str) -> String {
        self.failure = None;
        json!({ "type": "prompt", "message": text }).to_string()
    }

    fn interrupt(&mut self) -> Option<String> {
        Some(json!({ "type": "abort" }).to_string())
    }

    fn read(&mut self, line: &str) -> Vec<AssistantSignal> {
        let Ok(message) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        let signal = match message["type"].as_str() {
            Some("response") => response(&message),
            Some("extension_ui_request") if message["statusKey"] == STATUS_KEY => {
                let listed: Option<Vec<String>> =
                    message["statusText"].as_str().and_then(|text| serde_json::from_str(text).ok());
                Some(AssistantSignal::of_tools(listed.as_deref(), &self.tools))
            }
            Some("message_update") => text_of(&message["assistantMessageEvent"]),
            Some("message_end") if message["message"]["role"] == "assistant" => {
                self.failure = failure_of(&message["message"]);
                None
            }
            Some("agent_settled") => Some(match self.failure.take() {
                Some(Failure::Known(trouble)) => AssistantSignal::Trouble(trouble),
                Some(Failure::Unknown) => AssistantSignal::TurnEnded { failed: true },
                None => AssistantSignal::TurnEnded { failed: message["aborted"] != false },
            }),
            _ => None,
        };
        signal.into_iter().collect()
    }
}

/// Una domanda rifiutata non ha una fine: Pi non l'ha mai cominciata.
fn response(message: &Value) -> Option<AssistantSignal> {
    let accepted = message["success"] == true;
    match message["command"].as_str()? {
        "get_state" if accepted && message["id"] == OPENING_ID => Some(AssistantSignal::Ready),
        "prompt" if !accepted => Some(match message["error"].as_str() {
            Some(error) if lacks_access(error) => AssistantSignal::Trouble(AssistantTrouble::SignedOut),
            _ => AssistantSignal::TurnEnded { failed: true },
        }),
        _ => None,
    }
}

/// Pi lo dice solo a parole: "No API key found for the selected model", "No model selected".
fn lacks_access(error: &str) -> bool {
    ["No API key", "No model", "/login"].iter().any(|sign| error.contains(sign))
}

fn text_of(event: &Value) -> Option<AssistantSignal> {
    match event["type"].as_str()? {
        "text_start" => Some(AssistantSignal::TextStarted),
        "text_delta" => Some(AssistantSignal::Text(event["delta"].as_str()?.to_string())),
        _ => None,
    }
}

/// Il motivo sta in testa al messaggio d'errore, come stato HTTP (`401: {...}`).
fn failure_of(message: &Value) -> Option<Failure> {
    if message["stopReason"] != "error" {
        return None;
    }
    let error = message["errorMessage"].as_str().unwrap_or_default();
    let status: String = error.chars().take_while(char::is_ascii_digit).collect();
    Some(match status.parse::<u16>() {
        Ok(401 | 403) => Failure::Known(AssistantTrouble::SignedOut),
        Ok(402 | 429) => Failure::Known(AssistantTrouble::LimitReached { resets_at: None }),
        Ok(500..=599) => Failure::Known(AssistantTrouble::ServiceUnavailable),
        _ if lacks_access(error) => Failure::Known(AssistantTrouble::SignedOut),
        _ => Failure::Unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::testing::assistant_setup;
    use std::path::Path;

    fn new() -> Box<dyn AssistantDialogue> {
        PiAgent.dialogue(&assistant_setup(Path::new("")))
    }

    fn read(line: Value) -> Vec<AssistantSignal> {
        new().read(&line.to_string())
    }

    fn trouble(trouble: AssistantTrouble) -> Vec<AssistantSignal> {
        vec![AssistantSignal::Trouble(trouble)]
    }

    #[test]
    fn the_command_leaves_only_our_extension() {
        let dir = std::env::temp_dir().join(format!("cc-pi-assistant-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let command = PiAgent.prepare(&assistant_setup(&dir)).unwrap();
        let args: Vec<String> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        for flag in [
            "--no-session",
            "--no-builtin-tools",
            "--no-extensions",
            "--no-mcp",
            "--no-context-files",
            "--no-skills",
            "--no-prompt-templates",
            "--no-approve",
        ] {
            assert!(args.iter().any(|a| a == flag), "{flag}");
        }
        assert!(!args.iter().any(|a| a.contains('\n')), "{args:?}");
        let loaded: Vec<&String> = args.windows(2).filter(|pair| pair[0] == "-e").map(|pair| &pair[1]).collect();
        assert_eq!((loaded.len(), loaded[0].as_str()), (2, LOCAL_MODELS));

        let extension = std::fs::read_to_string(loaded[1]).unwrap();
        assert!(!extension.contains("__SERVER_COMMAND__") && !extension.contains("__STATUS_KEY__"));
        assert!(extension.contains(r#"["C:/Program Files/cli-companion/cli-companion.exe","--mcp"]"#));
        let instructions = std::fs::read_to_string(dir.join(FILES_DIR).join(INSTRUCTIONS_FILE)).unwrap();
        assert_eq!(instructions, "Line one\nLine two");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn versions_without_the_options_are_not_enough() {
        for (version, enough) in [("1.10.0", true), ("1.1.0", true), ("1.0.0", false), ("0.80.0", false), ("x", false)]
        {
            assert_eq!(PiAgent.supports(Some(version)), enough, "{version}");
        }
        assert!(!PiAgent.supports(None));
    }

    #[test]
    fn only_the_answer_to_the_opening_means_ready() {
        let state = |id: &str| json!({ "id": id, "type": "response", "command": "get_state", "success": true });
        assert_eq!(read(state(OPENING_ID)), [AssistantSignal::Ready]);
        assert!(read(state("other")).is_empty());
        assert!(read(json!({ "type": "response", "command": "prompt", "success": true })).is_empty());
    }

    #[test]
    fn a_refused_question_ends_at_once() {
        let refused =
            |error: &str| read(json!({ "type": "response", "command": "prompt", "success": false, "error": error }));
        let no_key = "No API key found for the selected model.\n\nUse /login to log into a provider";
        assert_eq!(refused(no_key), trouble(AssistantTrouble::SignedOut));
        assert_eq!(refused("busy"), [AssistantSignal::TurnEnded { failed: true }]);
    }

    #[test]
    fn the_tools_are_those_of_the_model() {
        let status = |text: Value| {
            read(json!({
                "type": "extension_ui_request", "method": "setStatus", "statusKey": STATUS_KEY, "statusText": text,
            }))
        };
        assert_eq!(status(json!(r#"["overview","go_to"]"#)), [AssistantSignal::ToolsVerified]);
        assert_eq!(status(json!("[]")), trouble(AssistantTrouble::MissingTools));
        let unexpected = trouble(AssistantTrouble::UnexpectedTools);
        assert_eq!(status(json!(r#"["overview","go_to","bash"]"#)), unexpected);
        assert_eq!(status(Value::Null), unexpected);
        assert!(read(json!({ "type": "extension_ui_request", "statusKey": "other", "statusText": "[]" })).is_empty());
    }

    #[test]
    fn only_the_text_of_the_answer_is_read() {
        let event = |event: Value| read(json!({ "type": "message_update", "assistantMessageEvent": event }));
        assert_eq!(event(json!({ "type": "text_start" })), [AssistantSignal::TextStarted]);
        assert_eq!(event(json!({ "type": "text_delta", "delta": "Ciao" })), [AssistantSignal::Text("Ciao".into())]);
        assert!(event(json!({ "type": "thinking_delta", "delta": "..." })).is_empty());
    }

    /// La fine di una risposta il cui ultimo messaggio e' `messages.last()`.
    fn settled(messages: &[Value], aborted: Value) -> Vec<AssistantSignal> {
        let mut dialogue = new();
        dialogue.question("Ciao");
        for message in messages {
            let line = json!({ "type": "message_end", "message": message }).to_string();
            assert!(dialogue.read(&line).is_empty());
        }
        dialogue.read(&json!({ "type": "agent_settled", "aborted": aborted }).to_string())
    }

    #[test]
    fn a_turn_ends_with_the_outcome_of_its_last_message() {
        let error = |text: &str| json!({ "role": "assistant", "stopReason": "error", "errorMessage": text });
        let good = json!({ "role": "assistant", "stopReason": "stop" });
        assert_eq!(settled(std::slice::from_ref(&good), json!(false)), [AssistantSignal::TurnEnded { failed: false }]);
        assert_eq!(settled(&[], json!(true)), [AssistantSignal::TurnEnded { failed: true }]);
        let denied = error("401: {\"message\":\"bad key\",\"code\":\"invalid_api_key\"}");
        assert_eq!(settled(std::slice::from_ref(&denied), json!(false)), trouble(AssistantTrouble::SignedOut));
        let limit = AssistantTrouble::LimitReached { resets_at: None };
        assert_eq!(settled(&[error("429: quota")], json!(false)), trouble(limit));
        assert_eq!(settled(&[error("503: x")], json!(false)), trouble(AssistantTrouble::ServiceUnavailable));
        assert_eq!(settled(&[error("fetch failed")], json!(false)), [AssistantSignal::TurnEnded { failed: true }]);
        // Un nuovo tentativo riuscito rimedia.
        assert_eq!(settled(&[denied, good], json!(false)), [AssistantSignal::TurnEnded { failed: false }]);
    }
}
