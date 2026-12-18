//! I pulsanti toccati di nuovo, scaduti o dimenticati: il testo che segue non va mai a chi
//! era scelto prima, se il pulsante serviva a cambiarlo.

use super::actions::{button, only, question_id, text, with_proposal, Input, Phone};
use super::ordering::close_question;
use super::sessions::{show_question, with_sessions};
use super::*;
use crate::telegram::actions::{ANSWER_BUTTON_GONE, SESSION_BUTTON_GONE};
use Input::{Tap, Write};

const MINUTE: Duration = Duration::from_secs(60);
/// Elenchi di due sessioni che bastano a far dimenticare i pulsanti piu' vecchi.
const LISTS_TO_FORGET: usize = 200;

/// Tocca `spent` e scrive nello stesso giro: il testo non va a nessuno e l'utente lo legge.
fn assert_text_goes_to_nobody(phone: &mut Phone, spent: &str) {
    let sent = phone.together_with_slow_app(&[Tap(spent), Write("per un altro")]);
    assert!(phone.received().is_empty(), "{:?}", phone.reached());
    assert!(phone.bench.app.decided().is_empty());
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("Non ho inviato nulla a nessuno") && sent[0].contains("/sessioni"), "{sent:?}");
}

// --- scelta della sessione ---

#[test]
fn a_session_of_the_same_list_can_be_chosen_again() {
    with_sessions("spent-same-list", |phone| {
        let list = only(phone.write("/sessioni"));
        let (menu, cart) = (button(&list, "Menu"), button(&list, "Carrello"));
        phone.tap(&menu);
        phone.tap(&cart);
        let sent = phone.together_with_slow_app(&[Tap(&menu), Write("per il menu")]);
        assert_eq!(phone.reached(), ["tab-m"]);
        assert_eq!(phone.received(), ["per il menu"]);
        assert!(sent[0].starts_with("💬 Sessione scelta · Alfa\nMenu"), "{sent:?}");
    });
}

#[test]
fn an_expired_session_button_leaves_no_session_chosen() {
    with_sessions("spent-expired", |phone| {
        let old = phone.session_button("Menu");
        phone.bench.clock.advance(MINUTE * 31);
        phone.choose("Carrello");
        assert_text_goes_to_nobody(phone, &old);
        phone.assert_gone_saying(&old, SESSION_BUTTON_GONE);
        // Si riparte scegliendo.
        phone.choose("Menu");
        phone.together_with_slow_app(&[Write("per il menu")]);
        assert_eq!(phone.reached(), ["tab-m"]);
    });
}

#[test]
fn a_session_button_forgotten_to_make_room_leaves_no_session_chosen() {
    with_sessions("spent-forgotten", |phone| {
        let old = phone.session_button("Menu");
        (0..LISTS_TO_FORGET).for_each(|_| drop(phone.write("/sessioni")));
        phone.choose("Carrello");
        assert_text_goes_to_nobody(phone, &old);
    });
}

#[test]
fn a_session_button_from_before_a_restart_leaves_no_session_chosen() {
    with_sessions("spent-restart", |phone| {
        let old = phone.session_button("Menu");
        let listening = super::listening::Listening::new(phone.bench);
        let mut again = Phone::new(phone.bench, &listening);
        again.choose("Carrello");
        assert_text_goes_to_nobody(&mut again, &old);
    });
}

#[test]
fn a_session_that_cannot_be_chosen_does_not_turn_the_text_into_an_answer() {
    with_sessions("spent-while-answering", |phone| {
        show_question(phone);
        let expired = phone.session_button("Menu");
        phone.bench.clock.advance(MINUTE * 31);
        let closed = phone.session_button("Menu");
        phone.bench.app.sessions.lock().unwrap().retain(|session| session.title != "Menu");
        for failing in [expired, closed] {
            phone.choose("Carrello");
            let answer = phone.answer_button();
            phone.tap(&answer);
            let sent = phone.together_with_slow_app(&[Tap(&failing), Write("per il menu")]);
            assert!(phone.received().is_empty() && phone.bench.app.decided().is_empty());
            assert!(sent.last().unwrap().starts_with("Nessuna sessione scelta"), "{sent:?}");
        }
    });
}

// --- "Scrivi la risposta" ---

#[test]
fn an_expired_button_to_answer_does_not_send_the_text_to_the_session() {
    with_sessions("spent-answer-expired", |phone| {
        show_question(phone);
        let answer = phone.answer_button();
        phone.bench.clock.advance(MINUTE * 60 * 24);
        phone.choose("Menu");
        assert_text_goes_to_nobody(phone, &answer);
        phone.assert_gone_saying(&answer, ANSWER_BUTTON_GONE);
    });
}

