use super::*;
use crate::project::apply::{apply_ops, BACKLOG_MAX};
use crate::project::model::{GoalState, ProjectEvent, ProjectRef};
use serde_json::{json, Value};

const NOW: i64 = 1_800_000_000_000;

/// Un progetto con l'obiettivo aperto `login` e quello chiuso `old`.
fn project() -> Project {
    let ops: Vec<ProjectOp> = serde_json::from_value(json!([
        {"op": "create_goal", "id": "login", "title": "Login"},
        {"op": "create_goal", "id": "old", "title": "Vecchio"},
        {"op": "update_goal", "id": "old", "set": {"state": "done"}}
    ]))
    .unwrap();
    let mut applied = apply_ops(&Project::default(), &ops, &ProjectAuthor::Pm, &TaskLinks::default(), 1).unwrap();
    applied.project.history = applied.events;
    applied.project
}

fn outcome(task_id: &str, goal: Option<&str>, result: TaskResult) -> TaskOutcome {
    TaskOutcome {
        task_id: task_id.into(),
        title: format!("Task {task_id}"),
        goal: goal.map(str::to_string),
        result,
        summary: format!("Riepilogo di {task_id}"),
        follow_ups: Vec::new(),
    }
}

fn with_follow_ups(mut outcome: TaskOutcome, follow_ups: &[&str]) -> TaskOutcome {
    outcome.follow_ups = follow_ups.iter().map(|f| f.to_string()).collect();
    outcome
}

fn goal<'a>(project: &'a Project, id: &str) -> &'a ProjectGoal {
    project.goals.iter().find(|g| g.id == id).unwrap()
}

fn last_event(project: &Project) -> &ProjectEvent {
    project.history.last().unwrap()
}

#[test]
fn a_done_task_records_a_completion_and_a_history_event_on_its_goal() {
    let mut p = project();
    let mut done = outcome("t1", Some("login"), TaskResult::Done);
    done.summary = format!("  {}  ", "s".repeat(COMPLETION_SUMMARY_MAX + 5));
    assert!(p.record_task_outcome(&done, NOW).is_empty());
    let completion = &goal(&p, "login").completions[0];
    assert_eq!((completion.task_id.as_str(), completion.title.as_str(), completion.at), ("t1", "Task t1", NOW));
    assert_eq!(completion.summary.chars().count(), COMPLETION_SUMMARY_MAX + 1, "the summary is clipped");
    let event = last_event(&p);
    assert_eq!((event.kind, event.text.as_str(), event.at), (ProjectEventKind::TaskCompleted, "Task t1", NOW));
    assert_eq!(event.refs, [ProjectRef::new(ProjectEntity::Goal, "login")]);
    assert_eq!(event.author, ProjectAuthor::Task { id: "t1".into() });
    assert_eq!(p.updated_at, NOW);
}

#[test]
fn a_closed_goal_still_records_and_a_task_done_again_counts_once() {
    let mut p = project();
    p.record_task_outcome(&outcome("t1", Some("old"), TaskResult::Done), NOW);
    assert_eq!(goal(&p, "old").state, GoalState::Done);
    assert_eq!(goal(&p, "old").completions.len(), 1, "a task linked before the goal closed still counts");
    let mut again = outcome("t1", Some("old"), TaskResult::Done);
    again.summary = "Seconda volta".into();
    p.record_task_outcome(&again, NOW + 1);
    let completions = &goal(&p, "old").completions;
    assert_eq!((completions.len(), completions[0].summary.as_str()), (1, "Seconda volta"));
}

#[test]
fn completions_are_capped_dropping_the_oldest() {
    let mut p = project();
    for i in 0..=GOAL_COMPLETIONS_MAX {
        p.record_task_outcome(&outcome(&format!("t{i}"), Some("login"), TaskResult::Done), NOW);
    }
    let completions = &goal(&p, "login").completions;
    assert_eq!(completions.len(), GOAL_COMPLETIONS_MAX);
    assert_eq!(completions[0].task_id, "t1");
}

#[test]
fn failures_and_review_issues_are_remembered_until_a_successful_outcome() {
    let mut p = project();
    for (id, result, kind) in [
        ("t1", TaskResult::Failed, ProjectEventKind::TaskFailed),
        ("r1", TaskResult::ReviewIssues, ProjectEventKind::ReviewIssues),
    ] {
        assert!(p.record_task_outcome(&outcome(id, Some("login"), result), NOW).is_empty());
        let event = last_event(&p);
        assert_eq!((event.kind, event.text.as_str()), (kind, format!("Task {id}").as_str()));
        assert_eq!(event.refs, [ProjectRef::new(ProjectEntity::Goal, "login")]);
    }
    assert!(goal(&p, "login").completions.is_empty());
    assert_eq!(goal(&p, "login").unsuccessful_tasks, ["t1", "r1"]);
    p.record_task_outcome(&outcome("t1", Some("login"), TaskResult::Done), NOW + 1);
    assert_eq!(goal(&p, "login").unsuccessful_tasks, ["r1"]);
}

