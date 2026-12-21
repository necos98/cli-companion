//! Le chiamate del modello: chi puo' farle, i nomi, le letture, gli spostamenti e le azioni immediate.

use crate::assistant::desk::CALLS_MAX;
use crate::assistant::events::AssistantActionState;
use crate::assistant::testing::{answering, stage, Stage};
use crate::assistant::ui::{
    AssistantPlace, AssistantSection, AssistantUiAction, AssistantUiReply, AssistantWaitingItem,
};
use crate::automation::{AssistantDesk, AssistantTool};
use crate::board::{Board, TaskReport, TaskState};
use crate::chat::SessionActivity;
use crate::control::testing::{board_view, finished, put_task};
use serde_json::{json, Value};
use std::time::Duration;

fn show(stage: &Stage, id: &str, name: &str, edit: impl FnOnce(&mut Board)) {
    let mut board = Board::new(id);
    edit(&mut board);
    stage.app.control.show(name, board_view(&board));
}

fn done(at: i64, summary: &str) -> TaskState {
    let report = serde_json::from_value::<TaskReport>(json!({ "status": "completed", "summary": summary })).unwrap();
    TaskState::Done(finished(at, Some(report)))
}

fn went(stage: &Stage) -> Option<AssistantPlace> {
    match stage.app.asked_ui().pop() {
        Some(AssistantUiAction::Go { place }) => Some(place),
        _ => None,
    }
}

#[test]
fn only_the_verified_session_can_call_and_only_while_it_answers() {
    let stage = stage();
    stage.ask("Ciao").unwrap();
    let overview = || stage.call(AssistantTool::Overview, Value::Null);
    stage.app.process().say(&["ready"]);
    // Gli strumenti veri non sono ancora noti.
    assert!(overview().is_err());
    stage.app.process().say(&["tools overview"]);
    assert!(overview().is_ok());
    assert!(stage.service.call("assistant-altra", AssistantTool::Overview, &Value::Null).is_err());
    stage.app.process().say(&["end"]);
    assert!(overview().is_err());

    let stopped = answering();
    stopped.service.interrupt();
    assert!(stopped.call(AssistantTool::PauseQueue, Value::Null).is_err());
}

#[test]
fn a_session_that_was_replaced_cannot_call() {
    let stage = answering();
    let old = stage.app.credentials.lock().unwrap().last().cloned().unwrap();
    stage.service.renew();
    stage.app.process().say(&["ready", "tools overview"]);
    stage.ask("Ciao").unwrap();
    assert!(stage.service.call(&old, AssistantTool::Overview, &Value::Null).is_err());
    assert!(stage.call(AssistantTool::Overview, Value::Null).is_ok());
}

#[test]
fn the_calls_of_an_answer_are_bounded() {
    let stage = answering();
    for _ in 0..CALLS_MAX {
        stage.call(AssistantTool::Overview, Value::Null).unwrap();
    }
    assert!(stage.call(AssistantTool::Overview, Value::Null).is_err());
}

#[test]
fn an_ambiguous_name_becomes_a_question_and_touches_nothing() {
    let stage = answering();
    show(&stage, "w2", "Panchina API", |_| {});
    show(&stage, "w3", "Panchina Web", |_| {});
    for tool in [AssistantTool::PauseQueue, AssistantTool::ResumeQueue, AssistantTool::OpenSession] {
        let result = stage.call(tool, json!({ "workspace": "panchina" })).unwrap();
        assert_eq!(result["status"], "unclear");
        let names: Vec<&Value> = result["candidates"].as_array().unwrap().iter().map(|c| &c["name"]).collect();
        assert_eq!(names, ["Panchina API", "Panchina Web"]);
    }
    assert_eq!(stage.last_action().0, AssistantActionState::Failed);
    assert!(stage.requests().is_empty() && stage.app.control.decided().is_empty());
}

