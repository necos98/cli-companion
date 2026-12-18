//! Le chiamate alla Bot API che servono all'app e la classificazione dei loro
//! errori. La `description` di Telegram si confronta ma non si riporta: gli errori
//! sono classi fisse, senza testo dalla rete e senza token.

use super::keyboard::Keyboard;
use super::token::BotToken;
use super::transport::{NoReply, Reply, Transport};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// Attesa del long polling lato Telegram.
const POLL_WAIT: Duration = Duration::from_secs(50);
/// Quanto curl aspetta oltre l'attesa di Telegram.
const POLL_MARGIN: Duration = Duration::from_secs(15);
const CALL_TIMEOUT: Duration = Duration::from_secs(20);
const UPDATES_MAX: u32 = 100;
/// Una conferma di tocco serve solo finche' l'utente guarda il pulsante.
const ACK_TIMEOUT: Duration = Duration::from_secs(5);
/// I soli tipi di aggiornamento che interessano: messaggi e pulsanti.
const ALLOWED_UPDATES: [&str; 2] = ["message", "callback_query"];

const CODE_BAD_REQUEST: u64 = 400;
const CODE_UNAUTHORIZED: u64 = 401;
const CODE_FORBIDDEN: u64 = 403;
/// Cosi' risponde la Bot API a un token inesistente.
const CODE_NOT_FOUND: u64 = 404;
const CODE_CONFLICT: u64 = 409;
const CODE_TOO_MANY: u64 = 429;
/// Come Telegram descrive un HTML che non riesce a leggere (in minuscolo).
const FORMAT_REJECTED_MARKER: &str = "can't parse entities";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiError {
    /// Chiamata interrotta dall'app.
    Cancelled,
    /// Nessuna risposta: rete assente, DNS, tempo scaduto.
    Network,
    /// Token revocato o inesistente.
    Unauthorized,
    /// Un altro programma legge i messaggi del bot, o c'e' un webhook.
    Conflict,
    /// Troppe richieste: quanto aspettare, se Telegram lo dice.
    RateLimited(Option<Duration>),
    /// L'HTML del messaggio non e' stato accettato: nulla e' stato consegnato.
    FormatRejected,
    /// L'utente ha bloccato il bot o ha eliminato la chat.
    Forbidden,
    /// La richiesta e' stata rifiutata: ripeterla uguale non serve.
    Rejected(u64),
    /// Guasto di Telegram o risposta inattesa: si puo' riprovare.
    Unexpected(u64),
}

/// Chi e' il bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotProfile {
    pub id: i64,
    pub username: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFormat {
    Html,
    Plain,
}

/// Un messaggio da inviare, o da mettere al posto di uno gia' inviato.
#[derive(Debug, Clone, Copy)]
pub struct Post<'a> {
    pub chat_id: i64,
    pub text: &'a str,
    pub format: TextFormat,
    pub keyboard: Option<&'a Keyboard>,
    pub replaces: Option<i64>,
}

/// La Bot API per un token.
pub struct BotApi {
    token: BotToken,
    transport: Arc<dyn Transport>,
}

impl BotApi {
    pub fn new(token: BotToken, transport: Arc<dyn Transport>) -> Self {
        Self { token, transport }
    }

    fn call(&self, method: &str, params: &Value, timeout: Duration) -> Result<Value, ApiError> {
        match self.transport.post(&self.token, method, params, timeout) {
            Ok(reply) => classify(&reply),
            Err(NoReply::Cancelled) => Err(ApiError::Cancelled),
            Err(NoReply::Network) => Err(ApiError::Network),
        }
    }

    pub fn get_me(&self) -> Result<BotProfile, ApiError> {
        let me = self.call("getMe", &json!({}), CALL_TIMEOUT)?;
        let id = me.get("id").and_then(Value::as_i64);
        let username = me.get("username").and_then(Value::as_str).filter(|name| valid_username(name));
        match (id, username) {
            (Some(id), Some(username)) => Ok(BotProfile { id, username: username.to_string() }),
            _ => Err(ApiError::Unexpected(0)),
        }
    }

