//! Contratto `AssistantRuntime` di OpenCode: `opencode acp` (Agent Client Protocol, JSON-RPC a
//! righe), provato con la versione 2.6.6. Il modello e' quello che l'utente ha scelto in
//! OpenCode, di qualunque provider.
//!
//! La sessione non ha nulla oltre agli strumenti MCP dell'app:
//! - `OPENCODE_CONFIG_DIR` sostituisce la cartella di configurazione dell'utente con una nostra:
//!   niente suoi plugin, server MCP, agenti e istruzioni. Dalla sua si riprendono solo modello e
//!   provider (`user_models`);
//! - `OPENCODE_DISABLE_PROJECT_CONFIG` e `OPENCODE_DISABLE_CLAUDE_CODE` ignorano le altre fonti;
//! - l'agente `companion` nega ogni azione che non sia uno dei nostri strumenti.
//!
//! Non ci si fida: il nostro plugin (`assistant.ts`) dice, prima di ogni richiesta al modello,
//! quali strumenti riceve davvero.
//!
//! OpenCode salva ogni sessione nel suo archivio, lo stesso in cui tiene gli accessi: non se ne
//! puo' usare uno temporaneo. Percio' la sessione si cancella quando si chiude, e all'apertura si
//! cancellano quelle rimaste da una chiusura brusca.

use super::config_dir::config_dir;
use super::{jsonc, version, OpenCode, PROGRAM};
use crate::agents::{fnv32, AssistantDialogue, AssistantRuntime, AssistantSetup, AssistantSignal, AssistantTrouble};
use crate::platform::Target;
use crate::store::write_atomic;
use serde_json::{json, Map, Value};
use std::path::Path;
use std::process::Command;

/// Il server MCP dell'app in questa sessione: gli strumenti si chiamano `<server>_<nome>`.
const SERVER: &str = "companion";
const AGENT: &str = "companion";
/// Precede l'elenco degli strumenti nel titolo che scrive il plugin.
const REPORT: &str = "cli-companion-tools ";
/// La nostra cartella di configurazione, in quella dell'assistente.
const CONFIG_DIR: &str = "opencode";
const CONFIG_FILE: &str = "opencode.json";
const PLUGIN_FILE: &str = "plugins/cli-companion-assistant/index.ts";
const PLUGIN_TEMPLATE: &str = include_str!("assistant.ts");
/// Dove l'utente scrive la configurazione, nell'ordine in cui OpenCode le somma.
const USER_CONFIG_FILES: [&str; 3] = ["config.json", "opencode.json", "opencode.jsonc"];
/// Cio' che della configurazione dell'utente dice con quale modello parlare.
const MODEL_KEYS: [&str; 5] = ["model", "provider", "providers", "enabled_providers", "disabled_providers"];
/// Un riferimento a un file nella configurazione: relativo alla cartella in cui sta.
const FILE_REFERENCE: &str = "{file:";

const INITIALIZE: i64 = 1;
const LIST: i64 = 2;
const NEW: i64 = 3;
const DELETE: i64 = 4;
/// Le domande sono numerate da qui.
const FIRST_QUESTION: i64 = 10;
/// ACP: serve un accesso.
const AUTH_REQUIRED: i64 = -32000;
/// JSON-RPC: metodo sconosciuto.
const UNSUPPORTED: i64 = -32601;

fn tool_name(name: &str) -> String {
    format!("{SERVER}_{name}")
}

impl AssistantRuntime for OpenCode {
    fn prepare(&self, setup: &AssistantSetup) -> Result<Command, String> {
        let dir = setup.files_dir.join(CONFIG_DIR);
        for (name, content) in [(CONFIG_FILE, config(setup).to_string()), (PLUGIN_FILE, plugin())] {
            let path = dir.join(name);
            path.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| format!("{name} non scritto: {e}"))?;
            write_atomic(&path, &content).map_err(|e| format!("{name} non scritto: {e}"))?;
        }
        let models = user_models(&config_dir(&Target::Windows, PROGRAM)?);

