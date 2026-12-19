//! L'approvazione degli hook di cli-companion per il server del tab. Gli hook
//! dati con `-c` restano `untrusted` (non partono) finche' `hooks.state` non
//! porta la loro impronta, e l'impronta la calcola solo Codex. Una sonda
//! (`codex app-server --stdio` con gli stessi hook) la legge con `hooks/list`:
//! l'impronta dipende solo dal contenuto dell'hook, non dall'origine
//! (provato: uguale a quella di un hook identico nel `config.toml`), quindi
//! vale per tutti i tab finche' non cambiano l'app o la versione di Codex.
//!
//! La sonda e' un processo di Codex che non tocca nessun file: solo `initialize`
//! e `hooks/list`, poi si chiude. Si fa una volta e si ricorda.

use super::super::package::HOOKS;
use super::overrides::{parse_hooks_list, HookTrust};
use crate::platform::{kill_tree, own_process_group, Target};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::Stdio;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Attesa massima della sonda (avvio di Codex compreso).
const PROBE_TIMEOUT: Duration = Duration::from_secs(20);
/// Il flusso della sonda non e' piu' lungo di cosi'.
const MAX_BYTES: u64 = 1024 * 1024;

/// L'impronta degli hook dati con `overrides` (gli override `-c` senza l'approvazione).
/// La risposta si ricorda per (override, versione di Codex).
pub(super) fn trusted_hooks(dir: &str, overrides: &[String], version: Option<&str>) -> Result<Vec<HookTrust>, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<HookTrust>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = format!("{}\u{1}{}", overrides.join("\u{1}"), version.unwrap_or_default());
    if let Some(found) = cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&key) {
        return Ok(found.clone());
    }
    let found = probe(dir, overrides)?;
    cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key, found.clone());
    Ok(found)
}

/// Avvia la sonda e legge l'impronta di ogni hook.
fn probe(dir: &str, overrides: &[String]) -> Result<Vec<HookTrust>, String> {
    let mut command = Target::Windows.command(super::super::ID);
    command.args(["app-server", "--stdio"]);
    for value in overrides {
        command.arg("-c").arg(value);
    }
    command.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    own_process_group(&mut command);
    let mut child = command.spawn().map_err(|e| format!("avvio della sonda degli hook non riuscito: {e}"))?;
    let (Some(reader), Some(writer)) = (child.stdout.take(), child.stdin.take()) else {
        kill_tree(child);
        return Err("la sonda degli hook non ha i canali".to_string());
    };
    let (done, result) = mpsc::channel();
    let dir = dir.to_string();
    std::thread::spawn(move || {
        let _ = done.send(exchange(reader, writer, &dir));
    });
    let outcome =
        result.recv_timeout(PROBE_TIMEOUT).unwrap_or_else(|_| Err("la sonda degli hook non risponde".to_string()));
    // Ha finito (o non risponde): si ferma con il suo albero di processi.
    kill_tree(child);
    outcome
}

/// Il dialogo con la sonda: `initialize`, `hooks/list`. Ritorna l'impronta di
/// tutti i nostri hook, o un errore se non risultano registrati tutti.
fn exchange(input: impl Read, mut output: impl Write, dir: &str) -> Result<Vec<HookTrust>, String> {
    let write = |output: &mut dyn Write, message: Value| -> Result<(), String> {
        writeln!(output, "{message}").and_then(|()| output.flush()).map_err(|e| e.to_string())
    };
    let client = json!({ "name": "cli_companion", "title": "cli-companion", "version": env!("CARGO_PKG_VERSION") });
    write(&mut output, json!({ "id": 1, "method": "initialize", "params": { "clientInfo": client } }))?;
    let mut initialized = false;
    for line in BufReader::new(input.take(MAX_BYTES)).lines() {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        if message.get("method").is_some() {
            continue;
        }
        match message.get("id").and_then(Value::as_u64) {
            Some(1) if !initialized => {
                if let Some(error) = message.get("error") {
                    return Err(format!("la sonda degli hook ha rifiutato l'apertura: {error}"));
                }
                write(&mut output, json!({ "method": "initialized" }))?;
                write(&mut output, json!({ "id": 2, "method": "hooks/list", "params": { "cwds": [dir] } }))?;
                initialized = true;
            }
            Some(2) if initialized => {
                if let Some(error) = message.get("error") {
                    return Err(format!("la sonda degli hook non ha potuto elencarli: {error}"));
                }
                let trusted = parse_hooks_list(message.get("result").unwrap_or(&Value::Null));
                return if trusted.len() == HOOKS.len() {
                    Ok(trusted)
                } else {
                    Err(format!("il server ha registrato {} hook su {}", trusted.len(), HOOKS.len()))
                };
            }
            _ => {}
        }
    }
    Err("la sonda degli hook si e' chiusa senza rispondere".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOOKS_LIST: &str = include_str!("tests/fixtures/hooks_list.json");

    fn dialogue(reply_to_hooks: &str) -> String {
        format!("{{\"id\":1,\"result\":{{}}}}\n{{\"method\":\"remoteControl/status/changed\",\"params\":{{}}}}\n{reply_to_hooks}\n")
    }

    #[test]
    fn the_probe_asks_for_the_hooks_after_initializing() {
        let reply = format!("{{\"id\":2,\"result\":{HOOKS_LIST}}}", HOOKS_LIST = HOOKS_LIST.replace('\n', " "));
        let mut sent = Vec::new();
        let trusted = exchange(dialogue(&reply).as_bytes(), &mut sent, "C:/work").expect("quattro hook");
        assert_eq!(trusted.len(), 4);
        assert!(trusted.iter().all(|hook| hook.key.contains("<session-flags>") && hook.hash.starts_with("sha256:")));
        let messages: Vec<Value> =
            String::from_utf8(sent).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let methods: Vec<&str> = messages.iter().filter_map(|m| m["method"].as_str()).collect();
        assert_eq!(methods, ["initialize", "initialized", "hooks/list"]);
        assert_eq!(messages[2]["params"]["cwds"][0], "C:/work");
    }

    #[test]
    fn fewer_hooks_than_ours_is_an_error() {
        let reply = r#"{"id":2,"result":{"data":[{"cwd":"C:/work","hooks":[]}]}}"#;
        let error = exchange(dialogue(reply).as_bytes(), Vec::new(), "C:/work").unwrap_err();
        assert!(error.contains("0 hook su 4"), "{error}");
    }

    #[test]
    fn a_closed_probe_or_a_refusal_is_an_error() {
        assert!(exchange(&b""[..], Vec::new(), "C:/work").is_err());
        let refused = "{\"id\":1,\"error\":{\"code\":-32600,\"message\":\"no\"}}\n";
        assert!(exchange(refused.as_bytes(), Vec::new(), "C:/work").is_err());
        let no_list = dialogue(r#"{"id":2,"error":{"code":-32601,"message":"no hooks"}}"#);
        assert!(exchange(no_list.as_bytes(), Vec::new(), "C:/work").is_err());
    }
}
