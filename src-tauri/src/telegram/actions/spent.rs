//! I pulsanti che non valgono piu': gia' usati, scaduti o dimenticati. Non fanno nulla, ma
//! se servivano a cambiare a chi va il prossimo testo, quel testo non va a chi era scelto
//! prima: l'utente puo' averlo gia' scritto per l'altro.

use super::action::Redirect;
use super::refs::redirect_of;
use super::State;

/// Cosa si legge toccando un pulsante che non porta piu' a nulla.
pub const BUTTON_GONE: &str = "Questo pulsante non vale più: è già stato usato o è scaduto. Usa /attesa o /coda.";
/// Lo stesso, per un pulsante che sceglieva una sessione.
pub const SESSION_BUTTON_GONE: &str =
    "Questo pulsante non vale più e ora nessuna sessione è scelta: i tuoi messaggi non vanno a nessuno. \
     Scegline una con /sessioni.";
/// Lo stesso, per "Scrivi la risposta".
pub const ANSWER_BUTTON_GONE: &str = "Questo pulsante non vale più e i tuoi messaggi ora non vanno a nessuno. \
     Usa /attesa per rispondere a una domanda, /sessioni per scegliere una sessione.";

impl State {
    /// L'utente ha toccato `data`, che non e' piu' nel libro. Restituisce cosa dirgli.
    pub(super) fn spent_button(&mut self, data: &str) -> &'static str {
        let notice = match redirect_of(data) {
            None => return BUTTON_GONE,
            // Un doppio tocco: il prossimo testo e' gia' la risposta che voleva scrivere.
            Some(Redirect::Worker) if self.is_answering_from(data) => return BUTTON_GONE,
            Some(Redirect::Worker) => ANSWER_BUTTON_GONE,
            Some(Redirect::Session) => SESSION_BUTTON_GONE,
        };
        self.redirect_to_nobody();
        notice
    }

    /// Il prossimo testo risponde alla domanda scelta proprio con il pulsante `data`.
    fn is_answering_from(&self, data: &str) -> bool {
        self.answering.is_some() && self.answer_button.as_deref() == Some(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Il limite di Telegram per il testo di `answerCallbackQuery`.
    const NOTICE_MAX: usize = 200;

    #[test]
    fn the_notices_fit_in_a_telegram_alert() {
        for notice in [BUTTON_GONE, SESSION_BUTTON_GONE, ANSWER_BUTTON_GONE] {
            assert!(notice.chars().count() <= NOTICE_MAX, "{}: {notice}", notice.chars().count());
        }
    }
}
