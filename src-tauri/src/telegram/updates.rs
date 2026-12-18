//! La lettura tollerante di `getUpdates` (pura). Il JSON arriva dalla rete: un
//! aggiornamento incompleto o che non interessa si salta, senza far fallire gli
//! altri, ma il suo `update_id` conta per non riceverlo di nuovo. Passano solo i
//! testi scritti da una persona in una chat privata.

use super::status::TelegramAccount;
use crate::validate::clip_with_ellipsis;
use serde_json::Value;

const NAME_MAX: usize = 64;
const PRIVATE_CHAT: &str = "private";

/// Un testo scritto al bot in una chat privata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateMessage {
    pub chat_id: i64,
    pub sender: TelegramAccount,
    pub text: String,
    /// Quando e' stato scritto, secondo Telegram (ms).
    pub sent_at: i64,
}

/// Gli aggiornamenti di una risposta.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Batch {
    /// L'offset da chiedere dopo questi aggiornamenti; `None` se non ce n'erano.
    pub next_offset: Option<i64>,
    pub messages: Vec<PrivateMessage>,
}

/// Legge il `result` di `getUpdates`. `None` se non e' un elenco, o se nessuna delle
/// sue voci ha un id: senza un offset nuovo Telegram le rimanderebbe per sempre.
pub fn parse(result: &Value) -> Option<Batch> {
    let updates = result.as_array()?;
    let next_offset = updates.iter().filter_map(|u| u["update_id"].as_i64()).max().map(|id| id.saturating_add(1));
    if next_offset.is_none() && !updates.is_empty() {
        return None;
    }
    let messages = updates.iter().filter_map(|u| private_message(&u["message"])).collect();
    Some(Batch { next_offset, messages })
}

fn private_message(message: &Value) -> Option<PrivateMessage> {
    let (chat, from) = (&message["chat"], &message["from"]);
    if chat["type"].as_str() != Some(PRIVATE_CHAT) || from["is_bot"].as_bool() != Some(false) {
        return None;
    }
    Some(PrivateMessage {
        chat_id: chat["id"].as_i64()?,
        sender: TelegramAccount {
            user_id: from["id"].as_i64()?,
            name: full_name(from),
            username: from["username"].as_str().filter(|name| super::api::valid_username(name)).map(str::to_string),
        },
        text: message["text"].as_str()?.trim().to_string(),
        sent_at: message["date"].as_i64()?.saturating_mul(1000),
    })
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
    use crate::telegram::testing::{private_message as text_update, NOW_MS, USER_ID};
    use serde_json::json;

    #[test]
    fn a_private_text_is_read_with_its_sender() {
        let batch = parse(&json!([text_update(10, USER_ID, " /stato ")])).unwrap();
        assert_eq!(batch.next_offset, Some(11));
        let sender = TelegramAccount { user_id: USER_ID, name: "Ada Prova".into(), username: Some("ada_prova".into()) };
        let expected = PrivateMessage { chat_id: USER_ID, sender, text: "/stato".into(), sent_at: NOW_MS };
        assert_eq!(batch.messages, [expected]);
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
        assert_eq!(batch, Batch { next_offset: Some(25), messages: Vec::new() });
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
        let sender = parse(&json!([update])).unwrap().messages.remove(0).sender;
        assert!(sender.name.starts_with("A bbb") && sender.name.chars().count() == NAME_MAX + 1);
        assert_eq!(sender.username, None);
    }
}