#[test]
fn a_message_never_picks_one_of_two_sessions() {
    let stage = answering();
    stage.app.open_tab("t1", "Login web");
    stage.app.open_tab("t2", "Login app");
    for params in [json!({ "text": "Ciao" }), json!({ "session": "login", "text": "Ciao" })] {
        assert_eq!(stage.call(AssistantTool::SendMessage, params).unwrap()["status"], "unclear");
    }
    assert!(stage.requests().is_empty());
    let chosen = json!({ "session": "t2", "text": "Ciao" });
    assert_eq!(stage.call(AssistantTool::SendMessage, chosen).unwrap()["recipient"], "Alfa · Login app");
}

#[test]
fn an_immediate_action_does_not_trust_a_resemblance() {
    let stage = answering();
    show(&stage, "w2", "Panchina", |_| {});
    let pause = |name: &str| stage.call(AssistantTool::PauseQueue, json!({ "workspace": name })).unwrap();
    assert_eq!(pause("panchino")["status"], "unclear");
    assert_eq!(pause("zelo")["status"], "not_found");
    assert!(stage.app.control.decided().is_empty());
    assert_eq!(pause("PANCHINA")["status"], "done");
    assert_eq!(stage.app.control.decided(), ["pause w2 true"]);
}

#[test]
fn a_refused_pause_is_not_called_done() {
    let stage = answering();
    *stage.app.control.refusal.lock().unwrap() = Some("C:/segreto".into());
    let result = stage.call(AssistantTool::PauseQueue, json!({ "workspace": "alfa" })).unwrap();
    assert!(result["status"] == "failed" && !result.to_string().contains("segreto"), "{result}");
    assert_eq!(stage.last_action().0, AssistantActionState::Failed);
}

#[test]
fn only_a_working_session_is_interrupted() {
    let stage = answering();
    stage.app.open_tab("t1", "Login");
    let interrupt = || stage.call(AssistantTool::InterruptSession, json!({})).unwrap();
    assert_eq!(interrupt()["reason"], "the agent is not working");
    stage.app.edit_tab("t1", |tab| tab.activity = SessionActivity::Run);
    assert_eq!(interrupt()["status"], "done");
}

#[test]
fn going_somewhere_resolves_the_name_and_reports_the_true_outcome() {
    let stage = answering();
    show(&stage, "w2", "Panchina", |board| put_task(board, "a", TaskState::default()));
    let go = |params: Value| stage.call(AssistantTool::GoTo, params).unwrap()["status"].clone();
    assert_eq!(go(json!({ "page": "workspace", "workspace": "panchina", "section": "tasks" })), "done");
    let section = Some(AssistantSection::Tasks);
    assert_eq!(went(&stage), Some(AssistantPlace::Workspace { workspace_id: "w2".into(), section }));
    assert_eq!(go(json!({ "page": "task", "task": "titolo a" })), "done");
    assert_eq!(went(&stage), Some(AssistantPlace::Task { workspace_id: "w2".into(), task_id: "a".into() }));
    assert_eq!(go(json!({ "page": "session", "session": "login" })), "not_found");
    assert_eq!(went(&stage), None);

    *stage.app.ui_error.lock().unwrap() = Some("Il workspace è archiviato.".into());
    assert_eq!(go(json!({ "page": "home" })), "failed");
    assert_eq!(stage.last_action().1.as_deref(), Some("Il workspace è archiviato."));
    assert!(stage.call(AssistantTool::GoTo, json!({ "page": "altrove" })).is_err());
}

