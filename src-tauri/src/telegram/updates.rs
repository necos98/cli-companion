//! La lettura tollerante di `getUpdates` (pura). Il JSON arriva dalla rete: un
//! aggiornamento incompleto o che non interessa si salta, senza far fallire gli
//! altri, ma il suo `update_id` conta per non riceverlo di nuovo. Passano solo i
//! testi scritti e i pulsanti toccati da una persona in una chat privata; di una foto o
//! di un altro allegato si sa solo che e' arrivato.

use super::status::TelegramAccount;
use crate::validate::clip_with_ellipsis;
use serde_json::Value;

const NAME_MAX: usize = 64;
const PRIVATE_CHAT: &str = "private";
/// I contenuti che una persona manda al posto di un testo.
const ATTACHMENTS: [&str; 10] =
    ["photo", "voice", "audio", "document", "video", "video_note", "animation", "sticker", "location", "contact"];

/// Un testo scritto al bot in una chat privata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateMessage {
    pub chat_id: i64,
    pub sender: TelegramAccount,
    /// Vuoto se il messaggio e' altro: una foto, un vocale, un file.
    pub text: String,
    /// Quando e' stato scritto, secondo Telegram (ms).
    pub sent_at: i64,
}

/// Un pulsante toccato sotto un messaggio del bot in una chat privata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonTap {
    /// Da citare per confermare il tocco.
    pub id: String,
    pub chat_id: i64,
    pub user_id: i64,
    /// Il messaggio che porta il pulsante.
    pub message_id: i64,
    /// Il riferimento del pulsante, come torna da Telegram: puo' essere qualunque cosa.
    pub data: String,
}

/// Un aggiornamento che interessa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    Message(PrivateMessage),
    Tap(ButtonTap),
}

/// Gli aggiornamenti di una risposta.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Batch {
    /// L'offset da chiedere dopo questi aggiornamenti; `None` se non ce n'erano.
    pub next_offset: Option<i64>,
    /// Nell'ordine di Telegram: un pulsante cambia a chi vanno i testi che lo seguono.
    pub updates: Vec<Update>,
}

/// Legge il `result` di `getUpdates`. `None` se non e' un elenco, o se nessuna delle
/// sue voci ha un id: senza un offset nuovo Telegram le rimanderebbe per sempre.
pub fn parse(result: &Value) -> Option<Batch> {
    let updates = result.as_array()?;
    let next_offset = updates.iter().filter_map(|u| u["update_id"].as_i64()).max().map(|id| id.saturating_add(1));
    if next_offset.is_none() && !updates.is_empty() {
        return None;
    }
    Some(Batch { next_offset, updates: updates.iter().filter_map(read_update).collect() })
}

fn read_update(update: &Value) -> Option<Update> {
    let message = private_message(&update["message"]).map(Update::Message);
    message.or_else(|| button_tap(&update["callback_query"]).map(Update::Tap))
}

fn is_private(chat: &Value, from: &Value) -> bool {
    chat["type"].as_str() == Some(PRIVATE_CHAT) && from["is_bot"].as_bool() == Some(false)
}

fn button_tap(query: &Value) -> Option<ButtonTap> {
    let (message, from) = (&query["message"], &query["from"]);
    if !is_private(&message["chat"], from) {
        return None;
    }
    Some(ButtonTap {
        id: query["id"].as_str()?.to_string(),
        chat_id: message["chat"]["id"].as_i64()?,
        user_id: from["id"].as_i64()?,
        message_id: message["message_id"].as_i64()?,
        data: query["data"].as_str()?.to_string(),
    })
}

fn private_message(message: &Value) -> Option<PrivateMessage> {
    let (chat, from) = (&message["chat"], &message["from"]);
    if !is_private(chat, from) {
        return None;
    }
    Some(PrivateMessage {
        chat_id: chat["id"].as_i64()?,
        sender: TelegramAccount {
            user_id: from["id"].as_i64()?,
            name: full_name(from),
            username: from["username"].as_str().filter(|name| super::api::valid_username(name)).map(str::to_string),
        },
        text: text_of(message)?,
        sent_at: message["date"].as_i64()?.saturating_mul(1000),
    })
}

/// Il testo scritto; vuoto per un allegato, `None` per i messaggi di servizio.
fn text_of(message: &Value) -> Option<String> {
    match message["text"].as_str() {
        Some(text) => Some(text.trim().to_string()),
        None => ATTACHMENTS.iter().any(|kind| !message[*kind].is_null()).then(String::new),
    }
}

