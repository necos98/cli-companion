//! La risposta a una domanda mandata da fuori dal terminale: consegna, chiusura della
//! domanda e tutti i casi in cui non deve arrivare nulla.

use super::*;
use crate::automation::answer::{answer_question, AnswerError, QuestionRef};

fn question(id: &str) -> QuestionRef {
    QuestionRef { workspace_id: "ws-1".into(), task_id: "a".into(), question_id: id.into() }
}

/// Un worker che ha chiesto qualcosa ma non ha ancora chiuso il turno.
fn asking() -> (AutomationState, FakeHost, String) {
    let (st, h, w) = running(DeliveryMode::Commit, false);
    call(&st, &h, &w, "get_task", json!({})).unwrap();
    call(&st, &h, &w, "ask_user", json!({ "question": "Which db?" })).unwrap();
    (st, h, w)
}

/// Un worker che aspetta la risposta a "q-1-1".
fn waiting() -> (AutomationState, FakeHost, String) {
    let (st, h, w) = asking();
    stop(&st, &h, &w, Some(false), None);
    assert_eq!(task(&st, &h, "a")["worker_status"], "awaiting_answer");
    (st, h, w)
}

fn typed(h: &FakeHost) -> Vec<String> {
    h.typed.lock().unwrap().iter().map(|(_, text)| text.clone()).collect()
}

fn pasted(text: &str) -> String {
    format!("\x1b[200~{text}\x1b[201~")
}

#[test]
fn the_answer_reaches_the_worker_closes_the_question_and_the_worker_resumes() {
    let (st, h, w) = waiting();
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), "Postgres"), Ok(w.clone()));
    assert_eq!(*h.typed.lock().unwrap(), [(w.clone(), pasted("Postgres")), (w, "\r".to_string())]);
    let t = task(&st, &h, "a");
    assert!(t.get("question").is_none() && t["questions"][0]["answered_at"].is_i64());
    assert_eq!(t["worker_status"], "running");
    // La stessa domanda non si risponde due volte.
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), "SQLite"), Err(AnswerError::Closed));
    assert_eq!(typed(&h).len(), 2);
}

#[test]
fn a_text_on_more_lines_is_one_message_without_control_characters() {
    let (st, h, _) = waiting();
    answer_question(&st, &h, &question("q-1-1"), "uno\r\ndue\x1b[201~\x03\rtre").unwrap();
    assert_eq!(typed(&h), [pasted("uno\ndue[201~\ntre"), "\r".to_string()], "un solo invio, alla fine");
}

#[test]
fn an_empty_or_endless_answer_is_refused() {
    let (st, h, _) = waiting();
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), " \x1b\n "), Err(AnswerError::Empty));
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), &"x".repeat(8_001)), Err(AnswerError::TooLong));
    assert!(typed(&h).is_empty());
}

#[test]
fn another_question_or_task_gets_nothing() {
    let (st, h, _) = waiting();
    let elsewhere = [
        question("q-1-2"),
        QuestionRef { task_id: "b".into(), ..question("q-1-1") },
        QuestionRef { workspace_id: "ws-2".into(), ..question("q-1-1") },
    ];
    for question in elsewhere {
        assert_eq!(answer_question(&st, &h, &question, "sì"), Err(AnswerError::Closed));
    }
    assert!(typed(&h).is_empty());
}

#[test]
fn a_worker_still_in_its_turn_is_not_interrupted() {
    let (st, h, _) = asking();
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), "sì"), Err(AnswerError::NotWaiting));
    assert!(typed(&h).is_empty());
}

#[test]
fn an_answer_never_reaches_a_permission_prompt() {
    // Il permesso c'e' gia': non si scrive nulla.
    let (st, h, w) = waiting();
    hook(&st, &h, &w, "needs-input");
    assert_eq!(task(&st, &h, "a")["worker_status"], "needs_input");
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), "sì"), Err(AnswerError::NotWaiting));
    assert!(typed(&h).is_empty());

    // Il permesso arriva fra il testo e l'invio: l'invio, che lo approverebbe, non parte.
    let (st, h, w) = waiting();
    let st = Arc::new(st);
    let (state, host) = (st.clone(), h.clone());
    *h.during_pause.lock().unwrap() = Some(Box::new(move || {
        hook(&state, &host, &w, "needs-input");
    }));
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), "sì"), Err(AnswerError::NotSubmitted));
    assert_eq!(typed(&h), [pasted("sì")]);
    assert_eq!(task(&st, &h, "a")["worker_status"], "needs_input", "il permesso aspetta ancora");
}

#[test]
fn two_answers_together_deliver_only_the_first() {
    let (st, h, _) = waiting();
    let st = Arc::new(st);
    let (state, host, second) = (st.clone(), h.clone(), Arc::new(Mutex::new(None)));
    let outcome = second.clone();
    *h.during_pause.lock().unwrap() = Some(Box::new(move || {
        *outcome.lock().unwrap() = Some(answer_question(&state, &host, &question("q-1-1"), "due"));
    }));
    assert!(answer_question(&st, &h, &question("q-1-1"), "uno").is_ok());
    assert_eq!(second.lock().unwrap().take(), Some(Err(AnswerError::InProgress)));
    assert_eq!(typed(&h), [pasted("uno"), "\r".to_string()]);
}

#[test]
fn an_answer_given_in_the_terminal_meanwhile_wins() {
    let (st, h, w) = waiting();
    let st = Arc::new(st);
    let (state, host) = (st.clone(), h.clone());
    *h.during_pause.lock().unwrap() = Some(Box::new(move || {
        state.run(&host, |r| r.user_input(&w, now_millis()));
    }));
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), "sì"), Err(AnswerError::NotSubmitted));
    assert_eq!(typed(&h), [pasted("sì")]);
}

#[test]
fn a_terminal_that_refuses_input_leaves_the_question_open() {
    let (st, h, _) = waiting();
    *h.type_err.lock().unwrap() = Some("sessione chiusa".into());
    let refused = Err(AnswerError::Terminal("sessione chiusa".into()));
    assert_eq!(answer_question(&st, &h, &question("q-1-1"), "sì"), refused);
    *h.type_err.lock().unwrap() = None;
    assert!(answer_question(&st, &h, &question("q-1-1"), "sì").is_ok(), "si puo' riprovare");
}
