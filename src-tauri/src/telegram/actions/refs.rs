//! I riferimenti dei pulsanti: opachi, con scadenza e monouso, salvo quelli che si possono
//! ripetere. Stanno solo in memoria, quindi dopo un riavvio nessun pulsante vecchio fa
//! qualcosa.
//!
//! Un riferimento che cambia a chi va il prossimo testo lo porta scritto davanti: cosi' si
//! sa a cosa serviva anche quando non e' piu' nel libro. Non dice altro.

use super::action::{Action, Choice, Redirect};
use crate::telegram::keyboard::{Button, Keyboard};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use std::collections::HashMap;

/// Byte casuali di un riferimento: in base64 sta nei 64 byte di `callback_data`.
const REF_BYTES: usize = 16;
/// I segni di `Redirect`: il punto non compare mai nella parte casuale.
const SESSION_MARK: &str = "s.";
const WORKER_MARK: &str = "w.";
/// Riferimenti validi insieme; oltre si dimenticano i piu' vecchi.
const REFS_MAX: usize = 400;

struct Entry {
    action: Action,
    expires_at: i64,
    /// Il messaggio che lo porta.
    message: u64,
    /// I pulsanti del messaggio sono alternative: usarne uno li consuma tutti.
    exclusive: bool,
}

/// Un'azione scelta.
#[derive(Debug, PartialEq, Eq)]
pub struct Taken {
    pub action: Action,
    pub exclusive: bool,
}

#[derive(Default)]
pub struct RefBook {
    entries: HashMap<String, Entry>,
    /// Cresce a ogni messaggio: un numero piu' basso e' un messaggio piu' vecchio.
    next_message: u64,
}

impl RefBook {
    /// I pulsanti di un messaggio, validi fino a `expires_at`.
    pub fn issue(&mut self, rows: Vec<Vec<Choice>>, exclusive: bool, expires_at: i64) -> Result<Keyboard, String> {
        self.next_message += 1;
        let message = self.next_message;
        let mut keyboard = Keyboard::default();
        for row in rows {
            let mut buttons = Vec::with_capacity(row.len());
            for Choice { label, action } in row {
                let data = new_ref(&action)?;
                self.entries.insert(data.clone(), Entry { action, expires_at, message, exclusive });
                buttons.push(Button { label, data });
            }
            keyboard.rows.push(buttons);
        }
        self.trim();
        Ok(keyboard)
    }

    /// Usa il riferimento `data`, e lo consuma se non si puo' ripetere. `None`: mai
    /// esistito, gia' usato o scaduto.
    pub fn take(&mut self, data: &str, now: i64) -> Option<Taken> {
        self.entries.retain(|_, entry| now < entry.expires_at);
        let entry = self.entries.get(data)?;
        if entry.action.is_repeatable() && !entry.exclusive {
            return Some(Taken { action: entry.action.clone(), exclusive: false });
        }
        let Entry { action, message, exclusive, .. } = self.entries.remove(data)?;
        if exclusive {
            self.entries.retain(|_, entry| entry.message != message);
        }
        Some(Taken { action, exclusive })
    }

    /// Dimentica i pulsanti la cui azione soddisfa `stale`.
    pub fn forget(&mut self, stale: impl Fn(&Action) -> bool) {
        self.entries.retain(|_, entry| !stale(&entry.action));
    }

    /// Toglie interi messaggi, dal piu' vecchio, finche' si torna entro il limite.
    fn trim(&mut self) {
        while self.entries.len() > REFS_MAX {
            let Some(oldest) = self.entries.values().map(|entry| entry.message).min() else { return };
            self.entries.retain(|_, entry| entry.message != oldest);
        }
    }
}

/// A chi mandava il prossimo testo il pulsante `data`, anche se non vale piu'.
pub fn redirect_of(data: &str) -> Option<Redirect> {
    [Redirect::Session, Redirect::Worker].into_iter().find(|redirect| data.starts_with(mark(*redirect)))
}

fn mark(redirect: Redirect) -> &'static str {
    match redirect {
        Redirect::Session => SESSION_MARK,
        Redirect::Worker => WORKER_MARK,
    }
}