        let mut command = Target::Windows.command(PROGRAM);
        command
            .arg("acp")
            .env("OPENCODE_CONFIG_DIR", &dir)
            // Nell'ambiente e non nel nostro file: un provider puo' avere la chiave scritta li'.
            .env("OPENCODE_CONFIG_CONTENT", models.to_string())
            .env("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
            .env("OPENCODE_DISABLE_CLAUDE_CODE", "1")
            .env_remove("OPENCODE_CONFIG")
            .env_remove("OPENCODE_PERMISSION");
        Ok(command)
    }

    fn dialogue(&self, setup: &AssistantSetup) -> Box<dyn AssistantDialogue> {
        Box::new(OpenCodeDialogue {
            tools: setup.tools.iter().map(|tool| tool_name(&tool.name)).collect(),
            work_dir: setup.work_dir.to_string_lossy().into_owned(),
            session: None,
            question: FIRST_QUESTION,
            message: None,
        })
    }

    fn supports(&self, found: Option<&str>) -> bool {
        version::is_supported(found)
    }
}

fn plugin() -> String {
    PLUGIN_TEMPLATE
        .replace("\r\n", "\n")
        .replace("__SERVER__", &json!(SERVER).to_string())
        .replace("__REPORT__", &json!(REPORT).to_string())
}

fn config(setup: &AssistantSetup) -> Value {
    // OpenCode ricorda gli strumenti di un server finche' la sua configurazione non cambia: senza
    // questa variabile, dopo un aggiornamento dell'app offrirebbe ancora quelli di prima.
    let tools = setup.tools.iter().map(|tool| format!("{}{}{}", tool.name, tool.description, tool.input_schema));
    let tools_id = format!("{:08x}", fnv32(&tools.collect::<String>()));
    let rule = |action: &str, effect: &str| json!({ "action": action, "resource": "*", "effect": effect });
    json!({
        "default_agent": AGENT,
        "agents": { AGENT: {
            "mode": "primary",
            "system": setup.instructions,
            "permissions": [rule("*", "deny"), rule(&tool_name("*"), "allow")],
        } },
        "mcp": { "servers": { SERVER: {
            "type": "local",
            "command": [setup.exe, "--mcp"],
            "environment": { "CLI_COMPANION_TOOLS_ID": tools_id },
            // Gli strumenti uno per uno, non dentro un interprete di codice.
            "codemode": false,
        } } },
    })
}

/// Modello e provider dalla configurazione dell'utente in `dir`. Cio' che manca o non si legge si
/// salta: OpenCode userebbe il suo modello predefinito, o direbbe che serve un accesso.
fn user_models(dir: &Path) -> Value {
    let mut models = json!({});
    for name in USER_CONFIG_FILES {
        let Ok(text) = std::fs::read_to_string(dir.join(name)) else { continue };
        match serde_json::from_str::<Map<String, Value>>(&absolute_references(&jsonc::to_json(&text), dir)) {
            Ok(mut config) => {
                config.retain(|key, _| MODEL_KEYS.contains(&key.as_str()));
                merge(&mut models, Value::Object(config));
            }
            // Senza il motivo: potrebbe citare una chiave.
            Err(_) => log::warn!("assistente: {name} di OpenCode non leggibile, saltato"),
        }
    }
    models
}

/// `{file:chiave.txt}` nella nostra configurazione cercherebbe altrove: diventa assoluto.
fn absolute_references(text: &str, dir: &Path) -> String {
    let dir = dir.to_string_lossy().replace('\\', "/");
    let mut parts = text.split(FILE_REFERENCE);
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        out.push_str(FILE_REFERENCE);
        let absolute = part.starts_with(['/', '~', '\\']) || part.chars().nth(1) == Some(':');
        if !absolute {
            out.push_str(&dir);
            out.push('/');
        }
        out.push_str(part);
    }
    out
}

