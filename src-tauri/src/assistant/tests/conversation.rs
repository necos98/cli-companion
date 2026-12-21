//! Domande, risposte a pezzi, interruzioni, problemi e vita della sessione.

use crate::agents::testing::{FAKE_FAREWELL, FAKE_INTERRUPT, FAKE_OPENING};
use crate::assistant::events::{AssistantChange, AssistantItem, AssistantOrigin, AssistantPhase, AssistantProblem};
use crate::assistant::port::Installation;
use crate::assistant::testing::{answering, stage, Stage};
use std::sync::atomic::Ordering;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);

fn problems(stage: &Stage) -> Vec<AssistantProblem> {
    let problem = |item| match item {
        AssistantItem::Problem { problem, .. } => Some(problem),
        _ => None,
    };
    stage.items().into_iter().filter_map(problem).collect()
}

#[test]
fn without_consent_nothing_starts() {
    let stage = stage();
    stage.app.enabled.store(false, Ordering::SeqCst);
    stage.service.warm();
    assert!(stage.ask("Ciao").is_err());
    assert!(stage.app.spawned() == 0 && stage.items().is_empty());
}

#[test]
fn a_question_waits_for_the_session_and_the_answer_arrives_in_pieces() {
    let stage = stage();
    stage.ask("  Cosa mi aspetta?  ").unwrap();
    let process = stage.app.process();
    assert!(process.questions().is_empty());
    process.say(&["ready"]);
    assert_eq!(process.questions(), ["<user_message> Cosa mi aspetta? </user_message>"]);
    process.say(&["start", "text Nien", "text te."]);
    assert_eq!((stage.answers(), stage.phase()), (vec!["Niente.".to_string()], AssistantPhase::Thinking));
    process.say(&["end"]);
    assert_eq!(stage.phase(), AssistantPhase::Idle);

    let kinds: Vec<&str> = stage
        .app
        .events
        .lock()
        .unwrap()
        .iter()
        .map(|event| match &event.change {
            AssistantChange::Phase { .. } => "phase",
            AssistantChange::Item { .. } => "item",
            AssistantChange::Text { .. } => "text",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["item", "phase", "item", "text", "text", "item", "phase"]);
}

#[test]
fn a_warm_session_answers_more_questions_without_repeating_them() {
    let stage = stage();
    stage.service.warm();
    assert_eq!(stage.phase(), AssistantPhase::Starting);
    let process = stage.app.process();
    process.say(&["ready"]);
    assert_eq!(stage.phase(), AssistantPhase::Idle);
    stage.ask("Prima").unwrap();
    process.say(&["text Uno", "end"]);
    stage.ask("Seconda").unwrap();
    assert_eq!(stage.app.spawned(), 1);
    assert_eq!(process.questions().last().unwrap(), "<user_message> Seconda </user_message>");
}

#[test]
fn a_spoken_question_reaches_the_model_with_the_names_it_resembles() {
    let stage = stage();
    stage.service.ask("Cosa fa alfaa?", AssistantOrigin::Spoken).unwrap();
    let process = stage.app.process();
    process.say(&["ready"]);
    let question = process.questions().remove(0);
    assert!(question.contains("\"spoken\"") && question.contains("\"workspace\":\"Alfa\""), "{question}");
    // Nella conversazione resta cio' che si e' sentito, senza correzioni.
    assert!(matches!(&stage.items()[0], AssistantItem::User { text, .. } if text == "Cosa fa alfaa?"));
}

#[test]
fn one_question_at_a_time_and_never_empty_or_endless() {
    let stage = answering();
    assert!(stage.ask("Ancora").is_err());
    stage.app.process().say(&["end"]);
    assert!(stage.ask("   ").is_err());
    assert!(stage.ask(&"a".repeat(crate::assistant::service::QUESTION_MAX + 1)).is_err());
    assert_eq!(stage.app.process().questions().len(), 1);
}

#[test]
fn stopping_ignores_what_still_arrives_and_keeps_the_session() {
    let stage = answering();
    let process = stage.app.process();
    process.say(&["start", "text Un"]);
    stage.service.interrupt();
    let written = process.written.lock().unwrap().clone();
    assert_eq!((written.first().unwrap().as_str(), written.last().unwrap().as_str()), (FAKE_OPENING, FAKE_INTERRUPT));
    process.say(&["text o", "start", "text due"]);
    assert_eq!((stage.answers(), stage.phase()), (vec!["Un".to_string()], AssistantPhase::Stopping));
    assert!(matches!(stage.items().last(), Some(AssistantItem::Interrupted { .. })));
    process.say(&["fail"]);
    assert!(problems(&stage).is_empty() && !process.is_killed());
    assert_eq!(stage.phase(), AssistantPhase::Idle);
    // La risposta dopo non la tocca piu' nessuno.
    stage.ask("Altro").unwrap();
    stage.app.elapse(Duration::from_secs(3));
    assert!(!process.is_killed() && stage.phase() == AssistantPhase::Thinking);
}

#[test]
fn an_agent_that_does_not_stop_is_closed() {
    let stage = answering();
    stage.service.interrupt();
    stage.app.elapse(Duration::from_secs(3));
    assert!(stage.app.process().is_killed() && problems(&stage).is_empty());
    assert_eq!(stage.phase(), AssistantPhase::Idle);
}

#[test]
fn stopping_before_the_session_is_ready_drops_the_question() {
    let stage = stage();
    stage.ask("Ciao").unwrap();
    stage.service.interrupt();
    stage.app.process().say(&["ready"]);
    assert!(stage.app.process().questions().is_empty());
    assert_eq!(stage.phase(), AssistantPhase::Idle);
}

#[test]
fn every_trouble_has_its_message_and_retry_asks_again() {
    for (trouble, problem) in [
        ("trouble signed-out", AssistantProblem::SignedOut),
        ("trouble limit", AssistantProblem::LimitReached),
        ("trouble service", AssistantProblem::ServiceUnavailable),
        ("trouble tools", AssistantProblem::Tools),
        ("tools overview bash", AssistantProblem::Tools),
    ] {
        let stage = answering();
        let process = stage.app.process();
        process.say(&[trouble, "text dopo", "fail"]);
        assert_eq!(problems(&stage), [problem], "{trouble}");
        assert!(process.is_killed() && stage.answers().is_empty() && stage.phase() == AssistantPhase::Idle);
        stage.service.retry().unwrap();
        stage.app.process().say(&["ready"]);
        assert_eq!(stage.app.process().questions(), ["<user_message> Ciao </user_message>"]);
        assert!(problems(&stage).is_empty() && stage.items().len() == 1);
    }
}

#[test]
fn a_failed_answer_is_told_and_can_be_retried_in_the_same_session() {
    let stage = answering();
    stage.app.process().say(&["fail"]);
    assert_eq!(problems(&stage), [AssistantProblem::ServiceUnavailable]);
    stage.service.retry().unwrap();
    assert_eq!((stage.app.spawned(), stage.app.process().questions().len()), (1, 2));
}

#[test]
fn a_crash_while_answering_is_told_and_a_new_session_knows_what_was_said() {
    let stage = answering();
    stage.app.process().say(&["text Uno", "end"]);
    stage.ask("Seconda").unwrap();
    stage.app.process().exit("boom");
    assert_eq!(problems(&stage), [AssistantProblem::Stopped]);
    stage.service.retry().unwrap();
    stage.app.process().say(&["ready"]);
    let question = stage.app.process().questions().remove(0);
    assert!(question.contains("\"user\":\"Ciao\"") && question.contains("\"assistant\":\"Uno\""), "{question}");
    assert!(question.ends_with("<user_message> Seconda </user_message>"), "{question}");
}

#[test]
fn a_crash_nobody_waited_for_is_silent_and_the_next_question_restarts() {
    let stage = answering();
    stage.app.process().say(&["end"]);
    stage.app.process().exit("");
    assert!(problems(&stage).is_empty());
    stage.ask("Ancora").unwrap();
    assert_eq!(stage.app.spawned(), 2);
}

#[test]
fn a_session_that_does_not_start_says_what_is_wrong_with_the_agent() {
    for (installation, problem) in [
        (Installation::Suitable, AssistantProblem::Stopped),
        (Installation::Missing, AssistantProblem::NotInstalled),
        (Installation::Outdated, AssistantProblem::Outdated),
    ] {
        let stage = stage();
        *stage.app.installation.lock().unwrap() = installation;
        stage.app.broken.store(true, Ordering::SeqCst);
        stage.ask("Ciao").unwrap();
        assert_eq!(problems(&stage), [problem]);
        // Riaprire il pannello non ripete il problema.
        stage.service.warm();
        assert_eq!(problems(&stage).len(), 1);
    }
}

#[test]
fn an_agent_without_the_contract_is_told() {
    let stage = stage();
    stage.app.supported.store(false, Ordering::SeqCst);
    assert_eq!(stage.service.view().agent, None);
    stage.ask("Ciao").unwrap();
    assert_eq!(problems(&stage), [AssistantProblem::Unsupported]);
    assert_eq!(stage.app.spawned(), 0);
}

#[test]
fn a_session_or_an_answer_too_slow_is_closed() {
    let slow_start = stage();
    slow_start.ask("Ciao").unwrap();
    slow_start.app.elapse(Duration::from_secs(30));
    let slow_answer = answering();
    slow_answer.app.elapse(5 * MINUTE);
    for stage in [slow_start, slow_answer] {
        assert_eq!(problems(&stage), [AssistantProblem::Stopped]);
        assert!(stage.app.process().is_killed());
    }
}

#[test]
fn an_unused_session_closes_and_every_use_starts_the_wait_again() {
    let stage = answering();
    let process = stage.app.process();
    process.say(&["end"]);
    stage.app.elapse(10 * MINUTE);
    stage.ask("Ancora").unwrap();
    process.say(&["end"]);
    stage.app.elapse(10 * MINUTE);
    assert!(!process.is_killed());
    stage.app.elapse(5 * MINUTE);
    assert!(process.is_killed() && problems(&stage).is_empty());
    assert_eq!(stage.items().len(), 2);
}

#[test]
fn a_new_conversation_forgets_everything_and_starts_another_session() {
    let stage = answering();
    let old = stage.app.process();
    old.say(&["text Uno"]);
    stage.service.renew();
    assert!(old.is_killed() && stage.items().is_empty());
    // Cio' che la vecchia sessione dice ancora non conta.
    old.say(&["text due", "end"]);
    assert!(stage.items().is_empty());
    stage.app.process().say(&["ready"]);
    stage.ask("Da capo").unwrap();
    assert_eq!(stage.app.process().questions(), ["<user_message> Da capo </user_message>"]);
}

#[test]
fn turning_it_off_or_closing_the_app_leaves_no_process() {
    let off = answering();
    off.service.enable(false).unwrap();
    assert!(off.app.process().is_killed() && off.items().is_empty() && !off.service.view().enabled);

    let closed = answering();
    closed.service.close();
    assert!(closed.app.process().is_killed());
    closed.service.warm();
    assert!(closed.ask("Ciao").is_err());
    assert_eq!(closed.app.spawned(), 1);
}

#[test]
fn the_session_gets_the_lines_its_protocol_asks_for() {
    let stage = stage();
    stage.service.warm();
    let process = stage.app.process();
    process.say(&["reply hello"]);
    assert_eq!(*process.written.lock().unwrap(), [FAKE_OPENING, "hello"]);
}

#[test]
fn a_closed_session_can_remove_what_the_agent_saved() {
    let said_goodbye = |stage: &Stage| {
        stage.app.processes.lock().unwrap()[0].written.lock().unwrap().iter().any(|l| l == FAKE_FAREWELL)
    };
    let renewed = answering();
    renewed.service.renew();
    assert!(said_goodbye(&renewed));
    // Chi vede uno strumento di troppo si ferma subito.
    let unsafe_one = answering();
    unsafe_one.app.process().say(&["tools overview shell"]);
    assert!(unsafe_one.app.process().is_killed() && !said_goodbye(&unsafe_one));
    assert_eq!(problems(&unsafe_one), [AssistantProblem::Tools]);
}

#[test]
fn another_agent_gets_its_own_session_and_the_conversation_so_far() {
    let stage = answering();
    let first = stage.app.process();
    first.say(&["text Salve", "end"]);
    *stage.app.agent.lock().unwrap() = "other";
    stage.ask("E poi?").unwrap();
    assert!(first.is_killed() && stage.app.spawned() == 2);
    let second = stage.app.process();
    second.say(&["ready"]);
    let question = second.questions().remove(0);
    assert!(question.contains("Salve") && question.contains("E poi?"), "{question}");
}
