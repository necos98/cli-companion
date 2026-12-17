use super::*;
use crate::board::TaskStatus;
use crate::project::apply::{apply_ops, Applied, OPS_MAX};
use crate::project::links::tests::linked;
use crate::project::ops::ProjectOp;
use crate::project::outcomes::{TaskOutcome, TaskResult};
use crate::project::proposals::NewProposal;
use crate::validate::ErrorCode;
use serde_json::{json, Value};

const NOW: i64 = 1_800_000_000_000;

/// Il progetto dopo le operazioni `ops` (proposte dal PM e gia' approvate), a
/// gruppi di `OPS_MAX` come farebbero piu' proposte, con la storia.
fn project_with(ops: Value) -> Project {
    let ops = serde_json::from_value::<Vec<ProjectOp>>(ops).unwrap();
    ops.chunks(OPS_MAX).fold(Project::default(), |project, chunk| {
        let Applied { mut project, events } =
            apply_ops(&project, chunk, &ProjectAuthor::Pm, &TaskLinks::default(), NOW).unwrap();
        project.history.extend(events);
        project
    })
}

/// Roadmap di due milestone, obiettivi dentro e fuori, backlog in ogni stato,
/// una decisione e una proposta in attesa.
fn sample() -> Project {
    let mut project = project_with(json!([
        {"op": "create_milestone", "id": "m1", "title": "Beta", "target_date": "2027-03-31"},
        {"op": "create_milestone", "id": "m2", "title": "GA"},
        {"op": "create_goal", "id": "g1", "title": "Login", "description": "Lungo testo", "milestone": "m1"},
        {"op": "create_goal", "id": "g2", "title": "Export", "milestone": "m1"},
        {"op": "update_goal", "id": "g2", "set": {"state": "done"}},
        {"op": "create_goal", "id": "g3", "title": "Docs"},
        {"op": "create_goal", "id": "g4", "title": "Vecchio"},
        {"op": "update_goal", "id": "g4", "set": {"state": "dropped"}},
        {"op": "set_milestone_state", "id": "m1", "state": "frozen"},
        {"op": "create_backlog_item", "id": "b1", "kind": "bug", "title": "Crash", "body": "Stack", "goal": "g1"},
        {"op": "create_backlog_item", "id": "b2", "kind": "idea", "title": "Tema", "state": "backlog"},
        {"op": "create_backlog_item", "id": "b3", "kind": "debt", "title": "Fatto", "state": "closed"},
        {"op": "create_backlog_item", "id": "b4", "kind": "feature", "title": "Csv"},
        {"op": "add_decision", "id": "d1", "title": "OAuth", "decision": "Usiamo OAuth", "goals": ["g1"]}
    ]));
    let pending = NewProposal {
        id: "pp-1".into(),
        author: ProjectAuthor::Task { id: "t9".into() },
        source_tab: None,
        reason: "Nuovo obiettivo".into(),
        operations: serde_json::from_value(json!([{"op": "create_goal", "id": "g5", "title": "Api"}])).unwrap(),
    };
    project.submit_proposal(pending, None, &TaskLinks::default(), NOW).unwrap();
    // `t0` e' gia' uscito dalla board: lo ricorda solo il suo completamento.
    for (task, goal) in [("t0", "g1"), ("t1", "g1"), ("t3", "g2")] {
        let done = TaskOutcome {
            task_id: task.into(),
            title: format!("Task {task}"),
            goal: Some(goal.into()),
            result: TaskResult::Done,
            summary: format!("Fatto {task}"),
            follow_ups: Vec::new(),
        };
        assert!(project.record_task_outcome(&done, NOW).is_empty());
    }
    project
}

fn links() -> TaskLinks {
    TaskLinks::new([
        linked("t1", "g1", TaskStatus::Done),
        linked("t2", "g1", TaskStatus::Queued),
        linked("t3", "g2", TaskStatus::Done),
        linked("t4", "g3", TaskStatus::Running),
    ])
}

fn snapshot_json(project: &Project, links: &TaskLinks) -> Value {
    serde_json::to_value(snapshot(project, true, links)).unwrap()
}