/// Somma `new` a `base`: gli oggetti si uniscono, il resto si sostituisce.
fn merge(base: &mut Value, new: Value) {
    match (base, new) {
        (Value::Object(base), Value::Object(new)) => {
            for (key, value) in new {
                merge(base.entry(key).or_insert(Value::Null), value);
            }
        }
        (base, new) => *base = new,
    }
}

struct OpenCodeDialogue {
    tools: Vec<String>,
    work_dir: String,
    session: Option<String>,
    /// L'id dell'ultima domanda.
    question: i64,
    /// Il messaggio che sta crescendo.
    message: Option<String>,
}

fn request(id: i64, method: &str, params: &Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

fn cancel(session: &str) -> String {
    json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } }).to_string()
}

fn delete(session: &str) -> String {
    request(DELETE, "session/delete", &json!({ "sessionId": session }))
}

impl AssistantDialogue for OpenCodeDialogue {
    fn opening(&mut self) -> Vec<String> {
        vec![request(INITIALIZE, "initialize", &json!({ "protocolVersion": 1, "clientCapabilities": {} }))]
    }

    fn question(&mut self, text: &str) -> String {
        self.question += 1;
        self.message = None;
        let prompt = json!([{ "type": "text", "text": text }]);
        request(self.question, "session/prompt", &json!({ "sessionId": self.session, "prompt": prompt }))
    }

    fn interrupt(&mut self) -> Option<String> {
        self.session.as_deref().map(cancel)
    }

    fn farewell(&mut self) -> Vec<String> {
        // Prima si ferma: una risposta in corso scriverebbe ancora.
        self.session.take().map(|session| vec![cancel(&session), delete(&session)]).unwrap_or_default()
    }

    fn read(&mut self, line: &str) -> Vec<AssistantSignal> {
        let Ok(message) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        match message["method"].as_str() {
            Some("session/update") => self.update(&message["params"]["update"]),
            // Un permesso, o un file da leggere: qui non esistono, e senza risposta resterebbe in attesa.
            Some(_) if !message["id"].is_null() => {
                let error = json!({ "code": UNSUPPORTED, "message": "not supported" });
                let answer = json!({ "jsonrpc": "2.0", "id": message["id"], "error": error });
                vec![AssistantSignal::Send(answer.to_string())]
            }
            Some(_) => Vec::new(),
            None => message["id"].as_i64().map(|id| self.response(id, &message)).unwrap_or_default(),
        }
    }
}

impl OpenCodeDialogue {
    fn response(&mut self, id: i64, message: &Value) -> Vec<AssistantSignal> {
        let (result, error) = (&message["result"], &message["error"]);
        match id {
            INITIALIZE | NEW if !error.is_null() => {
                let trouble = trouble_of(error).unwrap_or(AssistantTrouble::ServiceUnavailable);
                vec![AssistantSignal::Trouble(trouble)]
            }
            INITIALIZE if !version::is_supported(result["agentInfo"]["version"].as_str()) => {
                vec![AssistantSignal::Trouble(AssistantTrouble::Outdated)]
            }
            INITIALIZE => vec![AssistantSignal::Send(request(LIST, "session/list", &json!({ "cwd": self.work_dir })))],
            LIST => self.clean_and_open(&result["sessions"]),
            NEW => {
                self.session = result["sessionId"].as_str().map(str::to_string);
                self.session.as_ref().map(|_| AssistantSignal::Ready).into_iter().collect()
            }
            // L'esito di una domanda interrotta puo' arrivare dopo la successiva.
            _ if id != self.question => Vec::new(),
            _ if !error.is_null() => {
                let ended = AssistantSignal::TurnEnded { failed: true };
                vec![trouble_of(error).map_or(ended, AssistantSignal::Trouble)]
            }
            _ => vec![AssistantSignal::TurnEnded { failed: result["stopReason"] != "end_turn" }],
        }
    }