fn new_ref(action: &Action) -> Result<String, String> {
    let mut random = [0u8; REF_BYTES];
    getrandom::fill(&mut random).map_err(|e| format!("generatore casuale non disponibile: {e}"))?;
    let mark = action.redirects_texts().map(mark).unwrap_or_default();
    Ok(format!("{mark}{}", URL_SAFE_NO_PAD.encode(random)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::QuestionRef;

    const EXPIRY: i64 = 1_000;

    fn pause(ws: &str) -> Choice {
        Choice::new(ws, Action::PauseQueue { workspace_id: ws.into(), paused: true })
    }

    fn row(book: &mut RefBook, exclusive: bool) -> Vec<String> {
        let keyboard = book.issue(vec![vec![pause("a"), pause("b")]], exclusive, EXPIRY).unwrap();
        keyboard.rows[0].iter().map(|button| button.data.clone()).collect()
    }

    #[test]
    fn a_reference_is_opaque_short_and_works_once() {
        let mut book = RefBook::default();
        let refs = row(&mut book, false);
        assert!(refs.iter().all(|r| r.len() <= 64));
        assert_ne!(refs[0], refs[1]);
        assert_eq!(book.take(&refs[0], 0), Some(Taken { action: pause("a").action, exclusive: false }));
        assert_eq!(book.take(&refs[0], 0), None, "il doppio tocco non trova nulla");
        assert!(book.take(&refs[1], 0).is_some(), "gli altri pulsanti dell'elenco restano");
        assert_eq!(book.take("inventato", 0), None);
    }

    #[test]
    fn a_session_can_be_chosen_until_its_button_expires() {
        let mut book = RefBook::default();
        let choice = Choice::new("Menu", Action::ChooseSession("tab-m".into()));
        let keyboard = book.issue(vec![vec![choice.clone()]], false, EXPIRY).unwrap();
        let data = &keyboard.rows[0][0].data;
        for now in [0, EXPIRY - 1] {
            assert_eq!(book.take(data, now), Some(Taken { action: choice.action.clone(), exclusive: false }));
        }
        assert_eq!(book.take(data, EXPIRY), None);
    }

    #[test]
    fn a_reference_says_whether_it_redirects_texts_and_nothing_else() {
        let question = QuestionRef { workspace_id: "ws-1".into(), task_id: "a".into(), question_id: "q-1".into() };
        for (action, redirect, mark) in [
            (Action::ChooseSession("tab-m".into()), Some(Redirect::Session), SESSION_MARK),
            (Action::WriteAnswer(question.clone()), Some(Redirect::Worker), WORKER_MARK),
            (Action::Answer { question, text: "Rosso".into() }, None, ""),
            (Action::WriteToSession { tab_id: "tab-m".into(), text: "ciao".into() }, None, ""),
        ] {
            let data = new_ref(&action).unwrap();
            assert_eq!(redirect_of(&data), redirect);
            assert!(data.len() <= 64);
            let random = URL_SAFE_NO_PAD.decode(data.strip_prefix(mark).unwrap()).unwrap();
            assert_eq!(random.len(), REF_BYTES, "oltre al segno c'e' solo il caso");
        }
        assert_eq!(redirect_of(""), None);
    }

    #[test]
    fn one_choice_consumes_the_alternatives_of_its_message_only() {
        let mut book = RefBook::default();
        let (first, second) = (row(&mut book, true), row(&mut book, true));
        assert!(book.take(&first[0], 0).is_some());
        assert_eq!(book.take(&first[1], 0), None);
        assert!(book.take(&second[1], 0).is_some());
    }

    #[test]
    fn a_reference_expires() {
        let mut book = RefBook::default();
        let refs = row(&mut book, false);
        assert!(book.take(&refs[0], EXPIRY - 1).is_some());
        assert_eq!(book.take(&refs[1], EXPIRY), None);
    }

    #[test]
    fn the_book_is_bounded_and_the_oldest_messages_give_way() {
        let mut book = RefBook::default();
        let first = row(&mut book, false);
        (0..REFS_MAX / 2).for_each(|_| drop(row(&mut book, false)));
        let last = row(&mut book, false);
        assert!(book.entries.len() <= REFS_MAX);
        assert_eq!(book.take(&first[0], 0), None);
        assert!(book.take(&last[0], 0).is_some());
    }
}
