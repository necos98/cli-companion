//! Ripristinare un workspace archiviato: quale, cosa legge l'utente, e cosa succede dopo la conferma.

use super::proposals::shown;
use super::requests::settled;
use crate::assistant::events::{AssistantActionState, AssistantOrigin, AssistantRequestState as Settled};
use crate::assistant::testing::{answering, Stage};
use crate::assistant::ui::{AssistantPlace, AssistantUiAction};
use crate::automation::AssistantTool;
use crate::board::{Board, TaskState};
use crate::control::testing::{board_view, finished, put_task};
use crate::control::AppControl;
use serde_json::{json, Value};

const ROME: &str = "Team building Roma";

fn archive(stage: &Stage, id: &str, name: &str, edit: impl FnOnce(&mut Board)) {
    let mut board = Board::new(id);
    edit(&mut board);
    stage.app.archive(name, &board);
}

fn activate(stage: &Stage, id: &str, name: &str) {
    stage.app.control.show(name, board_view(&Board::new(id)));
}

/// L'assistente mentre risponde, con "Team building Roma" (`rome`) archiviato accanto ad "Alfa", attivo.
fn with_rome(edit: impl FnOnce(&mut Board)) -> Stage {
    let stage = answering();
    archive(&stage, "rome", ROME, edit);
    stage
}

fn restore(stage: &Stage, params: Value) -> Value {
    stage.call(AssistantTool::RestoreWorkspace, params).unwrap()
}

/// Come `with_rome`, con la richiesta di ripristinarlo gia' aperta.
fn asked(edit: impl FnOnce(&mut Board)) -> (Stage, String) {
    let stage = with_rome(edit);
    assert_eq!(restore(&stage, json!({ "workspace": "team building roma" }))["status"], "awaiting_confirmation");
    let id = stage.requests()[0].0.clone();
    (stage, id)
}

fn queued(board: &mut Board, count: usize) {
    for n in 0..count {
        put_task(board, &format!("t{n}"), TaskState::default());
    }
}

fn active(stage: &Stage) -> Vec<String> {
    stage.app.boards().into_iter().map(|board| board.name).collect()
}

fn names(rows: &Value) -> Vec<&str> {
    rows.as_array().unwrap().iter().map(|row| row["name"].as_str().unwrap()).collect()
}

#[test]
fn a_workspace_comes_back_only_after_the_confirmation() {
    let (stage, id) = asked(|_| {});
    let request = shown(&stage);
    assert_eq!((request.title.as_str(), request.recipient.as_str()), ("Ripristinare il workspace", ROME));
    assert!(active(&stage) == ["Alfa"] && stage.app.asked_ui().is_empty());

    stage.service.confirm(&id).unwrap();
    assert_eq!(stage.app.asked_ui(), [AssistantUiAction::RestoreWorkspace { workspace_id: "rome".into() }]);
    assert_eq!((settled(&stage), active(&stage)), (Settled::Done, vec!["Alfa".to_string(), ROME.to_string()]));

    // Da qui e' un workspace come gli altri.
    stage.call(AssistantTool::GoTo, json!({ "page": "workspace", "workspace": ROME })).unwrap();
    let place = AssistantPlace::Workspace { workspace_id: "rome".into(), section: None };
    assert_eq!(stage.app.asked_ui(), [AssistantUiAction::Go { place }]);
}

#[test]
fn a_cancelled_request_leaves_it_archived() {
    let (stage, id) = asked(|_| {});
    stage.service.cancel(&id).unwrap();
    assert!(stage.service.confirm(&id).is_err());
    assert!(active(&stage) == ["Alfa"] && stage.app.asked_ui().is_empty());
}

#[test]
fn the_request_says_what_the_queue_will_do() {
    let content = |edit: fn(&mut Board)| shown(&asked(edit).0).content.unwrap();
    assert_eq!(content(|_| {}), "Nessun task in coda.");
    let only_done = |board: &mut Board| put_task(board, "fatto", TaskState::Done(finished(0, None)));
    assert_eq!(content(only_done), "Nessun task in coda.");
    assert_eq!(content(|board| queued(board, 1)), "Un task in coda può ripartire.");
    assert_eq!(content(|board| queued(board, 3)), "3 task in coda possono ripartire.");
    let paused = content(|board| {
        board.paused = true;
        queued(board, 3);
    });
    assert_eq!(paused, "La coda è in pausa e non riparte da sola.");
}

#[test]
fn a_name_that_is_not_clear_opens_no_request() {
    let stage = with_rome(|_| {});
    archive(&stage, "milan", "Team building Milano", |_| {});
    for params in [json!({ "workspace": "team building" }), json!({})] {
        let unclear = restore(&stage, params);
        assert_eq!(unclear["status"], "unclear");
        assert_eq!(names(&unclear["candidates"]), [ROME, "Team building Milano"]);
    }
    let unknown = restore(&stage, json!({ "workspace": "zelo" }));
    assert_eq!(unknown["status"], "not_found");
    assert_eq!(names(&unknown["existing"]), [ROME, "Team building Milano"]);
    assert!(stage.requests().is_empty());
    assert_eq!(restore(&stage, json!({ "workspace": "milan" }))["recipient"], "Team building Milano");
}

#[test]
fn the_only_archived_workspace_needs_no_name_and_a_misheard_one_is_shown_to_the_user() {
    for params in [json!({}), json!({ "workspace": "tim bilding roma" })] {
        assert_eq!(restore(&with_rome(|_| {}), params)["recipient"], ROME);
    }
}

