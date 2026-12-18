//! L'ordine fra testi e pulsanti: un testo va a chi era scelto quando l'utente l'ha
//! scritto, anche se arriva insieme ad altro e se i thread dell'app sono lenti.

use super::actions::{asking, button, only, open_details, question_id, text, with_phone, with_proposal, Input, Phone};
use super::sessions::{show_question, with_sessions};
use super::*;
use crate::board::TaskEvent;
use Input::{Tap, Write};

impl Phone<'_> {
    /// Il pulsante che sceglie la sessione `title`.
    pub(super) fn session_button(&mut self, title: &str) -> String {
        button(&only(self.write("/sessioni")), title)
    }

    /// Il pulsante per scrivere la risposta alla domanda aperta.
    pub(super) fn answer_button(&mut self) -> String {
        button(&only(self.write("/attesa")), "Scrivi")
    }

    /// Come `together`, con i thread dell'app fermi finche' il giro non e' finito. Poi le
    /// azioni girano dall'ultima alla prima. Restituisce tutti i testi mandati.
    pub(super) fn together_with_slow_app(&mut self, inputs: &[Input]) -> Vec<String> {
        self.bench.app.workers.hold();
        let mut sent = self.together(inputs);
        assert!(self.received().is_empty() && self.bench.app.decided().is_empty(), "chi ascolta non consegna");
        self.bench.app.workers.release_newest_first();
        sent.extend(self.listening.outbox.drain());
        sent.iter().map(text).collect()
    }

    /// I tab che hanno ricevuto un messaggio, in ordine.
    pub(super) fn reached(&self) -> Vec<String> {
        self.bench.app.replied.lock().unwrap().clone()
    }
}

/// La domanda di `show_question` riceve una risposta dal PC.
pub(super) fn close_question(phone: &Phone) {
    let mut board = asking();
    let answered = TaskEvent::QuestionAnswered { session: "tab-1".into(), question_id: question_id() };
    board.tasks[0].apply(answered, 4).unwrap();
    phone.bench.app.show("Alfa", board_view(&board));
}

// --- testi e scelta della sessione ---

#[test]
fn a_text_written_before_choosing_another_session_goes_to_the_first() {
    with_sessions("order-text-tap", |phone| {
        phone.choose("Menu");
        let cart = phone.session_button("Carrello");
        phone.together(&[Write("per il menu"), Tap(&cart)]);
        assert_eq!(phone.reached(), ["tab-m"]);
        phone.write("per il carrello");
        assert_eq!(phone.reached(), ["tab-m", "tab-c"]);
        assert_eq!(phone.received(), ["per il menu", "per il carrello"]);
    });
}

#[test]
fn a_text_written_after_choosing_a_session_goes_there_even_if_the_app_is_slow() {
    with_sessions("order-tap-text", |phone| {
        phone.choose("Menu");
        let cart = phone.session_button("Carrello");
        let sent = phone.together_with_slow_app(&[Tap(&cart), Write("per il carrello")]);
        assert_eq!(phone.reached(), ["tab-c"]);
        assert_eq!(phone.received(), ["per il carrello"]);
        assert!(sent[0].starts_with("💬 Sessione scelta") && sent[1].starts_with("📨"), "{sent:?}");
    });
}

#[test]
fn a_text_written_after_choosing_a_closed_session_does_not_go_to_the_previous_one() {
    with_sessions("order-tap-closed", |phone| {
        phone.choose("Menu");
        let cart = phone.session_button("Carrello");
        phone.bench.app.sessions.lock().unwrap().retain(|session| session.title != "Carrello");
        let sent = phone.together_with_slow_app(&[Tap(&cart), Write("per il carrello")]);
        assert!(phone.received().is_empty());
        assert!(sent[0].starts_with("La sessione è chiusa"), "{sent:?}");
        assert!(sent[1].starts_with("Nessuna sessione scelta"), "{sent:?}");
    });
}

// --- testi e domande dei worker ---

