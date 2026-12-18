//! Il token del bot: forma e conto nel portachiavi. Chi ha il token controlla il
//! bot: esce da qui solo con `expose`, per il portachiavi e per l'URL della Bot API.

use std::fmt;

/// Conto del portachiavi (servizio `cli-companion`). Diverso da quelli dei vecchi
/// connettori (`connector-*`), che `legacy_cleanup` elimina.
pub const TOKEN_ACCOUNT: &str = "telegram-bot-token";

/// Lunghezza della parte segreta, dopo i due punti.
const SECRET_MIN: usize = 30;
const SECRET_MAX: usize = 128;
/// Cifre dell'id del bot, al massimo.
const ID_DIGITS_MAX: usize = 20;

const MALFORMED: &str = "Il token non ha la forma giusta: copia per intero quello che ti ha dato BotFather.";

#[derive(Clone, PartialEq, Eq)]
pub struct BotToken(String);

impl BotToken {
    /// Un token `<cifre>:<lettere, cifre, _ e ->`. L'errore non riporta il testo ricevuto.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let token = raw.trim();
        let valid = token.split_once(':').is_some_and(|(id, secret)| valid_id(id) && valid_secret(secret));
        if valid {
            Ok(Self(token.to_string()))
        } else {
            Err(MALFORMED.to_string())
        }
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for BotToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BotToken(***)")
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= ID_DIGITS_MAX && id.bytes().all(|b| b.is_ascii_digit())
}

fn valid_secret(secret: &str) -> bool {
    (SECRET_MIN..=SECRET_MAX).contains(&secret.len())
        && secret.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::testing::FAKE_TOKEN;

    #[test]
    fn a_token_is_accepted_with_spaces_around() {
        assert_eq!(BotToken::parse(&format!("  {FAKE_TOKEN}\n")).unwrap().expose(), FAKE_TOKEN);
    }

    #[test]
    fn anything_that_could_change_the_url_or_the_curl_config_is_refused() {
        let secret = "A".repeat(SECRET_MIN);
        let too_long = format!("1:{}", "A".repeat(SECRET_MAX + 1));
        for bad in [
            String::new(),
            "123456".to_string(),
            format!(":{secret}"),
            format!("12a:{secret}"),
            format!("12:{}", &secret[1..]),
            format!("12:{secret}/getMe"),
            format!("12:{secret}\""),
            format!("12:{secret}\nurl"),
            format!("12:{secret}è"),
            too_long,
        ] {
            let error = BotToken::parse(&bad).unwrap_err();
            assert_eq!(error, MALFORMED, "{bad:?}");
        }
    }

    #[test]
    fn the_debug_form_hides_the_token() {
        let token = BotToken::parse(FAKE_TOKEN).unwrap();
        assert_eq!(format!("{token:?}"), "BotToken(***)");
    }
}
