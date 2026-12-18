//! Il viaggio di una chiamata alla Bot API. Tutto cio' che sta sopra usa il trait
//! `Transport`: i test lo sostituiscono con un finto, l'app usa `CurlTransport`.

use super::token::BotToken;
use crate::net::{CallError, PrivateCall};
use serde_json::Value;
use std::time::Duration;

const API_BASE: &str = "https://api.telegram.org/bot";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Tetto di una risposta: 100 aggiornamenti di testo stanno ben sotto.
const RESPONSE_MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Una risposta HTTP, qualunque sia il suo stato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Nessuna risposta. Senza dettagli: la richiesta contiene il token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoReply {
    Cancelled,
    Network,
}

pub trait Transport: Send + Sync {
    /// Manda `params` al metodo della Bot API. Bloccante, al piu' per `timeout`.
    fn post(&self, token: &BotToken, method: &str, params: &Value, timeout: Duration) -> Result<Reply, NoReply>;
    /// Interrompe la chiamata in corso e rifiuta le successive.
    fn cancel(&self);
}

/// La Bot API attraverso `curl`, con URL e corpo passati da stdin.
#[derive(Default)]
pub struct CurlTransport(PrivateCall);

impl Transport for CurlTransport {
    fn post(&self, token: &BotToken, method: &str, params: &Value, timeout: Duration) -> Result<Reply, NoReply> {
        let config = curl_config(token, method, params, timeout);
        match self.0.run(config.as_bytes(), RESPONSE_MAX_BYTES) {
            Ok(output) => split_status(output).ok_or(NoReply::Network),
            Err(CallError::Cancelled) => Err(NoReply::Cancelled),
            Err(error) => {
                log::debug!("telegram: nessuna risposta ({error:?})");
                Err(NoReply::Network)
            }
        }
    }

    fn cancel(&self) {
        self.0.cancel();
    }
}

/// La configurazione di curl per una chiamata. Dopo il corpo della risposta curl
/// scrive lo stato HTTP su una riga sua (vedi `split_status`).
fn curl_config(token: &BotToken, method: &str, params: &Value, timeout: Duration) -> String {
    let url = format!("{API_BASE}{}/{method}", token.expose());
    let (connect, total) = (CONNECT_TIMEOUT.as_secs(), timeout.as_secs());
    [
        "silent".to_string(),
        format!("url = {}", quoted(&url)),
        "proto = \"=https\"".to_string(),
        "header = \"Content-Type: application/json\"".to_string(),
        format!("data-binary = {}", quoted(&ascii_json(params))),
        format!("connect-timeout = {connect}"),
        format!("max-time = {total}"),
        "write-out = \"\\n%{http_code}\"".to_string(),
    ]
    .join("\n")
}

/// Un valore fra virgolette per la configurazione di curl.
fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Il JSON con i soli caratteri ASCII: la configurazione non dipende dalla codifica
/// con cui curl legge stdin.
fn ascii_json(value: &Value) -> String {
    let mut units = [0u16; 2];
    value.to_string().chars().fold(String::new(), |mut out, c| {
        if c.is_ascii() {
            out.push(c);
        } else {
            out.extend(c.encode_utf16(&mut units).iter().map(|unit| format!("\\u{unit:04x}")));
        }
        out
    })
}

/// Separa il corpo dallo stato scritto in coda. Stato 0: curl non ha avuto una risposta HTTP.
fn split_status(mut output: Vec<u8>) -> Option<Reply> {
    let newline = output.iter().rposition(|b| *b == b'\n')?;
    let status = std::str::from_utf8(&output[newline + 1..]).ok()?.trim().parse().ok().filter(|s| *s != 0)?;
    output.truncate(newline);
    Some(Reply { status, body: output })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::testing::fake_token;
    use serde_json::json;

    /// Come curl legge un valore fra virgolette della sua configurazione.
    fn unquoted(line: &str) -> String {
        let inner = line.split_once(" = \"").unwrap().1.strip_suffix('"').unwrap();
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            out.push(if c == '\\' { chars.next().unwrap() } else { c });
        }
        out
    }

    #[test]
    fn the_config_carries_the_whole_request_and_only_https() {
        let params = json!({ "text": "a \"b\" \\ c\nurl = \"https://example.test\" è 🚀" });
        let config = curl_config(&fake_token(), "sendMessage", &params, Duration::from_secs(60));
        let line = |key: &str| config.lines().find(|l| l.starts_with(&format!("{key} ="))).unwrap();
        assert_eq!(unquoted(line("url")), format!("https://api.telegram.org/bot{}/sendMessage", fake_token().expose()));
        assert_eq!(line("proto"), "proto = \"=https\"");
        assert_eq!(line("max-time"), "max-time = 60");
        assert!(config.is_ascii());
        assert_eq!(config.lines().filter(|l| l.starts_with("url")).count(), 1, "il testo non aggiunge opzioni");
        assert_eq!(serde_json::from_str::<Value>(&unquoted(line("data-binary"))).unwrap(), params);
    }

    #[test]
    fn the_status_is_the_last_line_of_the_output() {
        let reply = split_status(b"{\"ok\":\ntrue}\n200".to_vec()).unwrap();
        assert_eq!(reply, Reply { status: 200, body: b"{\"ok\":\ntrue}".to_vec() });
        assert_eq!(split_status(b"\n502".to_vec()).unwrap().body, b"");
    }

    #[test]
    fn an_output_without_an_http_status_is_not_a_reply() {
        for output in [&b""[..], b"\n000", b"{}", b"{}\nabc", b"\n\xff"] {
            assert_eq!(split_status(output.to_vec()), None, "{output:?}");
        }
    }
}