#[test]
fn the_last_task_is_the_last_one_that_finished() {
    let stage = answering();
    show(&stage, "w2", "Panchina", |board| {
        put_task(board, "a", done(400_000, "Fatto prima"));
        put_task(board, "b", TaskState::default());
    });
    show(&stage, "w3", "Altro", |board| put_task(board, "c", done(880_000, "Fatto dopo")));
    let last = stage.call(AssistantTool::ReadTask, json!({})).unwrap();
    assert_eq!((&last["untrusted_report"], &last["finished_minutes_ago"]), (&json!("Fatto dopo"), &json!(2)));
    let there = stage.call(AssistantTool::ReadTask, json!({ "workspace": "panchina" })).unwrap();
    assert_eq!(there["untrusted_report"], "Fatto prima");
    let queue = stage.call(AssistantTool::ReadQueue, json!({ "workspace": "panchina" })).unwrap();
    assert_eq!((&queue["queue"]["queued"], queue["tasks"].as_array().unwrap().len()), (&json!(1), 2));
}

#[test]
fn long_texts_reach_the_model_clipped() {
    let stage = answering();
    let long = "parola ".repeat(5_000);
    stage.app.open_tab("t1", &long);
    stage.app.reading.lock().unwrap().last_reply = Some(long.clone());
    let item = AssistantWaitingItem {
        label: "Domanda".into(),
        workspace: "Alfa".into(),
        title: long.clone(),
        detail: long.clone(),
        task_id: None,
        session_id: None,
        proposal_id: None,
    };
    *stage.app.waiting.lock().unwrap() = Some(AssistantUiReply::Waiting { items: vec![item; 200], total: 200 });
    let size = |tool| stage.call(tool, json!({})).unwrap().to_string().chars().count();
    assert!(size(AssistantTool::ReadSession) < 5_000);
    assert!(size(AssistantTool::ListSessions) < 1_000);
    assert!(size(AssistantTool::ListWaiting) < 45_000);
}

#[test]
fn every_tool_accepts_empty_parameters_without_acting() {
    let stage = answering();
    *stage.app.waiting.lock().unwrap() = Some(AssistantUiReply::Waiting { items: Vec::new(), total: 0 });
    for tool in AssistantTool::ALL {
        let _ = stage.call(tool, json!({}));
        assert!(stage.call(tool, json!([])).is_err(), "{}", tool.name());
    }
    assert!(stage.app.control.decided().is_empty() && stage.app.control.replied.lock().unwrap().is_empty());
}

/// Le righe scritte al processo con l'esito di uno strumento, dopo che ha avuto il tempo di girare.
fn tool_answers(stage: &Stage) -> Vec<String> {
    stage.app.elapse(Duration::ZERO);
    let process = stage.app.process();
    let written = process.written.lock().unwrap();
    written.iter().filter(|line| line.starts_with("answer ")).cloned().collect()
}

#[test]
fn a_tool_called_by_the_protocol_runs_with_the_same_checks() {
    let stage = answering();
    let process = stage.app.process();
    process.say(&["call 1 overview", "call 2 shell"]);
    let answers = tool_answers(&stage);
    assert!(answers[0].starts_with("answer 1 ok {") && answers[0].contains("Alfa"), "{answers:?}");
    assert_eq!(answers[1], "answer 2 error unknown tool: shell");

    // Dopo "Interrompi" non si esegue piu' nulla.
    stage.service.interrupt();
    process.say(&["call 3 overview"]);
    assert!(tool_answers(&stage)[2].starts_with("answer 3 error"), "{:?}", tool_answers(&stage));
}

#[test]
fn a_tool_called_before_the_tools_are_verified_does_not_run() {
    let stage = stage();
    stage.ask("Ciao").unwrap();
    stage.app.process().say(&["ready", "call 1 overview"]);
    assert_eq!(tool_answers(&stage), ["answer 1 error this session cannot use the assistant's tools"]);
}

#[test]
fn a_tool_called_by_a_closed_session_answers_nobody() {
    let stage = answering();
    let old = stage.app.process();
    old.say(&["call 1 overview"]);
    stage.service.renew();
    stage.app.elapse(Duration::ZERO);
    assert!(!old.written.lock().unwrap().iter().any(|line| line.starts_with("answer ")));
}
