use super::*;
use crate::project::model::{MilestoneState, ProjectEventKind};
use serde_json::{json, Value};

const NOW: i64 = 1_800_000_000_000;

fn proposal(id: &str, operations: Value) -> NewProposal {
    NewProposal {
        id: id.to_string(),
        author: ProjectAuthor::Pm,
        source_tab: None,
        reason: "Piano del trimestre".to_string(),
        operations: serde_json::from_value(operations).unwrap(),
    }
}

fn goal(id: &str, milestone: Option<&str>) -> Value {
    json!([{"op": "create_goal", "id": id, "title": "Obiettivo", "milestone": milestone}])
}

fn submitted(proposals: &[(&str, Value)]) -> Project {
    let mut project = Project::default();
    for (id, operations) in proposals {
        project.submit_proposal(proposal(id, operations.clone()), None, &TaskLinks::default(), NOW).unwrap();
    }
    project
}

fn ids(project: &Project) -> Vec<&str> {
    project.proposals.iter().map(|p| p.id.as_str()).collect()
}

#[test]
fn a_valid_proposal_waits_without_changing_the_project() {
    let project = submitted(&[("pp-1", goal("g1", None))]);
    let p = &project.proposals[0];
    assert_eq!(
        (p.id.as_str(), p.reason.as_str(), p.created_at, &p.author),
        ("pp-1", "Piano del trimestre", NOW, &ProjectAuthor::Pm)
    );
    assert!(project.goals.is_empty() && project.history.is_empty());
    assert_eq!(project.updated_at, NOW);
}

#[test]
fn an_invalid_proposal_is_not_stored() {
    let mut project = Project::default();
    let e = project
        .submit_proposal(proposal("pp-1", goal("g1", Some("nope"))), None, &TaskLinks::default(), NOW)
        .unwrap_err();
    assert_eq!(e.message_en(), "operations[0]: milestone not found: nope");
    let mut without_reason = proposal("pp-1", goal("g1", None));
    without_reason.reason = " ".to_string();
    assert_eq!(
        project.submit_proposal(without_reason, None, &TaskLinks::default(), NOW).unwrap_err().message_en(),
        "reason is missing"
    );
    assert_eq!(project, Project::default());
}

#[test]
fn approving_applies_the_operations_and_records_who_did_what() {
    let mut project = submitted(&[("pp-1", goal("g1", None))]);
    project.approve_proposal("pp-1", &TaskLinks::default(), NOW + 5).unwrap();
    assert!(project.proposals.is_empty());
    assert_eq!(project.goals[0].id, "g1");
    let kinds: Vec<ProjectEventKind> = project.history.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [ProjectEventKind::GoalCreated, ProjectEventKind::ProposalApproved]);
    assert_eq!(project.history[0].author, ProjectAuthor::Pm);
    let approved = &project.history[1];
    assert_eq!(
        (&approved.author, approved.text.as_str(), approved.at),
        (&ProjectAuthor::User, "Piano del trimestre", NOW + 5)
    );
    assert_eq!(project.updated_at, NOW + 5);
}

#[test]
fn approval_revalidates_on_the_current_state() {
    // Due proposte valide da sole che creano lo stesso obiettivo.
    let mut project = submitted(&[("pp-1", goal("g1", None)), ("pp-2", goal("g1", None))]);
    project.approve_proposal("pp-1", &TaskLinks::default(), NOW).unwrap();
    let before = project.clone();
    let e = project.approve_proposal("pp-2", &TaskLinks::default(), NOW).unwrap_err();
    assert_eq!(e.message_en(), "operations[0]: id already in use: g1");
    assert_eq!(project, before);
    assert_eq!(ids(&project), ["pp-2"]);
}

#[test]
fn approval_refuses_a_proposal_that_a_frozen_milestone_now_forbids() {
    let mut project = submitted(&[("pp-1", json!([{"op": "create_milestone", "id": "m1", "title": "Beta"}]))]);
    project.approve_proposal("pp-1", &TaskLinks::default(), NOW).unwrap();
    project.submit_proposal(proposal("pp-2", goal("g1", Some("m1"))), None, &TaskLinks::default(), NOW).unwrap();
    project
        .submit_proposal(
            proposal("pp-3", json!([{"op": "set_milestone_state", "id": "m1", "state": "frozen"}])),
            None,
            &TaskLinks::default(),
            NOW,
        )
        .unwrap();
    project.approve_proposal("pp-3", &TaskLinks::default(), NOW).unwrap();
    assert_eq!(project.milestones[0].state, MilestoneState::Frozen);
    let e = project.approve_proposal("pp-2", &TaskLinks::default(), NOW).unwrap_err();
    assert_eq!(e.code(), ErrorCode::ProjectMilestoneFrozen);
    assert!(project.goals.is_empty());
}

#[test]
fn discarding_changes_only_the_history() {
    let mut project = submitted(&[("pp-1", goal("g1", None))]);
    project.discard_proposal("pp-1", NOW + 1).unwrap();
    assert!(project.proposals.is_empty() && project.goals.is_empty());
    let event = &project.history[0];
    assert_eq!((event.kind, &event.author), (ProjectEventKind::ProposalDiscarded, &ProjectAuthor::User));
    let approved = project.approve_proposal("pp-1", &TaskLinks::default(), NOW).unwrap_err();
    let discarded = project.discard_proposal("pp-1", NOW).unwrap_err();
    for e in [approved, discarded] {
        assert_eq!(e.code(), ErrorCode::ProjectProposalNotFound);
    }
}