#[test]
fn a_used_button_to_answer_does_not_send_the_text_to_the_session() {
    with_sessions("spent-answer-used", |phone| {
        show_question(phone);
        let answer = phone.answer_button();
        phone.together(&[Tap(&answer), Write("verde")]);
        assert_eq!(phone.bench.app.decided(), [format!("answer ws-1/a/{}: verde", question_id())]);
        phone.choose("Menu");
        phone.together(&[Tap(&answer), Write("anzi, blu")]);
        assert!(phone.received().is_empty(), "{:?}", phone.reached());
    });
}

#[test]
fn tapping_twice_to_answer_keeps_the_answer_and_the_session() {
    with_sessions("spent-answer-twice", |phone| {
        show_question(phone);
        let answer = phone.answer_button();
        phone.choose("Menu");
        let sent = phone.together_with_slow_app(&[Tap(&answer), Tap(&answer), Write("verde")]);
        assert!(sent.last().unwrap().starts_with("A chi va questo messaggio?"), "{sent:?}");
        assert!(phone.received().is_empty() && phone.bench.app.decided().is_empty());
    });
}

#[test]
fn another_spent_button_to_answer_does_not_leave_the_text_to_the_open_answer() {
    with_sessions("spent-answer-other", |phone| {
        show_question(phone);
        let old = phone.answer_button();
        phone.bench.clock.advance(MINUTE * 60 * 24);
        let answer = phone.answer_button();
        phone.tap(&answer);
        assert_text_goes_to_nobody(phone, &old);
    });
}

// --- domande chiuse, poi una sessione ---

#[test]
fn choosing_a_session_after_reading_that_the_question_is_closed_sends_the_text_there() {
    with_sessions("spent-closed-then-chosen", |phone| {
        show_question(phone);
        let (answer, menu) = (phone.answer_button(), phone.session_button("Menu"));
        close_question(phone);
        assert!(text(&only(phone.tap(&answer))).contains("non è più aperta"));
        phone.together_with_slow_app(&[Tap(&menu), Write("per il menu")]);
        assert_eq!(phone.reached(), ["tab-m"]);
        assert_eq!(phone.received(), ["per il menu"]);
    });
}

#[test]
fn choosing_a_session_when_the_time_to_answer_is_over_sends_the_text_there() {
    with_sessions("spent-late-then-chosen", |phone| {
        show_question(phone);
        let answer = phone.answer_button();
        phone.tap(&answer);
        phone.bench.clock.advance(MINUTE * 10);
        let menu = phone.session_button("Menu");
        phone.together_with_slow_app(&[Tap(&menu), Write("per il menu")]);
        assert_eq!(phone.received(), ["per il menu"]);
    });
}

#[test]
fn choosing_a_session_while_the_question_is_open_still_asks_for_whom() {
    with_sessions("spent-open-then-chosen", |phone| {
        show_question(phone);
        let (answer, menu) = (phone.answer_button(), phone.session_button("Menu"));
        let sent = phone.together_with_slow_app(&[Tap(&answer), Tap(&menu), Write("verde")]);
        assert!(sent.last().unwrap().starts_with("A chi va questo messaggio?"), "{sent:?}");
        assert!(phone.received().is_empty() && phone.bench.app.decided().is_empty());
    });
}

// --- decisioni ---

#[test]
fn a_spent_decision_does_nothing_and_keeps_the_session() {
    with_sessions("spent-decision", |phone| {
        phone.bench.app.show("Alfa", with_proposal("Uno"));
        let notice = only(phone.write("/attesa"));
        let used = only(phone.tap(&button(&notice, "dettaglio")));
        let (accept, discard) = (button(&used, "✅ Accetta"), button(&used, "Scarta"));
        phone.tap(&accept);
        show_question(phone);
        let expired = button(&only(phone.write("/attesa")), "Rosso");
        phone.bench.clock.advance(MINUTE * 60 * 24);
        assert_eq!(phone.bench.app.decided().len(), 1, "solo la proposta accettata");

        phone.choose("Menu");
        for (round, spent) in [accept, discard, expired].iter().enumerate() {
            let message = format!("giro {round}");
            phone.together(&[Tap(spent), Write(&message)]);
            assert_eq!(phone.received().last(), Some(&message));
            phone.agent_replies(&message, "ok");
            phone.next_reply();
        }
        assert!(phone.bench.app.decided().is_empty());
        assert_eq!(phone.reached(), ["tab-m"; 3]);
    });
}