#[test]
fn the_snapshot_shows_roadmap_progress_open_goals_and_open_backlog() {
    let v = snapshot_json(&sample(), &links());
    assert_eq!(v["enabled"], true);
    assert_eq!(
        v["roadmap"],
        json!([
            {
                "id": "m1", "title": "Beta", "state": "frozen", "target_date": "2027-03-31",
                "tasks": {"done": 3, "total": 4},
                "goals": [
                    {"id": "g1", "title": "Login", "state": "open", "tasks": {"done": 2, "total": 3}},
                    {"id": "g2", "title": "Export", "state": "done", "tasks": {"done": 1, "total": 1}}
                ]
            },
            {"id": "m2", "title": "GA", "state": "draft", "tasks": {"done": 0, "total": 0}, "goals": []}
        ])
    );
    assert_eq!(
        v["goals_without_milestone"],
        json!([{"id": "g3", "title": "Docs", "state": "open", "tasks": {"done": 0, "total": 1}}])
    );
    let backlog: Vec<&str> = v["backlog"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(backlog, ["b1", "b4", "b2"]);
    assert_eq!(v["backlog"][0], json!({"id": "b1", "kind": "bug", "title": "Crash", "state": "inbox", "goal": "g1"}));
    assert!(v.get("backlog_not_shown").is_none());
    assert_eq!(v["decisions"], json!([{"id": "d1", "title": "OAuth", "decision": "Usiamo OAuth"}]));
    assert_eq!(
        v["pending_proposals"],
        json!([{"id": "pp-1", "by": "task:t9", "reason": "Nuovo obiettivo", "operations": 1}])
    );
    let first = &v["history"][0];
    assert_eq!(
        first,
        &json!({"at": NOW, "kind": "milestone_created", "text": "Beta", "by": "pm", "refs": ["milestone:m1"]})
    );
    // Niente descrizioni ne' corpi: stanno nel dettaglio.
    let text = v.to_string();
    assert!(!text.contains("Lungo testo") && !text.contains("Stack"));
}

#[test]
fn the_snapshot_keeps_only_the_latest_decisions_and_events_and_caps_the_backlog() {
    let mut ops: Vec<Value> = (0..SNAPSHOT_DECISIONS + 2)
        .map(|i| json!({"op": "add_decision", "id": format!("d{i}"), "title": "T", "decision": "x".repeat(EXCERPT_MAX + 50)}))
        .collect();
    ops.extend(
        (0..SNAPSHOT_BACKLOG + 5)
            .map(|i| json!({"op": "create_backlog_item", "id": format!("b{i}"), "kind": "idea", "title": "I"})),
    );
    let project = project_with(Value::Array(ops));
    let v = snapshot_json(&project, &TaskLinks::default());
    let decisions = v["decisions"].as_array().unwrap();
    assert_eq!(decisions.len(), SNAPSHOT_DECISIONS);
    assert_eq!((decisions[0]["id"].as_str(), decisions.last().unwrap()["id"].as_str()), (Some("d2"), Some("d11")));
    assert_eq!(decisions[0]["decision"].as_str().unwrap().chars().count(), EXCERPT_MAX + 1);
    let history = v["history"].as_array().unwrap();
    assert_eq!(history.len(), SNAPSHOT_EVENTS);
    let refs = [history[0]["refs"].clone(), history.last().unwrap()["refs"].clone()];
    assert_eq!(refs, [json!(["backlog:b85"]), json!(["backlog:b104"])]);
    assert_eq!(v["backlog"].as_array().unwrap().len(), SNAPSHOT_BACKLOG);
    assert_eq!(v["backlog_not_shown"], 5);
}

#[test]
fn an_empty_project_has_an_empty_snapshot() {
    let v = serde_json::to_value(snapshot(&Project::default(), false, &TaskLinks::default())).unwrap();
    assert_eq!(
        v,
        json!({
            "enabled": false, "roadmap": [], "goals_without_milestone": [], "backlog": [],
            "decisions": [], "history": [], "pending_proposals": []
        })
    );
}

#[test]
fn the_detail_of_a_goal_has_its_tasks_backlog_decisions_and_history() {
    let project = sample();
    let links = links();
    let v = serde_json::to_value(detail(&project, "g1", &links).unwrap()).unwrap();
    assert_eq!(keys(&v), ["goal"]);
    let goal = &v["goal"];
    assert_eq!((goal["title"].as_str(), goal["description"].as_str()), (Some("Login"), Some("Lungo testo")));
    assert_eq!(goal["milestone"], "m1");
    assert_eq!(goal["tasks"], json!({"done": 2, "total": 3}));
    assert_eq!(
        goal["completions"],
        json!([
            {"task_id": "t0", "title": "Task t0", "summary": "Fatto t0", "at": NOW},
            {"task_id": "t1", "title": "Task t1", "summary": "Fatto t1", "at": NOW}
        ])
    );
    assert_eq!(
        goal["linked_tasks"],
        json!([
            {"id": "t1", "title": "Task t1", "status": "done", "goal": "g1"},
            {"id": "t2", "title": "Task t2", "status": "queued", "goal": "g1"}
        ])
    );
    assert_eq!(goal["backlog"][0]["id"], "b1");
    assert_eq!(goal["decisions"][0]["id"], "d1");
    let kinds: Vec<&str> = goal["history"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["goal_created", "task_completed", "task_completed"]);
}

#[test]
fn the_detail_of_a_milestone_collects_the_tasks_of_its_goals() {
    let project = sample();
    let links = links();
    let v = serde_json::to_value(detail(&project, "m1", &links).unwrap()).unwrap();
    let m = &v["milestone"];
    assert_eq!((m["position"].as_u64(), m["state"].as_str()), (Some(1), Some("frozen")));
    assert_eq!(m["tasks"], json!({"done": 3, "total": 4}));
    let tasks: Vec<&str> = m["linked_tasks"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(tasks, ["t1", "t2", "t3"]);
    let kinds: Vec<&str> = m["history"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["milestone_created", "milestone_frozen"]);
}

#[test]
fn an_id_shared_by_several_kinds_returns_each_and_an_unknown_id_is_an_error() {
    let project = project_with(json!([
        {"op": "create_milestone", "id": "auth", "title": "Auth"},
        {"op": "create_goal", "id": "auth", "title": "Login"},
        {"op": "create_backlog_item", "id": "auth", "kind": "bug", "title": "Crash", "body": "Stack"},
        {"op": "add_decision", "id": "auth", "title": "OAuth", "decision": "Si'", "context": "Perche'"}
    ]));
    let links = TaskLinks::default();
    let v = serde_json::to_value(detail(&project, "auth", &links).unwrap()).unwrap();
    assert_eq!(keys(&v), ["backlog_item", "decision", "goal", "milestone"]);
    assert_eq!(v["backlog_item"]["body"], "Stack");
    assert_eq!(v["decision"]["context"], "Perche'");
    assert_eq!(v["decision"]["history"][0]["kind"], "decision_added");
    let e = detail(&project, "nope", &links).unwrap_err();
    assert_eq!(e.code(), ErrorCode::ProjectItemNotFound);
    assert_eq!(e.message_en(), "no milestone, goal, backlog item or decision with id nope");
}

fn keys(v: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    keys
}
