//! Lettura dell'output JSON di `gh pr list`: parsing, esito dei controlli,
//! decisione di revisione e collegamento al task. Funzioni pure, senza processi.

use super::branches::TASK_BRANCH_PREFIX;
use super::dto::{GitChecks, GitPullRequest, GitPullRequestState, GitReviewDecision};
use chrono::DateTime;
use serde::Deserialize;

/// Campi richiesti a `gh pr list --json`.
pub(super) const GH_JSON_FIELDS: &str = "number,title,state,isDraft,url,headRefName,baseRefName,author,createdAt,\
updatedAt,mergedAt,closedAt,reviewDecision,statusCheckRollup";

/// Un task del workspace che ha consegnato una pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TaskPrLink {
    pub task_id: String,
    pub pr_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPullRequest {
    number: u32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    url: String,
    #[serde(default)]
    head_ref_name: String,
    #[serde(default)]
    base_ref_name: String,
    #[serde(default)]
    author: Option<RawAuthor>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    merged_at: Option<String>,
    #[serde(default)]
    closed_at: Option<String>,
    #[serde(default)]
    review_decision: Option<String>,
    #[serde(default)]
    status_check_rollup: Option<Vec<RawCheck>>,
}

#[derive(Deserialize)]
struct RawAuthor {
    #[serde(default)]
    login: String,
}

