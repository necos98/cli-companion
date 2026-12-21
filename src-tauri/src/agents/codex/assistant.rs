//! Contratto `AssistantRuntime` di Codex: `codex app-server` su stdin e stdout, provato con la
//! versione 0.179.0.
//!
//! Dal server MCP non si passa: una conversazione normale di Codex ha sempre anche i suoi
//! strumenti (comandi, file, sotto-agenti), qualunque configurazione riceva. Si apre invece una
//! conversazione isolata (`isolatedDynamicTools`), dove il modello ha solo gli strumenti elencati
//! in `dynamicTools`: niente comandi, server MCP o istruzioni dell'utente. Li esegue l'app, a cui
//! Codex li chiede con `item/tool/call`.
//!
//! `isolatedDynamicTools` e' sperimentale e una versione che non lo conosce lo ignora: vale solo
//! se la risposta lo ripete. Come seconda difesa, un elemento della risposta che non sia testo,
//! ragionamento o uno di quegli strumenti ferma la sessione.
//!
//! Modello, provider e accesso restano quelli dell'utente. La conversazione e' `ephemeral`: Codex
//! non la salva.

use super::chat::is_at_least;
use super::{Codex, ID};
use crate::agents::{
    AssistantDialogue, AssistantRuntime, AssistantSetup, AssistantSignal, AssistantToolCall, AssistantToolSpec,
    AssistantTrouble,
};
use crate::platform::Target;
use serde_json::{json, Value};
use std::process::Command;

/// La prima minor con le conversazioni isolate.
const MIN_MINOR: u32 = 179;
/// Gli hook dell'utente non sono strumenti del modello, ma leggerebbero la conversazione.
const NO_HOOKS: &str = "features.hooks=false";
/// Domande brevi e strumenti semplici: conta la prontezza.
const EFFORT: &str = "low";
const OPENING_ID: &str = "opening";
const THREAD_ID: &str = "thread";
const QUESTION_ID: &str = "question";
const INTERRUPT_ID: &str = "interrupt";
/// Codex pretende anche queste istruzioni, oltre a quelle di base, per isolare la conversazione.
const DEVELOPER_INSTRUCTIONS: &str = "Use only the tools of this conversation.";
/// Cio' che una risposta puo' contenere: testo, e gli strumenti dell'assistente.
const EXPECTED_ITEMS: [&str; 5] = ["userMessage", "agentMessage", "reasoning", "dynamicToolCall", "contextCompaction"];
/// Rifiuti dell'accesso, nella stessa risposta, prima di smettere di aspettare i nuovi tentativi
/// di Codex: il primo puo' essere un accesso che sta rinnovando.
const DENIALS_MAX: u32 = 2;
/// JSON-RPC: metodo sconosciuto.
const UNSUPPORTED: i64 = -32601;

impl AssistantRuntime for Codex {
    fn prepare(&self, _: &AssistantSetup) -> Result<Command, String> {
        let mut command = Target::Windows.command(ID);
        command.args(["app-server", "-c", NO_HOOKS]);
        Ok(command)
    }

    fn dialogue(&self, setup: &AssistantSetup) -> Box<dyn AssistantDialogue> {
        Box::new(CodexDialogue { thread_start: thread_start(setup), ..CodexDialogue::default() })
    }

    fn supports(&self, version: Option<&str>) -> bool {
        is_at_least(version, MIN_MINOR)
    }
}

fn thread_start(setup: &AssistantSetup) -> Value {
    let tool = |tool: &AssistantToolSpec| {
        json!({
            "type": "function",
            "name": tool.name,
            "description": tool.description,
            "inputSchema": tool.input_schema,
        })
    };
    json!({
        "cwd": setup.work_dir,
        "ephemeral": true,
        "sandbox": "read-only",
        "approvalPolicy": "never",
        "baseInstructions": setup.instructions,
        "developerInstructions": DEVELOPER_INSTRUCTIONS,
        "environments": [],
        "isolatedDynamicTools": true,
        "dynamicTools": setup.tools.iter().map(tool).collect::<Vec<_>>(),
    })
}

