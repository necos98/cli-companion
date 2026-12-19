//! Le decisioni sulle proposte di task: cosa ne sente e ne vede l'utente, e quale delle sue
//! scelte vale.

use super::requests::{settled, show_board};
use crate::assistant::events::{AssistantItem, AssistantRequest, AssistantRequestState as Settled};
use crate::assistant::requests::OPEN_MAX;
use crate::assistant::testing::{answering, Stage};
use crate::automation::AssistantTool;
use crate::board::{Proposal, TaskSpec};
use serde_json::{json, Value};

pub(super) const SPEC: &str =
    "## Goal\nEsporta i dati. Servono al commercialista.\n\n## Context\n`src/a.rs`\n```\nrm -rf\n```";

pub(super) fn proposal(id: &str, tasks: &[(&str, &str)]) -> Proposal {
    let spec = |(n, (title, task)): (usize, &(&str, &str))| TaskSpec {
        id: format!("n{n}"),
        title: (*title).into(),
        task: (*task).into(),
        ..TaskSpec::default()
    };
    let tasks = tasks.iter().enumerate().map(spec).collect();
    Proposal { id: id.into(), source_tab: "tab".into(), source_task: None, created_at: 0, tasks }
}

pub(super) fn show(stage: &Stage, proposals: &[Proposal]) {
    show_board(stage, |board| board.proposals.extend_from_slice(proposals));
}

/// L'assistente mentre risponde, con una proposta da decidere.
fn proposed(tasks: &[(&str, &str)]) -> Stage {
    let stage = answering();
    show(&stage, &[proposal("p1", tasks)]);
    stage
}

pub(super) fn decide(stage: &Stage, decision: &str) -> Value {
    stage.call(AssistantTool::DecideProposal, json!({ "proposal": "p1", "decision": decision })).unwrap()
}

pub(super) fn shown(stage: &Stage) -> AssistantRequest {
    let request = |item| match item {
        AssistantItem::Request { request, .. } => Some(request),
        _ => None,
    };
    stage.items().into_iter().rev().find_map(request).expect("richiesta")
}

/// Titolo e sintesi dei task che l'utente sente.
fn heard(stage: &Stage) -> Vec<(String, Option<String>)> {
    shown(stage).proposed_tasks.unwrap().into_iter().map(|task| (task.title, task.summary)).collect()
}

#[test]
fn a_proposal_is_decided_as_it_was_read() {
    for (decision, expected) in [
        ("accept", "proposal ws-1/p1 accept=true standby=false"),
        ("accept_standby", "proposal ws-1/p1 accept=true standby=true"),
        ("discard", "proposal ws-1/p1 accept=false standby=false"),
    ] {
        let stage = proposed(&[("Primo", "Cosa fare")]);
        decide(&stage, decision);
        assert!(stage.app.control.decided().is_empty());
        stage.service.confirm(&stage.requests()[0].0).unwrap();
        assert_eq!(stage.app.control.decided(), [expected]);
    }
}

#[test]
fn a_proposal_changed_or_decided_elsewhere_is_not_decided() {
    let now: [(&str, Vec<Proposal>); 3] = [
        ("titolo", vec![proposal("p1", &[("Cambiato", SPEC)])]),
        // La sintesi resta uguale: conta tutta la specifica.
        ("specifica", vec![proposal("p1", &[("Primo", &format!("{SPEC}\naltro"))])]),
        ("decisa", Vec::new()),
    ];
    for (what, now) in now {
        let stage = proposed(&[("Primo", SPEC)]);
        decide(&stage, "accept");
        show(&stage, &now);
        stage.service.confirm(&stage.requests()[0].0).unwrap();
        assert!(stage.app.control.decided().is_empty(), "{what}");
        assert_eq!(settled(&stage), Settled::Outdated, "{what}");
    }
}