/// Un elemento di `statusCheckRollup`: una `CheckRun` (`status` + `conclusion`)
/// o uno `StatusContext` (solo `state`).
#[derive(Deserialize)]
struct RawCheck {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    state: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckOutcome {
    Passed,
    Failed,
    Pending,
}

/// Le pull request dell'output JSON di `gh pr list`, senza il collegamento ai task.
pub(super) fn parse_pull_requests(json: &str) -> Result<Vec<GitPullRequest>, String> {
    let raw: Vec<RawPullRequest> =
        serde_json::from_str(json).map_err(|e| format!("risposta di gh non leggibile: {e}"))?;
    Ok(raw.into_iter().map(into_pull_request).collect())
}

fn into_pull_request(raw: RawPullRequest) -> GitPullRequest {
    GitPullRequest {
        number: raw.number,
        title: raw.title,
        state: pull_request_state(&raw.state),
        draft: raw.is_draft,
        url: raw.url,
        head: raw.head_ref_name,
        base: raw.base_ref_name,
        author: raw.author.map(|a| a.login).unwrap_or_default(),
        created_at: raw.created_at.as_deref().and_then(parse_millis).unwrap_or(0),
        updated_at: raw.updated_at.as_deref().and_then(parse_millis).unwrap_or(0),
        merged_at: raw.merged_at.as_deref().and_then(parse_millis),
        closed_at: raw.closed_at.as_deref().and_then(parse_millis),
        review: review_decision(raw.review_decision.as_deref()),
        checks: count_checks(raw.status_check_rollup.as_deref().unwrap_or_default()),
        task_id: None,
    }
}

fn pull_request_state(state: &str) -> GitPullRequestState {
    match state {
        "OPEN" => GitPullRequestState::Open,
        "MERGED" => GitPullRequestState::Merged,
        _ => GitPullRequestState::Closed,
    }
}

/// Data ISO 8601 in millisecondi. Le date non positive (gh scrive
/// `0001-01-01T00:00:00Z` per "mai") valgono `None`.
fn parse_millis(iso: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(iso).ok().map(|d| d.timestamp_millis()).filter(|ms| *ms > 0)
}

fn review_decision(decision: Option<&str>) -> GitReviewDecision {
    match decision {
        Some("APPROVED") => GitReviewDecision::Approved,
        Some("CHANGES_REQUESTED") => GitReviewDecision::ChangesRequested,
        Some("REVIEW_REQUIRED") => GitReviewDecision::ReviewRequired,
        _ => GitReviewDecision::None,
    }
}

fn count_checks(rollup: &[RawCheck]) -> GitChecks {
    let mut checks = GitChecks::default();
    for check in rollup {
        match check_outcome(check) {
            CheckOutcome::Passed => checks.passed += 1,
            CheckOutcome::Failed => checks.failed += 1,
            CheckOutcome::Pending => checks.pending += 1,
        }
        checks.total += 1;
    }
    checks
}

fn check_outcome(check: &RawCheck) -> CheckOutcome {
    if let Some(state) = check.state.as_deref() {
        return match state {
            "SUCCESS" => CheckOutcome::Passed,
            "FAILURE" | "ERROR" => CheckOutcome::Failed,
            _ => CheckOutcome::Pending,
        };
    }
    if check.status.as_deref() != Some("COMPLETED") {
        return CheckOutcome::Pending;
    }
    match check.conclusion.as_deref() {
        Some("SUCCESS" | "NEUTRAL" | "SKIPPED") => CheckOutcome::Passed,
        Some("") | None => CheckOutcome::Pending,
        Some(_) => CheckOutcome::Failed,
    }
}

/// Il task che ha aperto la pull request: dal branch `task/<id>`, altrimenti
/// dal link uguale al `pr_url` del report di un task.
pub(super) fn linked_task(head: &str, url: &str, links: &[TaskPrLink]) -> Option<String> {
    if let Some(id) = head.strip_prefix(TASK_BRANCH_PREFIX).filter(|id| !id.is_empty()) {
        return Some(id.to_string());
    }
    let url = url.trim_end_matches('/');
    links.iter().find(|l| l.pr_url.trim_end_matches('/') == url).map(|l| l.task_id.clone())
}

/// Imposta `task_id` di ogni pull request.
pub(super) fn link_tasks(pull_requests: &mut [GitPullRequest], links: &[TaskPrLink]) {
    for pr in pull_requests {
        pr.task_id = linked_task(&pr.head, &pr.url, links);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"[
      {"number": 12, "title": "Aggiunge il pannello", "state": "OPEN", "isDraft": true,
       "url": "https://github.com/o/r/pull/12", "headRefName": "task/t-7", "baseRefName": "main",
       "author": {"login": "necos98", "is_bot": false},
       "createdAt": "2026-11-01T10:00:00Z", "updatedAt": "2026-11-02T10:00:00Z",
       "mergedAt": null, "closedAt": "0001-01-01T00:00:00Z", "reviewDecision": "CHANGES_REQUESTED",
       "statusCheckRollup": [
         {"__typename": "CheckRun", "status": "COMPLETED", "conclusion": "SUCCESS"},
         {"__typename": "CheckRun", "status": "COMPLETED", "conclusion": "FAILURE"},
         {"__typename": "CheckRun", "status": "IN_PROGRESS", "conclusion": ""},
         {"__typename": "StatusContext", "state": "PENDING"}
       ]},
      {"number": 9, "title": "Fix", "state": "MERGED", "isDraft": false,
       "url": "https://github.com/o/r/pull/9", "headRefName": "fix/x", "baseRefName": "main",
       "author": null, "createdAt": "2026-10-01T00:00:00Z", "updatedAt": "2026-10-02T00:00:00Z",
       "mergedAt": "2026-10-02T00:00:01Z", "closedAt": "2026-10-02T00:00:01Z",
       "reviewDecision": "APPROVED", "statusCheckRollup": null}
    ]"#;

    fn check(status: Option<&str>, conclusion: Option<&str>, state: Option<&str>) -> RawCheck {
        let own = |s: Option<&str>| s.map(str::to_string);
        RawCheck { status: own(status), conclusion: own(conclusion), state: own(state) }
    }

    fn link(task_id: &str, pr_url: &str) -> TaskPrLink {
        TaskPrLink { task_id: task_id.into(), pr_url: pr_url.into() }
    }

    fn millis(iso: &str) -> i64 {
        parse_millis(iso).unwrap()
    }

    #[test]
    fn parses_a_gh_listing_into_pull_requests() {
        let prs = parse_pull_requests(FIXTURE).unwrap();
        assert_eq!(prs.len(), 2);
        let open = &prs[0];
        assert_eq!((open.number, open.state, open.draft), (12, GitPullRequestState::Open, true));
        assert_eq!((open.head.as_str(), open.base.as_str(), open.author.as_str()), ("task/t-7", "main", "necos98"));
        assert_eq!(open.created_at, millis("2026-11-01T10:00:00Z"));
        assert_eq!(open.updated_at, millis("2026-11-02T10:00:00Z"));
        assert_eq!((open.merged_at, open.closed_at), (None, None));
        assert_eq!(open.review, GitReviewDecision::ChangesRequested);
        assert_eq!(open.checks, GitChecks { passed: 1, failed: 1, pending: 2, total: 4 });
        assert_eq!(open.task_id, None);
    }

    #[test]
    fn dates_are_epoch_milliseconds() {
        assert_eq!(millis("1970-01-01T00:00:01Z"), 1000);
        assert_eq!(millis("2026-11-01T11:00:00+01:00"), millis("2026-11-01T10:00:00Z"));
        assert_eq!(parse_millis("0001-01-01T00:00:00Z"), None);
        assert_eq!(parse_millis("ieri"), None);
    }

    #[test]
    fn a_merged_pull_request_without_author_or_checks_still_parses() {
        let merged = &parse_pull_requests(FIXTURE).unwrap()[1];
        assert_eq!(merged.state, GitPullRequestState::Merged);
        assert_eq!(merged.author, "");
        assert_eq!(merged.merged_at, Some(millis("2026-10-02T00:00:01Z")));
        assert_eq!(merged.review, GitReviewDecision::Approved);
        assert_eq!(merged.checks, GitChecks::default());
    }

    #[test]
    fn an_empty_listing_is_no_pull_requests_and_garbage_is_an_error() {
        assert!(parse_pull_requests("[]").unwrap().is_empty());
        assert!(parse_pull_requests("not json").unwrap_err().starts_with("risposta di gh non leggibile"));
        assert!(parse_pull_requests("{\"number\": 1}").is_err());
    }

    #[test]
    fn an_unknown_state_counts_as_closed() {
        assert_eq!(pull_request_state("CLOSED"), GitPullRequestState::Closed);
        assert_eq!(pull_request_state("SOMETHING"), GitPullRequestState::Closed);
    }

    #[test]
    fn review_decision_maps_every_gh_value() {
        assert_eq!(review_decision(Some("APPROVED")), GitReviewDecision::Approved);
        assert_eq!(review_decision(Some("REVIEW_REQUIRED")), GitReviewDecision::ReviewRequired);
        assert_eq!(review_decision(Some("")), GitReviewDecision::None);
        assert_eq!(review_decision(None), GitReviewDecision::None);
    }

    #[test]
    fn check_runs_are_classified_by_status_and_conclusion() {
        let outcome = |s, c| check_outcome(&check(Some(s), Some(c), None));
        assert_eq!(outcome("COMPLETED", "SUCCESS"), CheckOutcome::Passed);
        assert_eq!(outcome("COMPLETED", "NEUTRAL"), CheckOutcome::Passed);
        assert_eq!(outcome("COMPLETED", "SKIPPED"), CheckOutcome::Passed);
        for failed in ["FAILURE", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE"] {
            assert_eq!(outcome("COMPLETED", failed), CheckOutcome::Failed, "{failed}");
        }
        assert_eq!(outcome("QUEUED", ""), CheckOutcome::Pending);
        assert_eq!(outcome("IN_PROGRESS", ""), CheckOutcome::Pending);
        assert_eq!(check_outcome(&check(Some("COMPLETED"), None, None)), CheckOutcome::Pending);
    }

    #[test]
    fn status_contexts_are_classified_by_state() {
        let outcome = |s| check_outcome(&check(None, None, Some(s)));
        assert_eq!(outcome("SUCCESS"), CheckOutcome::Passed);
        assert_eq!(outcome("FAILURE"), CheckOutcome::Failed);
        assert_eq!(outcome("ERROR"), CheckOutcome::Failed);
        assert_eq!(outcome("PENDING"), CheckOutcome::Pending);
        assert_eq!(outcome("EXPECTED"), CheckOutcome::Pending);
    }

    #[test]
    fn the_task_branch_links_the_pull_request_to_its_task() {
        assert_eq!(linked_task("task/t-7", "https://x/pull/1", &[]), Some("t-7".to_string()));
        assert_eq!(linked_task("task/", "https://x/pull/1", &[]), None);
        assert_eq!(linked_task("feature/task/t-7", "https://x/pull/1", &[]), None);
    }

    #[test]
    fn the_report_url_links_a_pull_request_from_another_branch() {
        let links = [link("t-3", "https://github.com/o/r/pull/9"), link("t-4", "https://github.com/o/r/pull/10")];
        assert_eq!(linked_task("fix/x", "https://github.com/o/r/pull/9", &links), Some("t-3".to_string()));
        assert_eq!(linked_task("fix/x", "https://github.com/o/r/pull/9/", &links), Some("t-3".to_string()));
        assert_eq!(linked_task("fix/x", "https://github.com/o/r/pull/1", &links), None);
        // Un prefisso dell'URL non e' lo stesso URL.
        let longer = [link("t", "https://github.com/o/r/pull/12")];
        assert_eq!(linked_task("fix/x", "https://github.com/o/r/pull/1", &longer), None);
    }

    #[test]
    fn the_branch_wins_over_the_report_url() {
        let links = [link("t-3", "https://github.com/o/r/pull/12")];
        assert_eq!(linked_task("task/t-7", "https://github.com/o/r/pull/12", &links), Some("t-7".to_string()));
    }

    #[test]
    fn link_tasks_sets_task_id_on_every_pull_request() {
        let mut prs = parse_pull_requests(FIXTURE).unwrap();
        link_tasks(&mut prs, &[link("t-3", "https://github.com/o/r/pull/9")]);
        assert_eq!(prs[0].task_id.as_deref(), Some("t-7"));
        assert_eq!(prs[1].task_id.as_deref(), Some("t-3"));
    }
}