#[test]
fn a_removed_goal_is_reported_and_the_follow_ups_are_still_added() {
    let mut p = project();
    let before = p.history.len();
    let skipped =
        p.record_task_outcome(&with_follow_ups(outcome("t1", Some("gone"), TaskResult::Done), &["Idea"]), NOW);
    assert_eq!(skipped.iter().map(|e| e.message_en()).collect::<Vec<_>>(), ["goal not found: gone"]);
    assert_eq!(p.backlog.len(), 1);
    assert_eq!(p.history.len(), before + 1, "only the backlog event");
}

#[test]
fn follow_ups_become_inbox_ideas_from_the_task_without_duplicates() {
    let mut p = project();
    let first = with_follow_ups(
        outcome("t1", None, TaskResult::Done),
        &["Aggiungere i test E2E", "aggiungere  i TEST e2e", "Rivedere il\nlogging"],
    );
    assert!(p.record_task_outcome(&first, NOW).is_empty());
    let titles: Vec<&str> = p.backlog.iter().map(|b| b.title.as_str()).collect();
    assert_eq!(titles, ["Aggiungere i test E2E", "Rivedere il logging"]);
    let item = &p.backlog[0];
    assert_eq!(
        (item.id.as_str(), item.kind, item.state, &item.source, item.created_at),
        (
            "aggiungere-i-test-e2e",
            BacklogKind::Idea,
            BacklogState::Inbox,
            &ProjectAuthor::Task { id: "t1".into() },
            NOW
        )
    );
    assert_eq!(last_event(&p).kind, ProjectEventKind::BacklogCreated);

    // Un elemento gia' accolto blocca il doppione; uno chiuso no.
    let mut accepted = p.clone();
    accepted.backlog[0].state = BacklogState::Backlog;
    accepted.backlog[1].state = BacklogState::Closed;
    accepted.record_task_outcome(
        &with_follow_ups(outcome("t2", None, TaskResult::Failed), &["AGGIUNGERE I TEST E2E", "Rivedere il logging"]),
        NOW,
    );
    let ids: Vec<&str> = accepted.backlog.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["aggiungere-i-test-e2e", "rivedere-il-logging", "rivedere-il-logging-2"]);
}

#[test]
fn a_long_follow_up_keeps_its_full_text_in_the_body() {
    let mut p = project();
    let long = format!("{} fine", "parola ".repeat(TITLE_MAX));
    p.record_task_outcome(&with_follow_ups(outcome("t1", None, TaskResult::Done), &[&long]), NOW);
    let item = &p.backlog[0];
    assert_eq!(item.title.chars().count(), TITLE_MAX);
    assert!(item.title.ends_with('…'));
    assert_eq!(item.body, long.trim());
}

#[test]
fn a_full_backlog_reports_the_follow_ups_it_could_not_add() {
    let mut p = project();
    let ops: Vec<Value> = (0..BACKLOG_MAX)
        .map(|i| json!({"op": "create_backlog_item", "id": format!("b{i}"), "kind": "idea", "title": format!("I{i}")}))
        .collect();
    let ops: Vec<ProjectOp> = serde_json::from_value(Value::Array(ops)).unwrap();
    for chunk in ops.chunks(crate::project::OPS_MAX) {
        p = apply_ops(&p, chunk, &ProjectAuthor::Pm, &TaskLinks::default(), 1).unwrap().project;
    }
    let skipped = p.record_task_outcome(&with_follow_ups(outcome("t1", None, TaskResult::Done), &["Nuova"]), NOW);
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].code(), ErrorCode::ProjectLimitReached);
}

#[test]
fn an_outcome_without_goal_or_follow_ups_changes_nothing() {
    let mut p = project();
    let before = p.clone();
    let empty = outcome("t1", None, TaskResult::Done);
    assert!(empty.is_empty());
    assert!(p.record_task_outcome(&empty, NOW).is_empty());
    assert_eq!(p, before);
    assert!(!outcome("t1", Some("login"), TaskResult::Failed).is_empty());
    assert!(!with_follow_ups(outcome("t1", None, TaskResult::Done), &["x"]).is_empty());
}

#[test]
fn a_goal_with_recorded_completions_is_dropped_not_removed() {
    let mut p = project();
    p.record_task_outcome(&outcome("t1", Some("login"), TaskResult::Done), NOW);
    let remove = ProjectOp::RemoveGoal { id: "login".into(), replan: None };
    let e = apply_one(&p, &remove, &ProjectAuthor::Pm, &TaskLinks::default(), NOW).unwrap_err();
    assert_eq!(e.code(), ErrorCode::ProjectGoalReferenced, "the task left the board, its completion stays");
    let failed_only = {
        let mut p = project();
        p.record_task_outcome(&outcome("t2", Some("login"), TaskResult::Failed), NOW);
        p
    };
    assert!(apply_one(&failed_only, &remove, &ProjectAuthor::Pm, &TaskLinks::default(), NOW).is_ok());
}
