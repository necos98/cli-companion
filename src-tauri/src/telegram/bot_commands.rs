//! Chi puo' parlare con il bot e cosa puo' chiedere (puro).

use super::settings::Owner;
use super::updates::{ButtonTap, PrivateMessage};

/// Un comando piu' vecchio non si esegue: chi l'ha mandato non se lo aspetta piu'.
pub const COMMAND_MAX_AGE_MS: i64 = 2 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotCommand {
    Status,
    Workspaces,
    Queue,
    /// Cio' che aspetta una decisione dell'utente.
    Waiting,
    /// Le sessioni aperte a cui si puo' scrivere.
    Sessions,
    /// Lascia la sessione scelta.
    Leave,
    /// Interrompe l'agente della sessione scelta.
    Interrupt,
    Help,
    /// Un comando che non esiste, o un testo qualunque.
    Unknown,
}

impl BotCommand {
    /// `/nome` o `/nome@bot`, con eventuali argomenti ignorati.
    pub fn parse(text: &str) -> Self {
        let word = text.split_whitespace().next().unwrap_or_default();
        let name = word.split('@').next().unwrap_or_default().to_lowercase();
        match name.as_str() {
            "/stato" => Self::Status,
            "/workspace" => Self::Workspaces,
            "/coda" => Self::Queue,
            "/attesa" => Self::Waiting,
            "/sessioni" => Self::Sessions,
            "/esci" => Self::Leave,
            "/ferma" => Self::Interrupt,
            // `/start` lo manda Telegram quando si apre la chat.
            "/aiuto" | "/help" | "/start" => Self::Help,
            _ => Self::Unknown,
        }
    }
}

/// Cosa fare di un messaggio quando c'e' un account collegato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// Non viene dall'account collegato: si ignora, senza rispondere.
    Stranger,
    /// Arrivato troppo tardi: non si esegue.
    Stale,
    Command(BotCommand),
}

/// Solo l'account collegato, nella sua chat, puo' usare i pulsanti.
pub fn may_tap(owner: &Owner, tap: &ButtonTap) -> bool {
    tap.user_id == owner.account.user_id && tap.chat_id == owner.chat_id
}

pub fn admit(owner: &Owner, message: &PrivateMessage, now: i64) -> Admission {
    if message.sender.user_id != owner.account.user_id || message.chat_id != owner.chat_id {
        Admission::Stranger
    } else if now.saturating_sub(message.sent_at) > COMMAND_MAX_AGE_MS {
        Admission::Stale
    } else {
        Admission::Command(BotCommand::parse(&message.text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::status::TelegramAccount;
    use crate::telegram::testing::{NOW_MS, STRANGER_ID, USER_ID};

    fn account(user_id: i64) -> TelegramAccount {
        TelegramAccount { user_id, name: "Ada".into(), username: None }
    }

    fn owner() -> Owner {
        Owner { chat_id: USER_ID, account: account(USER_ID) }
    }

    fn stato(user_id: i64, chat_id: i64, sent_at: i64) -> PrivateMessage {
        PrivateMessage { chat_id, sender: account(user_id), text: "/stato".into(), sent_at }
    }

    #[test]
    fn commands_are_recognised_with_bot_name_case_and_arguments() {
        for (text, command) in [
            ("/stato", BotCommand::Status),
            ("/STATO", BotCommand::Status),
            ("/workspace@esempio_bot", BotCommand::Workspaces),
            ("/coda adesso", BotCommand::Queue),
            ("/attesa", BotCommand::Waiting),
            ("/sessioni", BotCommand::Sessions),
            ("/esci", BotCommand::Leave),
            ("/ferma", BotCommand::Interrupt),
            ("/aiuto", BotCommand::Help),
            ("/start ABCD2345", BotCommand::Help),
            ("/statoo", BotCommand::Unknown),
            ("stato", BotCommand::Unknown),
            ("", BotCommand::Unknown),
        ] {
            assert_eq!(BotCommand::parse(text), command, "{text}");
        }
    }

    #[test]
    fn only_the_linked_user_in_the_linked_chat_is_admitted() {
        let admit_now = |message| admit(&owner(), &message, NOW_MS);
        assert_eq!(admit_now(stato(USER_ID, USER_ID, NOW_MS)), Admission::Command(BotCommand::Status));
        assert_eq!(admit_now(stato(STRANGER_ID, STRANGER_ID, NOW_MS)), Admission::Stranger);
        assert_eq!(admit_now(stato(STRANGER_ID, USER_ID, NOW_MS)), Admission::Stranger);
        assert_eq!(admit_now(stato(USER_ID, STRANGER_ID, NOW_MS)), Admission::Stranger);
    }

    #[test]
    fn a_command_is_too_old_after_two_minutes() {
        let sent = stato(USER_ID, USER_ID, NOW_MS);
        assert_eq!(admit(&owner(), &sent, NOW_MS + COMMAND_MAX_AGE_MS), Admission::Command(BotCommand::Status));
        assert_eq!(admit(&owner(), &sent, NOW_MS + COMMAND_MAX_AGE_MS + 1), Admission::Stale);
        // L'orologio del PC indietro rispetto a Telegram non blocca i comandi.
        assert_eq!(admit(&owner(), &sent, NOW_MS - 60_000), Admission::Command(BotCommand::Status));
    }
}