/// Nome e cognome scelti dall'utente su Telegram: testo qualunque, qui solo ridotto a una riga.
fn full_name(from: &Value) -> String {
    let parts = [&from["first_name"], &from["last_name"]].map(|v| v.as_str().unwrap_or_default());
    let words: Vec<&str> = parts
        .iter()
        .flat_map(|p| p.split(|c: char| c.is_whitespace() || c.is_control()))
        .filter(|w| !w.is_empty())
        .collect();
    clip_with_ellipsis(&words.join(" "), NAME_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::testing::{private_message as text_update, tap_update, NOW_MS, USER_ID};
    use serde_json::json;

    fn only_message(update: Value) -> PrivateMessage {
        match parse(&json!([update])).unwrap().updates.as_slice() {
            [Update::Message(message)] => message.clone(),
            other => panic!("non e' un messaggio solo: {other:?}"),
        }
    }

    #[test]
    fn a_private_text_is_read_with_its_sender() {
        let batch = parse(&json!([text_update(10, USER_ID, " /stato ")])).unwrap();
        assert_eq!(batch.next_offset, Some(11));
        let sender = TelegramAccount { user_id: USER_ID, name: "Ada Prova".into(), username: Some("ada_prova".into()) };
        let expected = PrivateMessage { chat_id: USER_ID, sender, text: "/stato".into(), sent_at: NOW_MS };
        assert_eq!(batch.updates, [Update::Message(expected)]);
    }

    #[test]
    fn groups_channels_bots_and_other_contents_are_skipped_but_count_for_the_offset() {
        let mut group = text_update(20, USER_ID, "/stato");
        group["message"]["chat"] = json!({ "id": -100, "type": "supergroup" });
        let channel = json!({ "update_id": 21, "channel_post": { "chat": { "id": -5, "type": "channel" } } });
        let mut bot = text_update(22, USER_ID, "/stato");
        bot["message"]["from"]["is_bot"] = json!(true);
        let mut photo = text_update(23, USER_ID, "");
        photo["message"].as_object_mut().unwrap().remove("text");
        let batch = parse(&json!([group, channel, bot, photo, { "update_id": 24 }, "x"])).unwrap();
        assert_eq!(batch, Batch { next_offset: Some(25), ..Batch::default() });
    }

    #[test]
    fn an_attachment_is_a_message_without_text_even_with_a_caption() {
        let mut photo = text_update(5, USER_ID, "");
        photo["message"].as_object_mut().unwrap().remove("text");
        photo["message"]["photo"] = json!([{ "file_id": "x" }]);
        photo["message"]["caption"] = json!("guarda qui");
        assert_eq!(only_message(photo).text, "");
    }

    #[test]
    fn a_tapped_button_is_read_only_from_a_person_in_a_private_chat() {
        let update = tap_update(30, USER_ID, "riferimento");
        let batch = parse(&json!([update])).unwrap();
        let tap = ButtonTap {
            id: "tap-30".into(),
            chat_id: USER_ID,
            user_id: USER_ID,
            message_id: 1,
            data: "riferimento".into(),
        };
        assert_eq!((batch.next_offset, batch.updates), (Some(31), vec![Update::Tap(tap)]));
        let mut group = update.clone();
        group["callback_query"]["message"]["chat"]["type"] = json!("group");
        let mut bot = update.clone();
        bot["callback_query"]["from"]["is_bot"] = json!(true);
        let mut orphan = update;
        orphan["callback_query"].as_object_mut().unwrap().remove("message");
        assert!(parse(&json!([group, bot, orphan])).unwrap().updates.is_empty());
    }

    #[test]
    fn texts_and_taps_keep_the_order_of_telegram() {
        let updates = json!([text_update(1, USER_ID, "a"), tap_update(2, USER_ID, "b"), text_update(3, USER_ID, "c")]);
        let read = parse(&updates).unwrap().updates.into_iter().map(|update| match update {
            Update::Message(message) => message.text,
            Update::Tap(tap) => tap.data,
        });
        assert_eq!(read.collect::<Vec<_>>(), ["a", "b", "c"]);
    }

    #[test]
    fn an_answer_that_would_come_back_forever_is_not_a_batch() {
        assert_eq!(parse(&json!({})), None);
        assert_eq!(parse(&json!([{ "message": {} }])), None);
        assert_eq!(parse(&json!([])), Some(Batch::default()));
    }

    #[test]
    fn names_are_reduced_to_a_short_line_and_unsafe_usernames_dropped() {
        let mut update = text_update(1, USER_ID, "x");
        update["message"]["from"]["first_name"] = json!(format!("A\n\t{}", "b".repeat(200)));
        update["message"]["from"]["username"] = json!("a/../b");
        let sender = only_message(update).sender;
        assert!(sender.name.starts_with("A bbb") && sender.name.chars().count() == NAME_MAX + 1);
        assert_eq!(sender.username, None);
    }
}