    /// Cancella le sessioni rimaste nella cartella dell'assistente, dove non ne nascono altre.
    fn clean_and_open(&self, sessions: &Value) -> Vec<AssistantSignal> {
        let here = |session: &&Value| session["cwd"].as_str().is_some_and(|cwd| same_dir(cwd, &self.work_dir));
        let leftovers = sessions.as_array().into_iter().flatten().filter(here);
        let mut lines: Vec<String> =
            leftovers.filter_map(|session| session["sessionId"].as_str()).map(delete).collect();
        lines.push(request(NEW, "session/new", &json!({ "cwd": self.work_dir, "mcpServers": [] })));
        lines.into_iter().map(AssistantSignal::Send).collect()
    }

    fn update(&mut self, update: &Value) -> Vec<AssistantSignal> {
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => {
                let Some(text) = update["content"]["text"].as_str() else { return Vec::new() };
                let message = update["messageId"].as_str().map(str::to_string);
                let started = message != self.message || self.message.is_none();
                self.message = message;
                let text = AssistantSignal::Text(text.to_string());
                if started {
                    vec![AssistantSignal::TextStarted, text]
                } else {
                    vec![text]
                }
            }
            Some("session_info_update") => {
                let Some(list) = update["title"].as_str().and_then(|title| title.strip_prefix(REPORT)) else {
                    return Vec::new();
                };
                let listed: Option<Vec<String>> = serde_json::from_str(list).ok();
                vec![AssistantSignal::of_tools(listed.as_deref(), &self.tools)]
            }
            Some("tool_call") if !self.tools.iter().any(|tool| update["name"] == tool.as_str()) => {
                vec![AssistantSignal::Trouble(AssistantTrouble::UnexpectedTools)]
            }
            _ => Vec::new(),
        }
    }
}

fn same_dir(a: &str, b: &str) -> bool {
    let plain = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_lowercase();
    plain(a) == plain(b)
}