#[test]
fn a_pending_proposal_can_be_replaced_in_place() {
    let mut project = submitted(&[("pp-1", goal("g1", None)), ("pp-2", goal("g2", None))]);
    project.submit_proposal(proposal("pp-3", goal("g9", None)), Some("pp-1"), &TaskLinks::default(), NOW + 1).unwrap();
    assert_eq!(ids(&project), ["pp-3", "pp-2"]);
    assert_eq!(project.proposals[0].created_at, NOW + 1);
    // La sostituta si valida come una nuova: se non passa resta la vecchia.
    let e = project
        .submit_proposal(proposal("pp-4", goal("g9", Some("nope"))), Some("pp-3"), &TaskLinks::default(), NOW)
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::ProjectMilestoneNotFound);
    let e = project
        .submit_proposal(proposal("pp-4", goal("g9", None)), Some("nope"), &TaskLinks::default(), NOW)
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::ProjectProposalNotFound);
    // Puo' tenere lo stesso id, ma non prendere quello di un'altra.
    project.submit_proposal(proposal("pp-3", goal("g8", None)), Some("pp-3"), &TaskLinks::default(), NOW).unwrap();
    let e = project
        .submit_proposal(proposal("pp-2", goal("g8", None)), Some("pp-3"), &TaskLinks::default(), NOW)
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::ProjectIdDuplicate);
    assert_eq!(ids(&project), ["pp-3", "pp-2"]);
}

#[test]
fn pending_proposals_are_bounded_but_a_replacement_still_fits() {
    let mut project = Project::default();
    for i in 0..PROPOSALS_MAX {
        project
            .submit_proposal(proposal(&format!("pp-{i}"), goal("g1", None)), None, &TaskLinks::default(), NOW)
            .unwrap();
    }
    let e = project.submit_proposal(proposal("pp-x", goal("g1", None)), None, &TaskLinks::default(), NOW).unwrap_err();
    assert_eq!(e.code(), ErrorCode::ProjectProposalsTooMany);
    project.submit_proposal(proposal("pp-x", goal("g2", None)), Some("pp-0"), &TaskLinks::default(), NOW).unwrap();
    assert_eq!(project.proposals.len(), PROPOSALS_MAX);
}

#[test]
fn approval_refuses_to_remove_a_goal_that_tasks_now_link() {
    use crate::board::TaskStatus;
    use crate::project::links::tests::linked;
    let mut project = submitted(&[("pp-1", goal("g1", None))]);
    project.approve_proposal("pp-1", &TaskLinks::default(), NOW).unwrap();
    project
        .submit_proposal(proposal("pp-2", json!([{"op": "remove_goal", "id": "g1"}])), None, &TaskLinks::default(), NOW)
        .unwrap();
    // Nel frattempo un task si e' collegato all'obiettivo: la rimozione non passa piu'.
    let links = TaskLinks::new([linked("t1", "g1", TaskStatus::Queued)]);
    let e = project.approve_proposal("pp-2", &links, NOW).unwrap_err();
    assert_eq!(e.code(), ErrorCode::ProjectGoalReferenced);
    assert_eq!((ids(&project), project.goals.len()), (vec!["pp-2"], 1));
}

#[test]
fn a_request_is_submitted_with_its_links_and_replacement() {
    use crate::board::TaskStatus;
    use crate::project::links::tests::linked;
    let mut project = submitted(&[("pp-1", goal("g1", None))]);
    project.approve_proposal("pp-1", &TaskLinks::default(), NOW).unwrap();
    project.submit_proposal(proposal("pp-2", goal("g2", None)), None, &TaskLinks::default(), NOW).unwrap();
    let request = |replaces: Option<&str>, links: TaskLinks| ProposalRequest {
        author: ProjectAuthor::Task { id: "t9".into() },
        source_tab: Some("session-9".into()),
        reason: "Pulizia".into(),
        operations: serde_json::from_value(json!([{"op": "remove_goal", "id": "g1"}])).unwrap(),
        replaces: replaces.map(str::to_string),
        links,
    };
    let linked_goal = TaskLinks::new([linked("t1", "g1", TaskStatus::Done)]);
    let e = request(Some("pp-2"), linked_goal).submit_to(&mut project, "pp-3".into(), NOW).unwrap_err();
    assert_eq!(e.message_en(), "operations[0]: goal g1 is still referenced by tasks, backlog items or decisions: set its state to dropped instead");
    assert_eq!(ids(&project), ["pp-2"]);
    request(Some("pp-2"), TaskLinks::default()).submit_to(&mut project, "pp-3".into(), NOW + 1).unwrap();
    assert_eq!(ids(&project), ["pp-3"]);
    assert_eq!(project.proposals[0].author, ProjectAuthor::Task { id: "t9".into() });
    assert_eq!(project.proposals[0].source_tab.as_deref(), Some("session-9"));
    project.discard_proposal("pp-3", NOW + 2).unwrap();
    assert_eq!(project.proposal_history[0].source_tab, "session-9");
    assert_eq!(project.proposal_history[0].decision, ProposalDecision::Discarded);
}
