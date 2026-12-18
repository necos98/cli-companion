//! L'abbinamento dell'account dell'utente (puro: ora e casualita' arrivano da fuori).
//! L'app mostra un codice monouso, l'utente lo scrive al bot, l'app mostra chi l'ha
//! scritto e solo la conferma nell'app crea il collegamento. Tutto in memoria.

use super::status::{TelegramAccount, TelegramPairing, TelegramPairingEnd};
use super::updates::PrivateMessage;

pub const CODE_LEN: usize = 8;
/// 32 simboli (nessuna preferenza nel resto della divisione), senza 0, O, 1 e I.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Quanto vale il codice e, dopo che qualcuno l'ha scritto, quanto c'e' per confermare.
pub const PAIRING_TTL_MS: i64 = 5 * 60 * 1000;
pub const ATTEMPTS_MAX: u32 = 5;
/// Come arriva il codice dal link `t.me/<bot>?start=<codice>`.
const START_COMMAND: &str = "/start";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Idle,
    Waiting {
        code: String,
        attempts_left: u32,
    },
    Claimed {
        chat_id: i64,
        account: TelegramAccount,
    },
}

#[derive(Debug, Default)]
pub struct Pairing {
    stage: Stage,
    expires_at: i64,
    /// Perche' l'ultimo tentativo e' finito senza collegamento.
    ended: Option<TelegramPairingEnd>,
}

/// Chi ha scritto il codice giusto, dopo la conferma nell'app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmed {
    pub chat_id: i64,
    pub account: TelegramAccount,
}

/// Come e' andato un messaggio arrivato durante l'abbinamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// Codice giusto: ora serve la conferma nell'app.
    Accepted,
    /// Codice sbagliato: conta come tentativo.
    Wrong,
    /// Nessun codice atteso, o un testo che non ne ha la forma.
    Ignored,
}

impl Pairing {
    /// Comincia da capo con un codice nuovo, ricavato da `random`.
    pub fn start(&mut self, random: [u8; CODE_LEN], now: i64) {
        let code = random.iter().map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()])).collect();
        *self = Self {
            stage: Stage::Waiting { code, attempts_left: ATTEMPTS_MAX },
            expires_at: now.saturating_add(PAIRING_TTL_MS),
            ended: None,
        };
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }

    fn expire(&mut self, now: i64) {
        if self.stage != Stage::Idle && now >= self.expires_at {
            self.end(TelegramPairingEnd::Expired);
        }
    }

    fn end(&mut self, why: TelegramPairingEnd) {
        *self = Self { ended: Some(why), ..Self::default() };
    }

    /// Un messaggio da un account non collegato.
    pub fn claim(&mut self, message: &PrivateMessage, now: i64) -> Claim {
        self.expire(now);
        let Stage::Waiting { code, attempts_left } = &mut self.stage else { return Claim::Ignored };
        let Some(candidate) = candidate_code(&message.text) else { return Claim::Ignored };
        if candidate == *code {
            self.stage = Stage::Claimed { chat_id: message.chat_id, account: message.sender.clone() };
            self.expires_at = now.saturating_add(PAIRING_TTL_MS);
            return Claim::Accepted;
        }
        *attempts_left -= 1;
        if *attempts_left == 0 {
            self.end(TelegramPairingEnd::TooManyAttempts);
        }
        Claim::Wrong
    }

    /// L'utente conferma nell'app l'account `user_id` che ha davanti. `None` se nel
    /// frattempo l'abbinamento e' scaduto o riguarda un altro account.
    pub fn confirm(&mut self, user_id: i64, now: i64) -> Option<Confirmed> {
        self.expire(now);
        match &self.stage {
            Stage::Claimed { chat_id, account } if account.user_id == user_id => {
                let confirmed = Confirmed { chat_id: *chat_id, account: account.clone() };
                self.cancel();
                Some(confirmed)
            }
            _ => None,
        }
    }

    /// L'abbinamento in corso, per l'interfaccia, e come e' finito l'ultimo.
    pub fn view(&mut self, now: i64) -> (Option<TelegramPairing>, Option<TelegramPairingEnd>) {
        self.expire(now);
        let expires_at = self.expires_at;
        let pairing = match &self.stage {
            Stage::Idle => None,
            Stage::Waiting { code, attempts_left } => {
                Some(TelegramPairing::Waiting { code: code.clone(), attempts_left: *attempts_left, expires_at })
            }
            Stage::Claimed { account, .. } => Some(TelegramPairing::Claimed { account: account.clone(), expires_at }),
        };
        (pairing, self.ended)
    }
}