    /// Gli aggiornamenti da `offset`, aspettandone uno se non ce ne sono.
    pub fn poll(&self, offset: i64) -> Result<Value, ApiError> {
        let params = json!({
            "offset": offset,
            "limit": UPDATES_MAX,
            "timeout": POLL_WAIT.as_secs(),
            "allowed_updates": ALLOWED_UPDATES,
        });
        self.call("getUpdates", &params, POLL_WAIT + POLL_MARGIN)
    }

    /// Solo l'ultimo aggiornamento in attesa: Telegram dimentica tutti i precedenti.
    pub fn latest(&self) -> Result<Value, ApiError> {
        let params = json!({ "offset": -1, "limit": 1, "timeout": 0, "allowed_updates": ALLOWED_UPDATES });
        self.call("getUpdates", &params, CALL_TIMEOUT)
    }

    pub fn send(&self, chat_id: i64, text: &str, format: TextFormat) -> Result<(), ApiError> {
        self.post(&Post { chat_id, text, format, keyboard: None, replaces: None }).map(drop)
    }

    /// Invia o sostituisce un messaggio; restituisce il suo id, se Telegram lo dice.
    /// Sostituendolo senza pulsanti, quelli che aveva spariscono.
    pub fn post(&self, post: &Post) -> Result<Option<i64>, ApiError> {
        let mut params =
            json!({ "chat_id": post.chat_id, "text": post.text, "link_preview_options": { "is_disabled": true } });
        if post.format == TextFormat::Html {
            params["parse_mode"] = json!("HTML");
        }
        if let Some(keyboard) = post.keyboard {
            params["reply_markup"] = keyboard.markup();
        }
        let method = match post.replaces {
            Some(message_id) => {
                params["message_id"] = json!(message_id);
                "editMessageText"
            }
            None => "sendMessage",
        };
        self.call(method, &params, CALL_TIMEOUT).map(|sent| sent["message_id"].as_i64())
    }

    /// Dice a Telegram che il tocco `tap_id` e' arrivato; `notice` si apre sul telefono.
    pub fn acknowledge(&self, tap_id: &str, notice: Option<&str>) -> Result<(), ApiError> {
        let mut params = json!({ "callback_query_id": tap_id });
        if let Some(notice) = notice {
            params["text"] = json!(notice);
            params["show_alert"] = json!(true);
        }
        self.call("answerCallbackQuery", &params, ACK_TIMEOUT).map(drop)
    }
}

