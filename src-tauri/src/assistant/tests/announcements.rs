//! Le proposte annunciate dall'app: la richiesta si apre senza il modello, e cade se qualcuno
//! decide la proposta altrove.

use super::proposals::{decide, proposal, show, shown, SPEC};
use super::requests::{settled, show_board};
use crate::assistant::events::{AssistantItem, AssistantPhase, AssistantRequestState as Settled};
use crate::assistant::requests::OPEN_MAX;
use crate::assistant::testing::{answering, stage, Stage};
use crate::automation::AssistantTool;
use crate::board::{Board, Proposal};
use crate::control::testing::{board_view, SESSIONS_WORKSPACE};
use serde_json::json;
use std::sync::atomic::Ordering;

fn waiting(stage: &Stage, ids: &[&str]) {
    let proposals: Vec<Proposal> = ids.iter().map(|id| proposal(id, &[("Esportazione", SPEC)])).collect();
    show(stage, &proposals);
}

fn announce(stage: &Stage, id: &str) {
    stage.service.announce_proposal(SESSIONS_WORKSPACE, id).unwrap();
}

/// Nessuna domanda in corso, e la proposta `p1` appena annunciata.
fn announced() -> (Stage, String) {
    let stage = stage();
    waiting(&stage, &["p1"]);
    announce(&stage, "p1");
    let id = stage.requests()[0].0.clone();
    (stage, id)
}

/// Nella coda restano le proposte `ids`: l'automazione lo dice a chi la osserva.
fn board_changed(stage: &Stage, ids: &[&str]) {
    waiting(stage, ids);
    let mut board = Board::new(SESSIONS_WORKSPACE);
    board.proposals.extend(ids.iter().map(|id| proposal(id, &[("Esportazione", SPEC)])));
    stage.service.board_changed(&board_view(&board));
}

fn states(stage: &Stage) -> Vec<Settled> {
    stage.requests().into_iter().map(|request| request.1).collect()
}

#[test]
fn an_announcement_opens_the_request_without_the_model_and_runs_nothing() {
    let (stage, id) = announced();
    let view = stage.service.view();
    let [AssistantItem::Request { request, announced: true, .. }] = view.items.as_slice() else {
        panic!("{:?}", view.items)
    };
    assert_eq!((request.title.as_str(), request.recipient.as_str()), ("Accettare la proposta", "Alfa"));
    assert_eq!(request.proposed_tasks.as_ref().unwrap()[0].title, "Esportazione");
    assert_eq!((view.phase, stage.app.spawned()), (AssistantPhase::Idle, 0));
    assert!(stage.app.control.decided().is_empty());

    stage.service.confirm(&id).unwrap();
    assert_eq!(stage.app.control.decided(), ["proposal ws-1/p1 accept=true standby=false"]);
    assert_eq!(settled(&stage), Settled::Done);
}

#[test]
fn the_command_returns_the_conversation_with_the_request() {
    let stage = stage();
    waiting(&stage, &["p1"]);
    let view = stage.service.announce_proposal(SESSIONS_WORKSPACE, "p1").unwrap();
    assert_eq!(view, stage.service.view());
    assert_eq!(view.items.len(), 1);
}

#[test]
fn cancelling_leaves_the_proposal_to_decide() {
    let (stage, id) = announced();
    stage.service.cancel(&id).unwrap();
    assert_eq!(settled(&stage), Settled::Cancelled);
    assert!(stage.app.control.decided().is_empty());
    assert!(stage.service.confirm(&id).is_err());
}

#[test]
fn a_proposal_already_decided_or_unknown_is_not_announced() {
    let stage = stage();
    waiting(&stage, &["p1"]);
    for (workspace, id) in [(SESSIONS_WORKSPACE, "p2"), ("archiviato", "p1"), ("", "")] {
        let view = stage.service.announce_proposal(workspace, id).unwrap();
        assert!(view.items.is_empty(), "{workspace}/{id}");
    }
}