#[test]
fn an_active_workspace_is_said_to_be_active() {
    let stage = with_rome(|_| {});
    let result = restore(&stage, json!({ "workspace": "alfa" }));
    assert_eq!((&result["status"], &result["reason"]), (&json!("failed"), &json!("already active, not archived")));
    assert_eq!((names(&result["active"]), names(&result["archived"])), (vec!["Alfa"], vec![ROME]));
    let told = Some("Il workspace è già attivo.".to_string());
    assert_eq!(stage.last_action(), (AssistantActionState::Failed, told));
    assert!(stage.requests().is_empty());
}

#[test]
fn the_name_of_an_active_workspace_never_falls_on_an_archived_one_that_resembles_it() {
    let stage = with_rome(|_| {});
    activate(&stage, "team", "Team building");
    assert_eq!(names(&restore(&stage, json!({ "workspace": "team building" }))["active"]), ["Team building"]);
    assert!(stage.requests().is_empty());
    // Fra i due che lo contengono si puo' ripristinare solo l'archiviato.
    assert_eq!(restore(&stage, json!({ "workspace": "building" }))["recipient"], ROME);
}

#[test]
fn without_archived_workspaces_the_user_is_told_so() {
    let stage = answering();
    for params in [json!({}), json!({ "workspace": "zelo" })] {
        let result = restore(&stage, params);
        assert_eq!((&result["status"], &result["existing"]), (&json!("not_found"), &json!([])));
        assert_eq!(stage.last_action().1.as_deref(), Some("Non ci sono workspace archiviati."));
    }
    assert!(stage.requests().is_empty());
}

#[test]
fn a_changed_situation_voids_the_confirmation() {
    type Change = fn(&Stage);
    let changes: [(&str, Change); 6] = [
        ("ripristinato", |s| s.app.unarchive("rome")),
        ("rimosso", |s| s.app.archived.lock().unwrap().clear()),
        ("rinominato", |s| archive(s, "rome", "Team building Torino", |board| queued(board, 1))),
        ("un task in piu'", |s| archive(s, "rome", ROME, |board| queued(board, 2))),
        ("un altro task", |s| archive(s, "rome", ROME, |board| put_task(board, "altro", TaskState::default()))),
        ("in pausa", |s| {
            archive(s, "rome", ROME, |board| {
                board.paused = true;
                queued(board, 1);
            })
        }),
    ];
    for (what, change) in changes {
        let (stage, id) = asked(|board| queued(board, 1));
        change(&stage);
        stage.service.confirm(&id).unwrap();
        assert_eq!(settled(&stage), Settled::Outdated, "{what}");
        assert!(stage.app.asked_ui().is_empty(), "{what}");
    }
}

#[test]
fn a_failed_restore_is_told_to_the_user_and_to_the_model() {
    let (stage, id) = asked(|_| {});
    let why = "Il ripristino non è riuscito.";
    *stage.app.ui_error.lock().unwrap() = Some(why.into());
    stage.service.confirm(&id).unwrap();
    assert_eq!(stage.requests()[0], (id, Settled::Failed, Some(why.to_string())));
    assert_eq!(active(&stage), ["Alfa"]);
    let process = stage.app.process();
    process.say(&["end"]);
    stage.ask("Fatto?").unwrap();
    let question = process.questions().pop().unwrap();
    assert!(question.contains("but it failed: Il ripristino non è riuscito."), "{question}");
}

#[test]
fn the_overview_lists_the_archived_ones_apart() {
    let stage = with_rome(|board| queued(board, 1));
    let overview = stage.call(AssistantTool::Overview, json!({})).unwrap();
    assert_eq!((names(&overview["workspaces"]), &overview["total"]), (vec!["Alfa"], &json!(1)));
    assert_eq!(overview["archived"], json!([{ "id": "rome", "name": ROME }]));
    assert_eq!(overview["archived_total"], 1);
}

#[test]
fn the_other_tools_do_not_see_the_archived_ones() {
    use AssistantTool::*;
    let stage = with_rome(|board| {
        board.paused = true;
        queued(board, 1);
    });
    for tool in [ReadQueue, ReadTask, ListSessions, PauseQueue, ResumeQueue, OpenSession] {
        let result = stage.call(tool, json!({ "workspace": ROME })).unwrap();
        assert_eq!(result["status"], "not_found", "{}", tool.name());
    }
    let go = stage.call(GoTo, json!({ "page": "workspace", "workspace": ROME })).unwrap();
    assert_eq!(go["status"], "not_found");
    // Senza un nome la sua coda in pausa non e' quella da riprendere.
    assert_eq!(stage.call(ResumeQueue, json!({})).unwrap()["status"], "not_found");
    assert!(stage.requests().is_empty() && stage.app.asked_ui().is_empty());
}

#[test]
fn a_misheard_archived_name_is_suggested_without_taking_the_place_of_the_active_ones() {
    let stage = answering();
    for n in 0..6 {
        activate(&stage, &format!("a{n}"), &format!("Panchina {n}"));
    }
    archive(&stage, "old", "Panchina", |_| {});
    let process = stage.app.process();
    let suggested = |text: &str, origin| {
        process.say(&["end"]);
        stage.service.ask(text, origin).unwrap();
        process.questions().pop().unwrap()
    };
    let question = suggested("Ripristina panchina", AssistantOrigin::Spoken);
    let archived = r#"{"archived":true,"heard":"panchina","workspace":"Panchina"}"#;
    assert!(question.contains(archived), "{question}");
    assert_eq!(question.matches(r#""workspace":"Panchina "#).count(), 5, "{question}");
    assert!(!suggested("Ripristina panchina", AssistantOrigin::Typed).contains("Panchina"));
}