fn trouble_of(error: &Value) -> Option<AssistantTrouble> {
    if error["code"] == AUTH_REQUIRED {
        return Some(AssistantTrouble::SignedOut);
    }
    match error["data"]["status"].as_u64()? {
        401 | 403 => Some(AssistantTrouble::SignedOut),
        402 | 429 => Some(AssistantTrouble::LimitReached { resets_at: None }),
        500.. => Some(AssistantTrouble::ServiceUnavailable),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::testing::assistant_setup;
    use std::path::PathBuf;

    const INITIALIZED: &str =
        r#"{"jsonrpc":"2.0","id":1,"result":{"agentInfo":{"name":"OpenCode","version":"2.6.6"}}}"#;

    fn new() -> Box<dyn AssistantDialogue> {
        OpenCode.dialogue(&assistant_setup(Path::new("C:/app/assistant")))
    }

    /// Una sessione aperta, con una domanda in corso (id 11).
    fn answering() -> Box<dyn AssistantDialogue> {
        let mut dialogue = new();
        let ready = dialogue.read(r#"{"jsonrpc":"2.0","id":3,"result":{"sessionId":"ses_1"}}"#);
        assert_eq!(ready, [AssistantSignal::Ready]);
        dialogue.question("Ciao");
        dialogue
    }

    fn update(update: Value) -> String {
        json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "ses_1", "update": update } })
            .to_string()
    }

    fn sent(signals: &[AssistantSignal]) -> Vec<Value> {
        let line = |signal: &AssistantSignal| match signal {
            AssistantSignal::Send(line) => serde_json::from_str(line).unwrap(),
            other => panic!("{other:?}"),
        };
        signals.iter().map(line).collect()
    }

    fn trouble(trouble: AssistantTrouble) -> Vec<AssistantSignal> {
        vec![AssistantSignal::Trouble(trouble)]
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cc-opencode-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_agent_may_use_only_the_tools_of_the_app() {
        let mut setup = assistant_setup(Path::new("C:/app/assistant"));
        let first = config(&setup);
        let agent = &first["agents"][first["default_agent"].as_str().unwrap()];
        assert_eq!(agent["system"], "Line one\nLine two");
        let rules: Vec<_> =
            agent["permissions"].as_array().unwrap().iter().map(|r| (&r["action"], &r["effect"])).collect();
        assert_eq!(rules, [(&json!("*"), &json!("deny")), (&json!("companion_*"), &json!("allow"))]);
        let server = |config: &Value| config["mcp"]["servers"][SERVER].clone();
        assert_eq!(server(&first)["command"], json!([setup.exe, "--mcp"]));
        // Strumenti cambiati: OpenCode deve rileggerli.
        setup.tools[0].description.push('!');
        assert_ne!(server(&config(&setup)), server(&first));
    }

    #[test]
    fn the_plugin_is_filled_in() {
        let plugin = plugin();
        assert!(!plugin.contains("__SERVER__") && !plugin.contains("__REPORT__"));
        assert!(plugin.contains(r#"const SERVER: string = "companion""#), "{plugin}");
    }

    #[test]
    fn from_the_user_come_only_model_and_providers() {
        let dir = temp_dir("user-config");
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write(
            "opencode.json",
            r#"{"model":"a/old","provider":{"a":{"options":{"apiKey":"{file:key.txt}"}}},"mcp":{"x":{}}}"#,
        );
        write(
            "opencode.jsonc",
            "{ // il mio\n \"model\": \"a/new\", \"plugin\": [\"p\"], \"instructions\": [\"i\"],\n \"provider\": {\"b\": \
             {\"options\": {\"apiKey\": \"{file:~/k}{env:K}\"}}}, }",
        );
        let slashes = dir.to_string_lossy().replace('\\', "/");
        let expected = json!({
            "model": "a/new",
            "provider": {
                "a": { "options": { "apiKey": format!("{{file:{slashes}/key.txt}}") } },
                "b": { "options": { "apiKey": "{file:~/k}{env:K}" } },
            },
        });
        assert_eq!(user_models(&dir), expected);
        // Un file rotto non ferma l'assistente e non toglie gli altri.
        write("opencode.json", "{ rotto");
        assert_eq!(user_models(&dir)["model"], "a/new");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(user_models(&dir), json!({}));
    }

    #[test]
    fn the_opening_removes_leftover_sessions_of_the_assistant_only() {
        let mut dialogue = new();
        assert_eq!(dialogue.opening().len(), 1);
        let list = sent(&dialogue.read(INITIALIZED)).remove(0);
        assert_eq!((&list["method"], &list["params"]["cwd"]), (&json!("session/list"), &json!(dir_of_work())));
        let sessions = json!([
            { "sessionId": "ses_old", "cwd": "c:\\app\\assistant\\empty" },
            { "sessionId": "ses_user", "cwd": "C:\\Projects\\x" },
        ]);
        let listed = json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessions": sessions } }).to_string();
        let lines = sent(&dialogue.read(&listed));
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(
            (&lines[0]["method"], &lines[0]["params"]["sessionId"]),
            (&json!("session/delete"), &json!("ses_old"))
        );
        assert_eq!(lines[1]["method"], "session/new");
        // Senza elenco si apre lo stesso.
        let failed = r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32603,"message":"no"}}"#;
        assert_eq!(sent(&new().read(failed)).len(), 1);
    }

    fn dir_of_work() -> String {
        assistant_setup(Path::new("C:/app/assistant")).work_dir.to_string_lossy().into_owned()
    }

    #[test]
    fn an_older_version_is_told() {
        assert_eq!(new().read(&INITIALIZED.replace("2.6.6", "1.14.3")), trouble(AssistantTrouble::Outdated));
        assert!(OpenCode.supports(Some("2.6.6")) && !OpenCode.supports(Some("1.14.3")));
    }

    #[test]
    fn the_tools_are_those_the_model_really_gets() {
        let report = |list: &str| {
            answering().read(&update(json!({
                "sessionUpdate": "session_info_update",
                "title": format!("{REPORT}{list}"),
            })))
        };
        assert_eq!(report(r#"["companion_go_to","companion_overview"]"#), [AssistantSignal::ToolsVerified]);
        assert_eq!(report(r#"["companion_overview"]"#), trouble(AssistantTrouble::MissingTools));
        for wrong in [r#"["companion_go_to","companion_overview","bash"]"#, r#"["overview","go_to"]"#, "", "{}"] {
            assert_eq!(report(wrong), trouble(AssistantTrouble::UnexpectedTools), "{wrong}");
        }
        // Un titolo qualunque non dice nulla.
        assert!(answering().read(&update(json!({ "sessionUpdate": "session_info_update", "title": "x" }))).is_empty());
        let call = |name: &str| answering().read(&update(json!({ "sessionUpdate": "tool_call", "name": name })));
        assert!(call("companion_overview").is_empty());
        assert_eq!(call("bash"), trouble(AssistantTrouble::UnexpectedTools));
    }

    #[test]
    fn every_message_is_a_block_of_text() {
        let mut dialogue = answering();
        let mut chunk = |id: &str, text: &str| {
            let content = json!({ "type": "text", "text": text });
            dialogue
                .read(&update(json!({ "sessionUpdate": "agent_message_chunk", "messageId": id, "content": content })))
        };
        assert_eq!(chunk("m1", "Un"), [AssistantSignal::TextStarted, AssistantSignal::Text("Un".into())]);
        assert_eq!(chunk("m1", "o"), [AssistantSignal::Text("o".into())]);
        assert_eq!(chunk("m2", "Due"), [AssistantSignal::TextStarted, AssistantSignal::Text("Due".into())]);
    }

    #[test]
    fn a_turn_ends_with_its_outcome() {
        let ended = |body: &str| answering().read(&format!(r#"{{"jsonrpc":"2.0","id":11,{body}}}"#));
        assert_eq!(ended(r#""result":{"stopReason":"end_turn"}"#), [AssistantSignal::TurnEnded { failed: false }]);
        assert_eq!(ended(r#""result":{"stopReason":"cancelled"}"#), [AssistantSignal::TurnEnded { failed: true }]);
        let denied = r#""error":{"code":-32000,"message":"Authentication required: provider authentication required","data":{}}"#;
        assert_eq!(ended(denied), trouble(AssistantTrouble::SignedOut));
        let failed =
            |status: u32| ended(&format!(r#""error":{{"code":-32603,"message":"x","data":{{"status":{status}}}}}"#));
        assert_eq!(failed(429), trouble(AssistantTrouble::LimitReached { resets_at: None }));
        assert_eq!(failed(503), trouble(AssistantTrouble::ServiceUnavailable));
        assert_eq!(failed(400), [AssistantSignal::TurnEnded { failed: true }]);
        // L'esito di un'altra domanda.
        assert!(answering().read(r#"{"jsonrpc":"2.0","id":10,"result":{"stopReason":"end_turn"}}"#).is_empty());
    }

    #[test]
    fn requests_of_the_agent_are_refused() {
        let ask = r#"{"jsonrpc":"2.0","id":0,"method":"session/request_permission","params":{}}"#;
        assert_eq!(sent(&answering().read(ask))[0]["error"]["code"], UNSUPPORTED);
    }

    #[test]
    fn a_closed_session_is_removed_from_the_archive() {
        assert!(new().farewell().is_empty());
        let mut dialogue = answering();
        let lines: Vec<Value> = dialogue.farewell().iter().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!((&lines[0]["method"], &lines[1]["method"]), (&json!("session/cancel"), &json!("session/delete")));
        assert_eq!(lines[1]["params"]["sessionId"], "ses_1");
    }
}
