//! `git status --porcelain=v2 --branch -z`: una sola chiamata, economica,
//! che dice branch, upstream, scarto e quanti file sono cambiati.

use super::dto::GitStatusSummary;
use super::runner::{failure, GitRunner};
use crate::automation::OutputCap;

const SHORT_HASH_LEN: usize = 7;
/// `branch.oid` di un repository senza commit.
const INITIAL_OID: &str = "(initial)";
/// `branch.head` con HEAD staccato.
const DETACHED_HEAD: &str = "(detached)";
const NOT_A_REPO_MARKER: &str = "not a git repository";
/// L'output e' fatto di intestazioni e di una riga per file: oltre questo tetto
/// il conteggio non cambierebbe in modo utile per l'interfaccia.
const STATUS_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// Stato di un repository come lo scrive `status --porcelain=v2`.
pub(super) fn parse_status(out: &str) -> GitStatusSummary {
    let mut s = GitStatusSummary { is_repo: true, ..GitStatusSummary::default() };
    let mut records = out.split('\0');
    while let Some(rec) = records.next() {
        if let Some(header) = rec.strip_prefix("# ") {
            apply_header(&mut s, header);
            continue;
        }
        match rec.split(' ').next() {
            Some("1" | "u" | "?") => s.changed += 1,
            Some("2") => {
                s.changed += 1;
                // Rename e copie: il percorso di origine e' un record a parte.
                records.next();
            }
            _ => {}
        }
    }
    s
}

fn apply_header(s: &mut GitStatusSummary, header: &str) {
    let (key, value) = header.split_once(' ').unwrap_or((header, ""));
    match key {
        "branch.oid" if value != INITIAL_OID => s.head = Some(value.chars().take(SHORT_HASH_LEN).collect()),
        "branch.head" if value == DETACHED_HEAD => s.detached = true,
        "branch.head" => s.branch = Some(value.to_string()),
        "branch.upstream" => s.upstream = Some(value.to_string()),
        "branch.ab" => (s.ahead, s.behind) = parse_ahead_behind(value),
        _ => {}
    }
}

/// `+3 -1` -> (3, 1); un valore illeggibile vale 0.
fn parse_ahead_behind(value: &str) -> (u32, u32) {
    let count = |part: Option<&str>, sign: char| {
        part.and_then(|p| p.strip_prefix(sign)).and_then(|n| n.parse().ok()).unwrap_or(0)
    };
    let mut parts = value.split(' ');
    (count(parts.next(), '+'), count(parts.next(), '-'))
}

/// Stato del repository. Una cartella assente o che non e' un repository non e' un errore: `is_repo == false`.
pub fn status_summary(runner: &dyn GitRunner) -> Result<GitStatusSummary, String> {
    if !runner.dir_exists() {
        return Ok(GitStatusSummary::default());
    }
    let out = runner.run(&["status", "--porcelain=v2", "--branch", "-z"], OutputCap::head(STATUS_OUTPUT_BYTES))?;
    if out.ok {
        return Ok(parse_status(&out.stdout));
    }
    if out.stderr.contains(NOT_A_REPO_MARKER) {
        return Ok(GitStatusSummary::default());
    }
    Err(failure("git status", &out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::FakeRunner;

    fn nul(lines: &[&str]) -> String {
        lines.iter().map(|l| format!("{l}\0")).collect()
    }

    #[test]
    fn branch_with_upstream_ahead_and_behind() {
        let out = nul(&[
            "# branch.oid 0123456789abcdef0123456789abcdef01234567",
            "# branch.head feat/x",
            "# branch.upstream origin/feat/x",
            "# branch.ab +3 -1",
            "1 .M N... 100644 100644 100644 aaa bbb src/a.rs",
            "? new file.txt",
        ]);
        let s = parse_status(&out);
        assert_eq!(
            s,
            GitStatusSummary {
                is_repo: true,
                branch: Some("feat/x".into()),
                detached: false,
                head: Some("0123456".into()),
                upstream: Some("origin/feat/x".into()),
                ahead: 3,
                behind: 1,
                changed: 2,
            }
        );
    }

    #[test]
    fn detached_head_has_no_branch() {
        let out = nul(&["# branch.oid abcdef0123456789", "# branch.head (detached)"]);
        let s = parse_status(&out);
        assert!(s.detached && s.branch.is_none());
        assert_eq!(s.head.as_deref(), Some("abcdef0"));
    }

    #[test]
    fn no_upstream_means_no_counters() {
        let out = nul(&["# branch.oid abcdef0123456789", "# branch.head main"]);
        let s = parse_status(&out);
        assert_eq!((s.upstream, s.ahead, s.behind), (None, 0, 0));
    }

    #[test]
    fn empty_repository_has_a_branch_but_no_head_commit() {
        let out = nul(&["# branch.oid (initial)", "# branch.head main", "? a.txt"]);
        let s = parse_status(&out);
        assert_eq!((s.branch.as_deref(), s.head, s.changed), (Some("main"), None, 1));
    }

    #[test]
    fn renames_count_once_and_their_origin_record_is_skipped() {
        // Il record di origine di un rename potrebbe sembrare un file qualsiasi ("1 x", "? y").
        let out = nul(&[
            "# branch.head main",
            "2 R. N... 100644 100644 100644 aaa bbb R100 dir with space/new.txt",
            "? looks like an entry",
            "u UU N... 100644 100644 100644 100644 a b c conflict.txt",
            "! ignored.log",
        ]);
        assert_eq!(parse_status(&out).changed, 2, "il rename e il conflitto; l'origine e gli ignorati no");
    }

    #[test]
    fn clean_checkout_has_zero_changes() {
        assert_eq!(parse_status(&nul(&["# branch.head main"])).changed, 0);
    }

    #[test]
    fn a_folder_that_is_not_a_repo_is_not_an_error() {
        let runner = FakeRunner::new()
            .on_fail(&["status"], "fatal: not a git repository (or any of the parent directories): .git");
        assert_eq!(status_summary(&runner).unwrap(), GitStatusSummary::default());
    }

    #[test]
    fn a_missing_folder_is_not_an_error() {
        let runner = FakeRunner::new().without_dir();
        assert!(!status_summary(&runner).unwrap().is_repo);
        assert!(runner.calls().is_empty(), "nessun processo per una cartella assente");
    }

    #[test]
    fn other_git_failures_are_reported_with_context() {
        let runner = FakeRunner::new().on_fail(&["status"], "fatal: detected dubious ownership");
        let err = status_summary(&runner).unwrap_err();
        assert!(err.starts_with("git status:") && err.contains("dubious ownership"), "{err}");
    }

    #[test]
    fn asks_git_for_a_single_machine_readable_status() {
        let runner = FakeRunner::new().on(&["status"], &nul(&["# branch.head main"]));
        status_summary(&runner).unwrap();
        assert_eq!(runner.calls(), [["status", "--porcelain=v2", "--branch", "-z"]]);
    }
}