#[test]
fn without_the_consent_nothing_is_announced() {
    let stage = stage();
    waiting(&stage, &["p1"]);
    stage.app.enabled.store(false, Ordering::SeqCst);
    assert!(stage.service.announce_proposal(SESSIONS_WORKSPACE, "p1").is_err());
    assert!(stage.requests().is_empty());

    let (revoked, id) = announced();
    revoked.service.enable(false).unwrap();
    assert!(revoked.requests().is_empty());
    assert!(revoked.service.confirm(&id).is_err());
}

#[test]
fn while_the_app_closes_nothing_is_announced() {
    let stage = stage();
    waiting(&stage, &["p1"]);
    stage.service.close();
    assert!(stage.service.announce_proposal(SESSIONS_WORKSPACE, "p1").is_err());
    assert!(stage.requests().is_empty());
}

#[test]
fn an_announcement_never_replaces_the_choice_of_the_user() {
    let stage = answering();
    waiting(&stage, &["p1"]);
    decide(&stage, "discard");
    announce(&stage, "p1");
    assert_eq!(states(&stage), [Settled::Open]);
    assert_eq!(shown(&stage).title, "Scartare la proposta");
}

#[test]
fn a_choice_after_the_announcement_replaces_it() {
    for (decision, expected) in [
        ("discard", "proposal ws-1/p1 accept=false standby=false"),
        ("accept_standby", "proposal ws-1/p1 accept=true standby=true"),
    ] {
        let stage = answering();
        waiting(&stage, &["p1"]);
        announce(&stage, "p1");
        decide(&stage, decision);
        assert_eq!(states(&stage), [Settled::Cancelled, Settled::Open]);
        let requests = stage.requests();
        assert!(stage.service.confirm(&requests[0].0).is_err());
        stage.service.confirm(&requests[1].0).unwrap();
        assert_eq!(stage.app.control.decided(), [expected]);
    }
}

#[test]
fn a_proposal_decided_elsewhere_closes_its_announcement() {
    let (stage, id) = announced();
    board_changed(&stage, &["p1", "p2"]);
    assert_eq!(settled(&stage), Settled::Open, "è ancora da decidere");

    stage.service.board_changed(&board_view(&Board::new("altro")));
    assert_eq!(settled(&stage), Settled::Open, "un altro workspace");

    board_changed(&stage, &["p2"]);
    let (_, state, outcome) = stage.requests().remove(0);
    assert_eq!((state, outcome.as_deref()), (Settled::Outdated, Some("La proposta è già stata decisa.")));
    assert!(stage.service.confirm(&id).is_err());
    assert!(stage.app.control.decided().is_empty());
}

#[test]
fn a_request_of_the_model_stays_until_the_user_decides_it() {
    let stage = answering();
    waiting(&stage, &["p1"]);
    decide(&stage, "accept");
    board_changed(&stage, &[]);
    assert_eq!(settled(&stage), Settled::Open);
    stage.service.confirm(&stage.requests()[0].0).unwrap();
    assert_eq!(settled(&stage), Settled::Outdated);
}

#[test]
fn too_many_open_requests_leave_no_room_for_an_announcement() {
    let stage = answering();
    stage.app.open_tab("t1", "Login");
    for n in 0..OPEN_MAX {
        stage.call(AssistantTool::SendMessage, json!({ "text": format!("Messaggio {n}") })).unwrap();
    }
    waiting(&stage, &["p1"]);
    assert!(stage.service.announce_proposal(SESSIONS_WORKSPACE, "p1").is_err());
    assert_eq!(stage.requests().len(), OPEN_MAX);
}

#[test]
fn the_next_question_tells_the_model_which_proposal_was_announced() {
    let stage = answering();
    let process = stage.app.process();
    process.say(&["end"]);
    show_board(&stage, |board| {
        board.proposals.extend(["p1", "p2"].map(|id| proposal(id, &[("Esportazione", SPEC)])));
    });
    announce(&stage, "p2");
    assert_eq!(process.questions().len(), 1, "l'annuncio non fa domande");
    stage.ask("Scartala").unwrap();
    let question = process.questions().pop().unwrap();
    assert!(question.contains("Accettare la proposta (Alfa): opened by the app"), "{question}");
    assert!(question.contains("p2") && !question.contains("p1"), "{question}");
}
