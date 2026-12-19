//! Il protocollo fra l'estensione, il processo ponte e l'app.
//!
//! ```text
//! estensione (nel TUI di Pi) --stdin/stdout JSONL--> ponte (`--chat-bridge`)
//! ponte --frame `hello` via `--notify chat` (ogni HELLO_INTERVAL, finche' nessuno e' collegato)--> app
//! app --TCP 127.0.0.1:<porta del ponte>, prima riga {"key":..}--> ponte
//! ```
//!
//! Collegata l'app, il ponte dice all'estensione `attach`: l'estensione manda
//! la storia e poi gli eventi, che il ponte gira all'app cosi' come sono; i
//! comandi dell'app (`send`, `abort`) tornano all'estensione. Alla chiusura
//! della connessione il ponte dice `detach` e riprende gli `hello`.
//!
//! Il ponte e' un exe dell'host dell'app (in WSL lo lancia l'interop), quindi
//! la porta che apre e' sul loopback dell'app: nessun socket parte da Node.
//! Le righe si separano solo su LF (U+2028/U+2029 stanno dentro le stringhe).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

/// Byte della chiave casuale del ponte (in esadecimale il doppio).
const KEY_BYTES: usize = 32;
/// Byte di una riga di evento dall'estensione: oltre, la riga si scarta.
pub(super) const EVENT_LINE_MAX: usize = 1024 * 1024;
/// Byte di una riga di comando dall'app: contiene il testo di un messaggio
/// (`SEND_TEXT_MAX`) in JSON, dove un carattere di controllo diventa `\u00XX`
/// (6 byte). Deve reggere il caso peggiore; lo stesso valore e' `CHAT_COMMAND_MAX` in `extension.ts`.
pub(super) const COMMAND_LINE_MAX: usize = 256 * 1024;
/// Byte della riga con la chiave.
pub(super) const AUTH_LINE_MAX: usize = 1024;
/// Byte del testo di un messaggio inviato dalla chat.
pub(super) const SEND_TEXT_MAX: usize = 32 * 1024;
/// Ogni quanto il ponte non collegato si annuncia all'app.
pub(super) const HELLO_INTERVAL: Duration = Duration::from_secs(1);
/// Attesa massima della riga con la chiave e della connessione al ponte.
pub(super) const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(2);
/// Attesa massima di una scrittura su un socket (l'altro capo e' bloccato).
pub(super) const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// Righe dal ponte all'estensione.
pub(super) const ATTACH: &str = r#"{"t":"attach"}"#;
pub(super) const DETACH: &str = r#"{"t":"detach"}"#;

/// Frame del ponte all'app, attraverso `--notify chat` (`ChatBridge::hook_frame`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub(super) enum LinkFrame {
    /// Il ponte e' in ascolto su `127.0.0.1:port` e accetta chi conosce `key`.
    Hello { port: u16, key: String },
}

impl LinkFrame {
    /// Il frame e' ben formato: porta non nulla, chiave della lunghezza giusta in esadecimale.
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Hello { port, key } => *port != 0 && is_key(key),
        }
    }

    /// Il frame da un JSON arbitrario, se e' valido.
    pub fn parse(value: &Value) -> Option<Self> {
        Self::deserialize(value).ok().filter(Self::is_valid)
    }
}

fn is_key(key: &str) -> bool {
    key.len() == KEY_BYTES * 2 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Una chiave nuova, casuale, in esadecimale.
pub(super) fn new_key() -> Result<String, String> {
    let mut bytes = [0u8; KEY_BYTES];
    getrandom::fill(&mut bytes).map_err(|e| format!("sorgente casuale non disponibile: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Confronto in tempo costante (rispetto al contenuto).
pub(super) fn same_key(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// La prima riga dell'app al ponte.
pub(super) fn auth_line(key: &str) -> String {
    json!({ "key": key }).to_string()
}

/// La chiave della prima riga, se c'e'.
pub(super) fn key_of(line: &str) -> Option<String> {
    let value: Value = serde_json::from_str(line).ok()?;
    Some(value.get("key")?.as_str()?.to_string())
}

/// Comandi dall'app all'estensione.
pub(super) fn send_line(text: &str) -> String {
    json!({ "t": "send", "text": text }).to_string()
}

pub(super) fn abort_line() -> String {
    json!({ "t": "abort" }).to_string()
}

/// Un comando dell'app ricostruito da capo, se e' uno di quelli ammessi: cosi'
/// all'estensione arriva solo una riga che il ponte ha scritto.
pub(super) fn checked_command(line: &str) -> Option<String> {
    let value: Value = serde_json::from_str(line).ok()?;
    match value.get("t")?.as_str()? {
        "abort" => Some(abort_line()),
        "send" => {
            let text = value.get("text")?.as_str()?;
            (!text.trim().is_empty() && text.len() <= SEND_TEXT_MAX).then(|| send_line(text))
        }
        _ => None,
    }
}