/// Un nome utente di Telegram: finisce in un link `t.me`.
pub fn valid_username(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Il `result` di una risposta riuscita, altrimenti la classe dell'errore.
fn classify(reply: &Reply) -> Result<Value, ApiError> {
    let mut body: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
    if body["ok"] == json!(true) && (200..300).contains(&reply.status) {
        return Ok(body["result"].take());
    }
    let code = body["error_code"].as_u64().unwrap_or_else(|| u64::from(reply.status));
    Err(match code {
        CODE_UNAUTHORIZED | CODE_NOT_FOUND => ApiError::Unauthorized,
        CODE_CONFLICT => ApiError::Conflict,
        CODE_TOO_MANY => ApiError::RateLimited(body["parameters"]["retry_after"].as_u64().map(Duration::from_secs)),
        CODE_FORBIDDEN => ApiError::Forbidden,
        CODE_BAD_REQUEST if format_rejected(&body) => ApiError::FormatRejected,
        400..=499 => ApiError::Rejected(code),
        _ => ApiError::Unexpected(code),
    })
}

fn format_rejected(body: &Value) -> bool {
    body["description"].as_str().is_some_and(|d| d.to_ascii_lowercase().contains(FORMAT_REJECTED_MARKER))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::testing::{fake_token, FakeTransport};

    fn error(status: u16, body: Value) -> ApiError {
        classify(&Reply { status, body: body.to_string().into_bytes() }).unwrap_err()
    }

    fn refused(code: u16, description: &str) -> ApiError {
        error(code, json!({ "ok": false, "error_code": code, "description": description }))
    }

    #[test]
    fn telegram_errors_become_classes() {
        assert_eq!(refused(401, "Unauthorized"), ApiError::Unauthorized);
        assert_eq!(refused(404, "Not Found"), ApiError::Unauthorized);
        assert_eq!(refused(409, "Conflict: terminated by other getUpdates request"), ApiError::Conflict);
        assert_eq!(refused(403, "Forbidden: bot was blocked by the user"), ApiError::Forbidden);
        assert_eq!(refused(400, "Bad Request: can't parse entities: x"), ApiError::FormatRejected);
        assert_eq!(refused(400, "Bad Request: chat not found"), ApiError::Rejected(400));
        assert_eq!(refused(500, "Internal Server Error"), ApiError::Unexpected(500));
    }

    #[test]
    fn a_429_keeps_the_wait_telegram_asks_for() {
        let with_wait = json!({ "ok": false, "error_code": 429, "parameters": { "retry_after": 17 } });
        assert_eq!(error(429, with_wait), ApiError::RateLimited(Some(Duration::from_secs(17))));
        assert_eq!(refused(429, "Too Many Requests"), ApiError::RateLimited(None));
    }

    #[test]
    fn a_reply_that_is_not_from_the_bot_api_is_never_a_success() {
        let page = Reply { status: 200, body: b"<html>portale wifi</html>".to_vec() };
        assert_eq!(classify(&page), Err(ApiError::Unexpected(200)));
        assert_eq!(error(502, Value::Null), ApiError::Unexpected(502));
        assert_eq!(error(500, json!({ "ok": true, "result": {} })), ApiError::Unexpected(500));
    }

    #[test]
    fn the_bot_profile_needs_an_id_and_a_safe_username() {
        let ask = |result: Value| {
            let transport = FakeTransport::new();
            transport.reply_ok("getMe", result);
            BotApi::new(fake_token(), transport).get_me()
        };
        let profile = BotProfile { id: 42, username: "esempio_bot".to_string() };
        assert_eq!(ask(json!({ "id": 42, "is_bot": true, "username": "esempio_bot" })), Ok(profile));
        assert_eq!(ask(json!({ "id": 42, "username": "x/../y" })), Err(ApiError::Unexpected(0)));
        assert_eq!(ask(json!({ "id": 42 })), Err(ApiError::Unexpected(0)));
    }

    #[test]
    fn a_message_can_carry_buttons_and_take_the_place_of_another() {
        use crate::telegram::keyboard::Button;
        let transport = FakeTransport::new();
        transport.reply_ok("sendMessage", json!({ "message_id": 31 }));
        let api = BotApi::new(fake_token(), transport.clone());
        let keyboard = Keyboard { rows: vec![vec![Button { label: "Sì".into(), data: "ref".into() }]] };
        let post = Post { chat_id: 7, text: "a", format: TextFormat::Html, keyboard: Some(&keyboard), replaces: None };
        assert_eq!(api.post(&post), Ok(Some(31)));
        let buttons = json!({ "inline_keyboard": [[{ "text": "Sì", "callback_data": "ref" }]] });
        assert_eq!(transport.calls("sendMessage")[0]["reply_markup"], buttons);
        api.post(&Post { keyboard: None, replaces: Some(31), ..post }).unwrap();
        let edited = &transport.calls("editMessageText")[0];
        assert_eq!(edited["message_id"], 31);
        assert!(edited.get("reply_markup").is_none(), "i pulsanti spariscono");
    }

    #[test]
    fn a_tap_is_acknowledged_with_or_without_a_notice() {
        let transport = FakeTransport::new();
        let api = BotApi::new(fake_token(), transport.clone());
        api.acknowledge("t-1", None).unwrap();
        api.acknowledge("t-2", Some("scaduto")).unwrap();
        let sent = transport.calls("answerCallbackQuery");
        assert_eq!(sent[0], json!({ "callback_query_id": "t-1" }));
        assert_eq!(sent[1], json!({ "callback_query_id": "t-2", "text": "scaduto", "show_alert": true }));
    }

    #[test]
    fn only_html_messages_declare_a_parse_mode() {
        let transport = FakeTransport::new();
        let api = BotApi::new(fake_token(), transport.clone());
        api.send(7, "<b>a</b>", TextFormat::Html).unwrap();
        api.send(7, "a", TextFormat::Plain).unwrap();
        let sent = transport.calls("sendMessage");
        assert_eq!(sent[0]["parse_mode"], "HTML");
        assert!(sent[1].get("parse_mode").is_none());
        assert_eq!(sent[1]["chat_id"], 7);
    }
}