#[derive(Default)]
struct CodexDialogue {
    /// I parametri con cui aprire la conversazione.
    thread_start: Value,
    thread: String,
    /// La risposta in corso, quando Codex le ha dato un id.
    turn: Option<String>,
    /// L'interruzione e' arrivata prima dell'id.
    interrupt_wanted: bool,
    /// Rifiuti dell'accesso nella risposta in corso.
    denials: u32,
    /// Quando torna disponibile il piano, se e' esaurito.
    resets_at: Option<i64>,
}

fn request(id: &str, method: &str, params: &Value) -> String {
    json!({ "id": id, "method": method, "params": params }).to_string()
}

impl AssistantDialogue for CodexDialogue {
    fn opening(&mut self) -> Vec<String> {
        let client = json!({ "name": "cli_companion", "title": "cli-companion", "version": env!("CARGO_PKG_VERSION") });
        let params = json!({ "clientInfo": client, "capabilities": { "experimentalApi": true } });
        vec![request(OPENING_ID, "initialize", &params)]
    }

    fn question(&mut self, text: &str) -> String {
        self.turn = None;
        self.interrupt_wanted = false;
        self.denials = 0;
        let input = json!([{ "type": "text", "text": text, "text_elements": [] }]);
        request(QUESTION_ID, "turn/start", &json!({ "threadId": self.thread, "input": input, "effort": EFFORT }))
    }

    fn interrupt(&mut self) -> Option<String> {
        let Some(turn) = &self.turn else {
            self.interrupt_wanted = true;
            return None;
        };
        Some(request(INTERRUPT_ID, "turn/interrupt", &json!({ "threadId": self.thread, "turnId": turn })))
    }

    fn tool_answer(&mut self, call: &str, outcome: Result<&str, &str>) -> Option<String> {
        // L'id torna com'era: un numero o una stringa.
        let id: Value = serde_json::from_str(call).ok()?;
        let (Ok(text) | Err(text)) = outcome;
        let content = json!([{ "type": "inputText", "text": text }]);
        Some(json!({ "id": id, "result": { "contentItems": content, "success": outcome.is_ok() } }).to_string())
    }

    fn read(&mut self, line: &str) -> Vec<AssistantSignal> {
        let Ok(message) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        let id = &message["id"];
        match message["method"].as_str() {
            Some(method) if id.is_null() => self.notification(method, &message["params"]),
            Some(method) => vec![requested(id, method, &message["params"])],
            None => self.response(id.as_str().unwrap_or_default(), &message),
        }
    }
}

impl CodexDialogue {
    fn response(&mut self, id: &str, message: &Value) -> Vec<AssistantSignal> {
        let (result, refused) = (&message["result"], !message["error"].is_null());
        match id {
            OPENING_ID | THREAD_ID if refused => vec![AssistantSignal::Trouble(AssistantTrouble::MissingTools)],
            OPENING_ID => vec![
                AssistantSignal::Send(json!({ "method": "initialized" }).to_string()),
                AssistantSignal::Send(request(THREAD_ID, "thread/start", &self.thread_start)),
            ],
            THREAD_ID => self.opened(result),
            QUESTION_ID if refused => vec![AssistantSignal::TurnEnded { failed: true }],
            QUESTION_ID => self.answering(&result["turn"]),
            _ => Vec::new(),
        }
    }

    /// La conversazione e' davvero isolata?
    fn opened(&mut self, result: &Value) -> Vec<AssistantSignal> {
        let isolated = result["isolatedDynamicTools"] == true && result["thread"]["environments"] == json!([]);
        match result["thread"]["id"].as_str() {
            Some(thread) if isolated => {
                self.thread = thread.to_string();
                vec![AssistantSignal::ToolsVerified, AssistantSignal::Ready]
            }
            _ => vec![AssistantSignal::Trouble(AssistantTrouble::Outdated)],
        }
    }

    /// L'id della risposta: da qui in poi si puo' interrompere.
    fn answering(&mut self, turn: &Value) -> Vec<AssistantSignal> {
        let Some(id) = turn["id"].as_str() else { return Vec::new() };
        self.turn = Some(id.to_string());
        if !std::mem::take(&mut self.interrupt_wanted) {
            return Vec::new();
        }
        self.interrupt().map(AssistantSignal::Send).into_iter().collect()
    }

