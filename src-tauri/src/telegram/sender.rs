//! L'invio di una parte di messaggio (una alla volta, in ordine). Con la rete assente
//! o con Telegram che chiede di rallentare si riprova finche' serve; cio' che
//! Telegram rifiuta si scarta. Se la rete cade dopo la consegna ma prima della
//! risposta, il messaggio puo' arrivare due volte: la Bot API non permette di saperlo.

use super::api::{ApiError, BotApi, Post, TextFormat};
use super::backoff::Backoff;
use super::keyboard::Keyboard;
use super::message::Part;
use std::time::Duration;

/// Distanza fra due messaggi nella stessa chat: Telegram ne accetta circa uno al secondo.
pub const SEND_PACE: Duration = Duration::from_millis(1100);
/// Tentativi quando Telegram risponde con un guasto suo.
const UNEXPECTED_MAX: u32 = 5;

/// Esito di un tentativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Delivered,
    Retry(Duration),
    /// Rifiutato: si passa al prossimo.
    Refused,
    /// L'utente ha bloccato il bot.
    Blocked,
    TokenRejected,
    Cancelled,
}

pub struct Delivery<'a> {
    chat_id: i64,
    part: &'a Part,
    format: TextFormat,
    backoff: Backoff,
    unexpected: u32,
    keyboard: Option<&'a Keyboard>,
    replaces: Option<i64>,
    message_id: Option<i64>,
}

impl<'a> Delivery<'a> {
    pub fn new(chat_id: i64, part: &'a Part) -> Self {
        Self {
            chat_id,
            part,
            format: TextFormat::Html,
            backoff: Backoff::default(),
            unexpected: 0,
            keyboard: None,
            replaces: None,
            message_id: None,
        }
    }

    pub fn with_keyboard(self, keyboard: Option<&'a Keyboard>) -> Self {
        Self { keyboard, ..self }
    }

    /// Prende il posto di un messaggio gia' inviato.
    pub fn replacing(self, message_id: Option<i64>) -> Self {
        Self { replaces: message_id, ..self }
    }

    /// L'id del messaggio consegnato.
    pub fn message_id(&self) -> Option<i64> {
        self.message_id
    }

    pub fn attempt(&mut self, api: &BotApi) -> Step {
        let text = match self.format {
            TextFormat::Html => &self.part.html,
            TextFormat::Plain => &self.part.plain,
        };
        let post =
            Post { chat_id: self.chat_id, text, format: self.format, keyboard: self.keyboard, replaces: self.replaces };
        let error = match api.post(&post) {
            Ok(message_id) => {
                self.message_id = message_id;
                return Step::Delivered;
            }
            Err(error) => error,
        };
        match error {
            ApiError::Cancelled => Step::Cancelled,
            ApiError::Unauthorized => Step::TokenRejected,
            ApiError::Forbidden => Step::Blocked,
            ApiError::FormatRejected if self.format == TextFormat::Html => {
                self.format = TextFormat::Plain;
                Step::Retry(SEND_PACE)
            }
            // Il messaggio da sostituire non c'e' piu' (cancellato, o troppo vecchio): l'esito
            // si manda come messaggio nuovo.
            ApiError::FormatRejected | ApiError::Rejected(_) if self.replaces.take().is_some() => {
                Step::Retry(SEND_PACE)
            }
            ApiError::FormatRejected | ApiError::Rejected(_) => {
                log::warn!("telegram: messaggio rifiutato ({error:?})");
                Step::Refused
            }
            ApiError::Network => Step::Retry(self.backoff.failure(None)),
            ApiError::RateLimited(wait) => Step::Retry(self.backoff.failure(wait)),
            ApiError::Conflict | ApiError::Unexpected(_) => {
                self.unexpected += 1;
                if self.unexpected >= UNEXPECTED_MAX {
                    log::warn!("telegram: messaggio scartato dopo {UNEXPECTED_MAX} tentativi ({error:?})");
                    return Step::Refused;
                }
                Step::Retry(self.backoff.failure(None))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::testing::{fake_token, FakeTransport, USER_ID};
    use serde_json::json;
    use std::sync::Arc;

    fn setup() -> (Arc<FakeTransport>, BotApi, Part) {
        let transport = FakeTransport::new();
        let api = BotApi::new(fake_token(), transport.clone());
        (transport, api, Part { html: "<b>a</b>".into(), plain: "a".into() })
    }

    #[test]
    fn an_outcome_that_cannot_replace_its_message_is_sent_as_a_new_one() {
        let (transport, api, part) = setup();
        transport.refuse("editMessageText", 400, json!({ "description": "Bad Request: message to edit not found" }));
        let mut delivery = Delivery::new(USER_ID, &part).replacing(Some(31));
        assert_eq!(delivery.attempt(&api), Step::Retry(SEND_PACE));
        assert_eq!(delivery.attempt(&api), Step::Delivered);
        assert_eq!(transport.calls("editMessageText")[0]["message_id"], 31);
        assert_eq!(transport.sent_texts(), ["<b>a</b>"]);
    }

    #[test]
    fn a_rejected_format_is_sent_again_as_plain_text() {
        let (transport, api, part) = setup();
        transport.refuse("sendMessage", 400, json!({ "description": "Bad Request: can't parse entities" }));
        let mut delivery = Delivery::new(USER_ID, &part);
        assert_eq!(delivery.attempt(&api), Step::Retry(SEND_PACE));
        assert_eq!(delivery.attempt(&api), Step::Delivered);
        assert_eq!(transport.sent_texts(), ["<b>a</b>", "a"]);
        assert!(transport.calls("sendMessage")[1].get("parse_mode").is_none());
    }

    #[test]
    fn a_rate_limit_waits_as_long_as_telegram_asks() {
        let (transport, api, part) = setup();
        transport.refuse("sendMessage", 429, json!({ "parameters": { "retry_after": 31 } }));
        let mut delivery = Delivery::new(USER_ID, &part);
        assert_eq!(delivery.attempt(&api), Step::Retry(Duration::from_secs(31)));
        assert_eq!(delivery.attempt(&api), Step::Delivered);
    }

    #[test]
    fn without_network_it_keeps_trying_with_growing_waits() {
        let (transport, api, part) = setup();
        (0..20).for_each(|_| transport.offline("sendMessage"));
        let mut delivery = Delivery::new(USER_ID, &part);
        let waits: Vec<Step> = (0..20).map(|_| delivery.attempt(&api)).collect();
        assert_eq!(waits[0], Step::Retry(Duration::from_secs(3)));
        assert_eq!(waits[19], Step::Retry(Duration::from_secs(300)));
        assert_eq!(delivery.attempt(&api), Step::Delivered);
    }

    #[test]
    fn refusals_do_not_block_the_next_messages() {
        for (code, step) in [(400, Step::Refused), (403, Step::Blocked), (401, Step::TokenRejected)] {
            let (transport, api, part) = setup();
            transport.refuse("sendMessage", code, json!({}));
            assert_eq!(Delivery::new(USER_ID, &part).attempt(&api), step, "{code}");
        }
    }

    #[test]
    fn a_telegram_failure_is_retried_a_few_times() {
        let (transport, api, part) = setup();
        (0..UNEXPECTED_MAX).for_each(|_| transport.refuse("sendMessage", 500, json!({})));
        let mut delivery = Delivery::new(USER_ID, &part);
        for _ in 1..UNEXPECTED_MAX {
            assert!(matches!(delivery.attempt(&api), Step::Retry(_)));
        }
        assert_eq!(delivery.attempt(&api), Step::Refused);
    }
}