/// Il codice scritto in un messaggio, da solo o dopo `/start`. Un testo che non ha la
/// forma di un codice (come il `/start` che Telegram manda da solo) non e' un tentativo.
fn candidate_code(text: &str) -> Option<String> {
    let code = text.strip_prefix(START_COMMAND).unwrap_or(text).trim().to_ascii_uppercase();
    (code.len() == CODE_LEN && code.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::testing::{STRANGER_ID, USER_ID};

    const RANDOM: [u8; CODE_LEN] = [0, 1, 2, 3, 32, 255, 30, 31];
    const CODE: &str = "ABCDA988";

    fn from(user_id: i64, text: &str) -> PrivateMessage {
        let sender = TelegramAccount { user_id, name: "Ada".into(), username: None };
        PrivateMessage { chat_id: user_id, sender, text: text.into(), sent_at: 0 }
    }

    fn started() -> (Pairing, String) {
        let mut pairing = Pairing::default();
        pairing.start(RANDOM, 0);
        let (Some(TelegramPairing::Waiting { code, .. }), None) = pairing.view(0) else { panic!("codice atteso") };
        (pairing, code)
    }

    #[test]
    fn the_code_comes_from_the_random_bytes_without_ambiguous_symbols() {
        let (_, code) = started();
        assert_eq!(code.len(), CODE_LEN);
        assert!(code.starts_with("ABCD"));
        assert!(!ALPHABET.iter().any(|b| b"01OI".contains(b)));
        assert_ne!(code, CODE, "i byte diversi danno simboli diversi");
    }

    #[test]
    fn the_right_code_waits_for_the_confirmation_in_the_app() {
        for text in
            [|c: &str| c.to_string(), |c: &str| format!("/start {c}"), |c: &str| format!(" {} ", c.to_lowercase())]
        {
            let (mut pairing, code) = started();
            assert_eq!(pairing.claim(&from(USER_ID, &text(&code)), 10), Claim::Accepted);
            let (Some(TelegramPairing::Claimed { account, .. }), None) = pairing.view(10) else { panic!() };
            assert_eq!(account.user_id, USER_ID);
            assert_eq!(pairing.confirm(STRANGER_ID, 10), None, "un altro account");
            assert_eq!(pairing.confirm(USER_ID, 10).unwrap().chat_id, USER_ID);
            assert_eq!(pairing.confirm(USER_ID, 10), None, "una volta sola");
        }
    }

    #[test]
    fn a_used_code_does_not_work_for_anyone_else() {
        let (mut pairing, code) = started();
        assert_eq!(pairing.claim(&from(USER_ID, &code), 1), Claim::Accepted);
        assert_eq!(pairing.claim(&from(STRANGER_ID, &code), 2), Claim::Ignored);
        assert_eq!(pairing.confirm(USER_ID, 3).unwrap().account.user_id, USER_ID);
    }

    #[test]
    fn an_expired_code_is_refused() {
        let (mut pairing, code) = started();
        assert_eq!(pairing.claim(&from(USER_ID, &code), PAIRING_TTL_MS), Claim::Ignored);
        assert_eq!(pairing.view(PAIRING_TTL_MS), (None, Some(TelegramPairingEnd::Expired)));
    }

    #[test]
    fn the_confirmation_expires_too() {
        let (mut pairing, code) = started();
        pairing.claim(&from(USER_ID, &code), 1000);
        assert_eq!(pairing.confirm(USER_ID, 1000 + PAIRING_TTL_MS), None);
        assert_eq!(pairing.view(1000 + PAIRING_TTL_MS).1, Some(TelegramPairingEnd::Expired));
    }

    #[test]
    fn after_the_last_wrong_attempt_even_the_right_code_fails() {
        let (mut pairing, code) = started();
        for _ in 0..ATTEMPTS_MAX {
            assert_eq!(pairing.claim(&from(STRANGER_ID, "ZZZZZZZZ"), 1), Claim::Wrong);
        }
        assert_eq!(pairing.claim(&from(USER_ID, &code), 1), Claim::Ignored);
        assert_eq!(pairing.view(1), (None, Some(TelegramPairingEnd::TooManyAttempts)));
    }

    #[test]
    fn a_text_that_is_not_a_code_is_not_an_attempt() {
        let (mut pairing, _) = started();
        for text in ["/start", "ciao", "", "ABCD-234", "ABCDEFGHJ", "èèèè"] {
            assert_eq!(pairing.claim(&from(USER_ID, text), 1), Claim::Ignored, "{text}");
        }
        let (Some(TelegramPairing::Waiting { attempts_left, .. }), _) = pairing.view(1) else { panic!() };
        assert_eq!(attempts_left, ATTEMPTS_MAX);
    }

    #[test]
    fn without_a_pairing_in_progress_nothing_is_accepted() {
        assert_eq!(Pairing::default().claim(&from(USER_ID, CODE), 0), Claim::Ignored);
        let (mut pairing, code) = started();
        pairing.cancel();
        assert_eq!(pairing.claim(&from(USER_ID, &code), 1), Claim::Ignored);
        assert_eq!(pairing.view(1), (None, None));
    }
}