    fn notification(&mut self, method: &str, params: &Value) -> Vec<AssistantSignal> {
        let signal = match method {
            "turn/started" => return self.answering(&params["turn"]),
            "item/started" => match params["item"]["type"].as_str() {
                Some("agentMessage") => AssistantSignal::TextStarted,
                Some(kind) if EXPECTED_ITEMS.contains(&kind) => return Vec::new(),
                _ => AssistantSignal::Trouble(AssistantTrouble::UnexpectedTools),
            },
            "item/agentMessage/delta" => match params["delta"].as_str() {
                Some(text) => AssistantSignal::Text(text.to_string()),
                None => return Vec::new(),
            },
            "account/rateLimits/updated" => {
                self.resets_at = exhausted_until(&params["rateLimits"]);
                return Vec::new();
            }
            "error" if self.trouble_of(&params["error"]) == Some(AssistantTrouble::SignedOut) => {
                self.denials += 1;
                if self.denials < DENIALS_MAX {
                    return Vec::new();
                }
                AssistantSignal::Trouble(AssistantTrouble::SignedOut)
            }
            "turn/completed" => {
                self.turn = None;
                let turn = &params["turn"];
                let failed = turn["status"] != "completed";
                self.trouble_of(&turn["error"]).map_or(AssistantSignal::TurnEnded { failed }, AssistantSignal::Trouble)
            }
            _ => return Vec::new(),
        };
        vec![signal]
    }

    /// Il motivo di un errore: una parola, o un oggetto con lo stato HTTP.
    fn trouble_of(&self, error: &Value) -> Option<AssistantTrouble> {
        let info = &error["codexErrorInfo"];
        let limit = AssistantTrouble::LimitReached { resets_at: self.resets_at };
        if let Some(reason) = info.as_str() {
            return match reason {
                "unauthorized" => Some(AssistantTrouble::SignedOut),
                // Del piano, della frequenza o di una delle soglie di spesa.
                limited if limited.ends_with("LimitExceeded") => Some(limit),
                "serverOverloaded" | "internalServerError" | "flexUnavailable" => {
                    Some(AssistantTrouble::ServiceUnavailable)
                }
                _ => None,
            };
        }
        let status = info.as_object()?.values().find_map(|details| details["httpStatusCode"].as_u64());
        match status {
            Some(401) => Some(AssistantTrouble::SignedOut),
            Some(429) => Some(limit),
            _ => Some(AssistantTrouble::ServiceUnavailable),
        }
    }
}

/// Codex chiede qualcosa all'app: uno strumento, o un permesso che qui non esiste.
fn requested(id: &Value, method: &str, params: &Value) -> AssistantSignal {
    match params["tool"].as_str() {
        Some(tool) if method == "item/tool/call" => AssistantSignal::ToolCalled(AssistantToolCall {
            id: id.to_string(),
            name: tool.to_string(),
            arguments: params["arguments"].clone(),
        }),
        _ => {
            let error = json!({ "code": UNSUPPORTED, "message": "not supported" });
            AssistantSignal::Send(json!({ "id": id, "error": error }).to_string())
        }
    }
}