#[test]
fn a_text_written_after_choosing_to_answer_never_goes_to_the_session() {
    with_sessions("order-answer-chosen", |phone| {
        show_question(phone);
        phone.choose("Menu");
        let answer = phone.answer_button();
        // `/attesa` mostra la domanda, che da sola basta a far nascere il dubbio: scegliere
        // di nuovo la sessione lo toglie, e resta solo il tocco.
        phone.choose("Menu");
        let sent = phone.together_with_slow_app(&[Tap(&answer), Write("verde")]);
        assert!(sent.last().unwrap().starts_with("A chi va questo messaggio?"), "{sent:?}");
        assert!(phone.received().is_empty() && phone.bench.app.decided().is_empty());
    });
}

#[test]
fn a_text_written_after_choosing_to_answer_reaches_the_worker_without_a_session() {
    with_sessions("order-answer", |phone| {
        show_question(phone);
        let answer = phone.answer_button();
        phone.together_with_slow_app(&[Tap(&answer), Write("verde")]);
        assert_eq!(phone.bench.app.decided(), [format!("answer ws-1/a/{}: verde", question_id())]);
        assert!(phone.received().is_empty());
    });
}

#[test]
fn an_answer_to_a_question_closed_before_the_tap_does_not_go_to_the_session() {
    with_sessions("order-answer-closed", |phone| {
        show_question(phone);
        let answer = phone.answer_button();
        phone.choose("Menu");
        close_question(phone);
        let sent = phone.together_with_slow_app(&[Tap(&answer), Write("verde")]);
        assert!(phone.received().is_empty() && phone.bench.app.decided().is_empty());
        assert!(sent.len() == 2 && sent.iter().all(|text| text.contains("non è più aperta")), "{sent:?}");
        // Detto una volta, il prossimo testo e' della sessione.
        phone.together_with_slow_app(&[Write("per il menu")]);
        assert_eq!(phone.received(), ["per il menu"]);
    });
}

// --- consegne ---

#[test]
fn what_is_sent_to_a_session_arrives_in_the_order_it_was_written() {
    with_sessions("order-two-texts", |phone| {
        phone.choose("Menu");
        let sent = phone.together_with_slow_app(&[Write("uno"), Write("due"), Write("/ferma")]);
        assert_eq!(phone.received(), ["uno"]);
        assert!(sent[0].starts_with("📨"), "{sent:?}");
        assert!(sent[1].contains("sta lavorando") && sent[1].ends_with("«due»"), "{sent:?}");
        assert!(sent[2].starts_with("L'agente non sta lavorando"), "{sent:?}");
    });
}

#[test]
fn a_slow_session_does_not_hold_back_another_one() {
    with_sessions("order-two-sessions", |phone| {
        phone.choose("Menu");
        let cart = phone.session_button("Carrello");
        phone.together_with_slow_app(&[Write("per il menu"), Tap(&cart), Write("per il carrello")]);
        assert_eq!(phone.reached(), ["tab-c", "tab-m"], "l'ultima arrivata e' partita per prima");
        assert_eq!(phone.received(), ["per il carrello", "per il menu"]);
    });
}

#[test]
fn switching_off_stops_the_texts_still_waiting_their_turn() {
    with_sessions("order-switch-off", |phone| {
        phone.choose("Menu");
        phone.bench.app.workers.hold();
        phone.together(&[Write("uno"), Write("due")]);
        phone.listening.link.actions.end_session_chat();
        phone.bench.app.workers.release_newest_first();
        assert!(phone.received().is_empty());
        let sent = phone.listening.outbox.drain();
        assert_eq!(sent.len(), 2);
        assert!(sent.iter().all(|sent| text(sent).starts_with("La chat con le sessioni è spenta")));
    });
}

#[test]
fn a_decision_does_not_stop_who_is_listening() {
    with_phone("order-slow-decision", |phone| {
        phone.bench.app.show("Alfa", with_proposal("Uno"));
        let accept = button(&open_details(phone), "✅ Accetta");
        phone.bench.app.workers.hold();
        let answered = phone.together(&[Tap(&accept), Write("/aiuto")]);
        assert!(text(&only(answered)).starts_with("Cosa puoi"), "il comando non aspetta la decisione");
        assert!(phone.bench.app.decided().is_empty());
        phone.bench.app.workers.release_newest_first();
        assert_eq!(phone.bench.app.decided().len(), 1);
    });
}