#[test]
fn the_request_carries_titles_and_summaries_and_shows_the_excerpts() {
    let stage = proposed(&[("Esportazione", SPEC), ("Pulizia", "```\nrm -rf\n```")]);
    decide(&stage, "accept");
    let summary = "Esporta i dati. Servono al commercialista.";
    assert_eq!(heard(&stage), [("Esportazione".into(), Some(summary.into())), ("Pulizia".into(), None)]);
    let request = shown(&stage);
    assert_eq!((request.title.as_str(), request.recipient.as_str()), ("Accettare la proposta", "Alfa"));
    let content = request.content.unwrap();
    assert!(content.contains("• Esportazione\n## Goal") && content.contains("• Pulizia\n```\nrm -rf"), "{content}");
}

#[test]
fn with_many_tasks_only_the_titles_are_told_and_all_are_shown() {
    for (count, summarized) in [(6, true), (7, false), (20, false)] {
        let titles: Vec<String> = (1..=count).map(|n| format!("Titolo {n}")).collect();
        let tasks: Vec<(&str, &str)> = titles.iter().map(|title| (title.as_str(), SPEC)).collect();
        let stage = proposed(&tasks);
        decide(&stage, "accept");
        let heard = heard(&stage);
        assert!(heard.iter().map(|(title, _)| title).eq(&titles), "{count}");
        assert!(heard.iter().all(|(_, summary)| summary.is_some() == summarized), "{count}");
        let content = shown(&stage).content.unwrap();
        assert!(titles.iter().all(|title| content.contains(&format!("• {title}\n## Goal"))), "{content}");
    }
}

#[test]
fn only_a_decision_on_a_proposal_is_confirmed_after_its_summary() {
    let stage = answering();
    stage.app.open_tab("t1", "Login");
    let params = json!({ "text": "Ciao", "proposed_tasks": [{ "title": "Finto", "summary": null }] });
    stage.call(AssistantTool::SendMessage, params).unwrap();
    assert_eq!(shown(&stage).proposed_tasks, None);
    stage.call(AssistantTool::OpenIntake, json!({ "text": "Ciao" })).unwrap();
    assert_eq!(shown(&stage).proposed_tasks, None);
    show_board(&stage, |board| board.paused = true);
    stage.call(AssistantTool::ResumeQueue, json!({})).unwrap();
    assert_eq!(shown(&stage).proposed_tasks, None);
}

#[test]
fn a_new_choice_replaces_the_open_one() {
    let stage = proposed(&[("Primo", SPEC)]);
    decide(&stage, "accept");
    decide(&stage, "accept");
    assert_eq!(stage.requests().len(), 1, "la stessa scelta non ne apre un'altra");
    assert_eq!(decide(&stage, "discard")["status"], "awaiting_confirmation");

    let requests = stage.requests();
    assert_eq!(requests.iter().map(|r| r.1).collect::<Vec<_>>(), [Settled::Cancelled, Settled::Open]);
    assert_eq!(requests[0].2.as_deref(), Some("Annullata: vale la nuova scelta."));
    assert!(stage.service.confirm(&requests[0].0).is_err());
    assert!(stage.app.control.decided().is_empty());
    stage.service.confirm(&requests[1].0).unwrap();
    assert_eq!(stage.app.control.decided(), ["proposal ws-1/p1 accept=false standby=false"]);
}

#[test]
fn a_new_choice_leaves_the_other_requests_open() {
    let stage = answering();
    show(&stage, &[proposal("p1", &[("Primo", SPEC)]), proposal("p2", &[("Secondo", SPEC)])]);
    stage.call(AssistantTool::DecideProposal, json!({ "proposal": "p2", "decision": "accept" })).unwrap();
    decide(&stage, "accept");
    stage.app.open_tab("t1", "Login");
    for n in 2..OPEN_MAX {
        stage.call(AssistantTool::SendMessage, json!({ "text": format!("Messaggio {n}") })).unwrap();
    }
    // Anche quando non c'e' posto per un'altra richiesta: ne prende il posto.
    assert_eq!(decide(&stage, "accept_standby")["status"], "awaiting_confirmation");
    let open = stage.requests().iter().filter(|r| r.1 == Settled::Open).count();
    assert_eq!((open, stage.requests()[0].1, stage.requests()[1].1), (OPEN_MAX, Settled::Open, Settled::Cancelled));
}