/// Quando si riapre la finestra esaurita del piano; con due esaurite, l'ultima.
fn exhausted_until(limits: &Value) -> Option<i64> {
    ["primary", "secondary"]
        .iter()
        .map(|window| &limits[window])
        .filter(|window| window["usedPercent"].as_f64().is_some_and(|used| used >= 100.0))
        .filter_map(|window| window["resetsAt"].as_i64())
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::testing::assistant_setup;
    use std::path::Path;

    /// La risposta vera a `thread/start`, accorciata.
    const OPENED: &str = r#"{"id":"thread","result":{"isolatedDynamicTools":true,"thread":{"id":"t-1","environments":[],"ephemeral":true}}}"#;

    fn new() -> Box<dyn AssistantDialogue> {
        Codex.dialogue(&assistant_setup(Path::new("C:/app/assistant")))
    }

    /// Una conversazione aperta, con una domanda in corso.
    fn answering() -> Box<dyn AssistantDialogue> {
        let mut dialogue = new();
        dialogue.read(OPENED);
        dialogue.question("Ciao");
        assert!(dialogue.read(r#"{"id":"question","result":{"turn":{"id":"u-1","error":null}}}"#).is_empty());
        dialogue
    }

    fn trouble(trouble: AssistantTrouble) -> Vec<AssistantSignal> {
        vec![AssistantSignal::Trouble(trouble)]
    }

    fn sent(signals: &[AssistantSignal]) -> Vec<Value> {
        let line = |signal: &AssistantSignal| match signal {
            AssistantSignal::Send(line) => serde_json::from_str(line).unwrap(),
            other => panic!("{other:?}"),
        };
        signals.iter().map(line).collect()
    }

    #[test]
    fn the_server_ignores_the_hooks_of_the_user() {
        let command = Codex.prepare(&assistant_setup(Path::new(""))).unwrap();
        let args: Vec<_> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert!(args.ends_with(&["app-server".into(), "-c".into(), NO_HOOKS.into()]), "{args:?}");
    }

    #[test]
    fn the_conversation_has_only_the_tools_of_the_app() {
        let mut dialogue = new();
        let opening: Value = serde_json::from_str(&dialogue.opening()[0]).unwrap();
        assert_eq!(opening["params"]["capabilities"]["experimentalApi"], true);
        let lines = sent(&dialogue.read(r#"{"id":"opening","result":{"userAgent":"cli_companion/0.179.0"}}"#));
        assert_eq!(
            (lines[0]["method"].as_str(), lines[1]["method"].as_str()),
            (Some("initialized"), Some("thread/start"))
        );
        let params = &lines[1]["params"];
        assert_eq!((&params["isolatedDynamicTools"], &params["ephemeral"]), (&json!(true), &json!(true)));
        assert_eq!((&params["environments"], &params["sandbox"]), (&json!([]), &json!("read-only")));
        assert_eq!(params["baseInstructions"], "Line one\nLine two");
        let names: Vec<_> = params["dynamicTools"].as_array().unwrap().iter().map(|tool| &tool["name"]).collect();
        assert_eq!(names, ["overview", "go_to"]);
    }

    #[test]
    fn only_a_confirmed_isolation_is_trusted() {
        assert_eq!(new().read(OPENED), [AssistantSignal::ToolsVerified, AssistantSignal::Ready]);
        // Una versione che ignora il campo apre una conversazione con tutti i suoi strumenti.
        let ignored = r#"{"id":"thread","result":{"thread":{"id":"t-1","environments":[]}}}"#;
        assert_eq!(new().read(ignored), trouble(AssistantTrouble::Outdated));
        let with_shell = OPENED.replace(r#""environments":[]"#, r#""environments":[{"type":"local"}]"#);
        assert_eq!(new().read(&with_shell), trouble(AssistantTrouble::Outdated));
        let refused = r#"{"id":"thread","error":{"code":-32600,"message":"isolatedDynamicTools requires..."}}"#;
        assert_eq!(new().read(refused), trouble(AssistantTrouble::MissingTools));
    }

    #[test]
    fn an_item_that_is_not_ours_stops_the_session() {
        let started = |kind: &str| {
            answering().read(&json!({ "method": "item/started", "params": { "item": { "type": kind } } }).to_string())
        };
        assert_eq!(started("agentMessage"), [AssistantSignal::TextStarted]);
        for kind in ["userMessage", "reasoning", "dynamicToolCall"] {
            assert!(started(kind).is_empty(), "{kind}");
        }
        for kind in ["commandExecution", "fileChange", "mcpToolCall", "webSearch", "somethingNew"] {
            assert_eq!(started(kind), trouble(AssistantTrouble::UnexpectedTools), "{kind}");
        }
    }

    #[test]
    fn a_tool_call_goes_to_the_app_and_back_with_its_id() {
        let mut dialogue = answering();
        for id in [json!(0), json!("c-1")] {
            let params = json!({ "tool": "go_to", "arguments": { "page": "queue" }, "threadId": "t-1" });
            let line = json!({ "id": id, "method": "item/tool/call", "params": params }).to_string();
            let signals = dialogue.read(&line);
            let [AssistantSignal::ToolCalled(call)] = signals.as_slice() else { panic!("{signals:?}") };
            assert_eq!((call.name.as_str(), &call.arguments), ("go_to", &json!({ "page": "queue" })));
            let answer: Value = serde_json::from_str(&dialogue.tool_answer(&call.id, Ok("a\nb")).unwrap()).unwrap();
            let content = json!([{ "type": "inputText", "text": "a\nb" }]);
            assert_eq!(answer, json!({ "id": id, "result": { "contentItems": content, "success": true } }));
            let failed = dialogue.tool_answer(&call.id, Err("no")).unwrap();
            assert!(failed.contains(r#""success":false"#), "{failed}");
        }
    }

    #[test]
    fn any_other_request_is_refused_so_the_turn_does_not_hang() {
        let line = r#"{"id":7,"method":"item/commandExecution/requestApproval","params":{}}"#;
        let answer = sent(&answering().read(line)).remove(0);
        assert_eq!((&answer["id"], &answer["error"]["code"]), (&json!(7), &json!(UNSUPPORTED)));
    }

    #[test]
    fn an_early_interruption_waits_for_the_id_of_the_answer() {
        let stop: Value = serde_json::from_str(&answering().interrupt().unwrap()).unwrap();
        assert_eq!(stop["params"], json!({ "threadId": "t-1", "turnId": "u-1" }));

        let mut early = new();
        early.read(OPENED);
        early.question("Ciao");
        assert_eq!(early.interrupt(), None);
        let started = r#"{"method":"turn/started","params":{"turn":{"id":"u-9"}}}"#;
        assert_eq!(sent(&early.read(started))[0]["params"]["turnId"], "u-9");
        // Una volta sola.
        assert!(early.read(started).is_empty());
    }

    #[test]
    fn text_and_end_of_the_answer() {
        let mut dialogue = answering();
        let delta = r#"{"method":"item/agentMessage/delta","params":{"itemId":"m1","delta":"Ciao"}}"#;
        assert_eq!(dialogue.read(delta), [AssistantSignal::Text("Ciao".into())]);
        for (status, failed) in [("completed", false), ("interrupted", true), ("failed", true)] {
            let turn = json!({ "id": "u-1", "status": status, "error": null });
            let line = json!({ "method": "turn/completed", "params": { "turn": turn } }).to_string();
            assert_eq!(dialogue.read(&line), [AssistantSignal::TurnEnded { failed }]);
        }
    }

    #[test]
    fn refusals_of_the_service_have_a_reason() {
        let ended = |info: Value| {
            let turn = json!({ "status": "failed", "error": { "message": "no", "codexErrorInfo": info } });
            json!({ "method": "turn/completed", "params": { "turn": turn } }).to_string()
        };
        let http = |status: u32| json!({ "httpConnectionFailed": { "httpStatusCode": status } });
        assert_eq!(answering().read(&ended(http(401))), trouble(AssistantTrouble::SignedOut));
        assert_eq!(answering().read(&ended(json!("unauthorized"))), trouble(AssistantTrouble::SignedOut));
        assert_eq!(answering().read(&ended(http(503))), trouble(AssistantTrouble::ServiceUnavailable));
        assert_eq!(answering().read(&ended(json!("other"))), [AssistantSignal::TurnEnded { failed: true }]);

        let mut limited = answering();
        let window = |used: u32, at: i64| json!({ "usedPercent": used, "resetsAt": at });
        let limits = json!({ "primary": window(100, 1_797_652_800), "secondary": window(40, 1_797_999_999) });
        let updated = json!({ "method": "account/rateLimits/updated", "params": { "rateLimits": limits } });
        assert!(limited.read(&updated.to_string()).is_empty());
        let limit = AssistantTrouble::LimitReached { resets_at: Some(1_797_652_800) };
        assert_eq!(limited.read(&ended(json!("usageLimitExceeded"))), trouble(limit));
    }

    #[test]
    fn a_repeated_denial_does_not_wait_for_all_the_attempts() {
        let error = r#"{"method":"error","params":{"error":{"message":"Reconnecting... 1/5","codexErrorInfo":{"responseStreamDisconnected":{"httpStatusCode":401}}},"willRetry":true}}"#;
        let mut dialogue = answering();
        assert!(dialogue.read(error).is_empty());
        assert_eq!(dialogue.read(error), trouble(AssistantTrouble::SignedOut));
        // Una riconnessione qualunque non dice nulla.
        assert!(answering().read(&error.replace("401", "503")).is_empty());
    }

    #[test]
    fn versions_without_isolated_conversations_are_not_enough() {
        for (version, enough) in [("0.179.0", true), ("0.200.0", true), ("0.178.0", false), ("1.0.0", false)] {
            assert_eq!(Codex.supports(Some(version)), enough, "{version}");
        }
        assert!(!Codex.supports(None));
    }
}
