//! Branch locali e remoti di un repository, con lo scarto rispetto al branch
//! base, il task a cui appartengono e il worktree che li ha fuori.

use super::dto::{GitBranch, GitBranchList};
use super::input;
use super::runner::{list_cap, run_ok, GitRunner, NOT_A_REPO_MARKER};
use crate::automation::OutputCap;
use std::collections::HashMap;

const FIELD_SEP: char = '\u{1f}';
const LOCAL_PREFIX: &str = "refs/heads/";
const REMOTE_PREFIX: &str = "refs/remotes/";
const REMOTE_HEAD_SUFFIX: &str = "/HEAD";
/// Prefisso dei branch dei task (`task/<id>`), come in `automation::worktrees`.
pub(super) const TASK_BRANCH_PREFIX: &str = "task/";
const MILLIS_PER_SECOND: i64 = 1000;
/// Il marcatore di `%(HEAD)` sul branch corrente.
const HEAD_MARKER: &str = "*";
const ORIGIN_PREFIX: &str = "origin/";
/// Branch di cui si calcola lo scarto uno per uno (git senza `%(ahead-behind)`): un processo ciascuno.
const MAX_PER_BRANCH_COUNTS: usize = 100;
const WORKTREE_KEY: &str = "worktree ";
const WORKTREE_BRANCH_KEY: &str = "branch ";

/// Riga di `for-each-ref`: riferimento, marcatore di HEAD, upstream, data di commit (secondi).
const REF_FORMAT: &str = "--format=%(refname)%1f%(HEAD)%1f%(upstream:short)%1f%(committerdate:unix)";

/// Branch come li elenca git, prima di scarto e worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawBranch {
    /// Nome completo (`refs/heads/x`, `refs/remotes/origin/x`).
    pub full_ref: String,
    pub name: String,
    pub is_remote: bool,
    pub is_head: bool,
    pub upstream: Option<String>,
    pub last_commit_millis: i64,
}

pub(super) fn parse_refs(out: &str) -> Vec<RawBranch> {
    out.lines().filter_map(parse_ref_line).collect()
}

fn parse_ref_line(line: &str) -> Option<RawBranch> {
    let [full_ref, head, upstream, date] = line.split(FIELD_SEP).collect::<Vec<_>>()[..] else {
        return None;
    };
    let (name, is_remote) = match (full_ref.strip_prefix(LOCAL_PREFIX), full_ref.strip_prefix(REMOTE_PREFIX)) {
        (Some(local), _) => (local, false),
        // `origin/HEAD` e' un alias del branch di default, non un branch.
        (None, Some(remote)) if !remote.ends_with(REMOTE_HEAD_SUFFIX) => (remote, true),
        _ => return None,
    };
    Some(RawBranch {
        full_ref: full_ref.to_string(),
        name: name.to_string(),
        is_remote,
        is_head: head == HEAD_MARKER,
        upstream: Some(upstream).filter(|u| !u.is_empty()).map(str::to_string),
        last_commit_millis: date.parse::<i64>().unwrap_or(0).saturating_mul(MILLIS_PER_SECOND),
    })
}

/// Worktree collegati (non il checkout principale, che e' il primo della lista): riferimento -> cartella.
pub(super) fn parse_worktrees(out: &str) -> HashMap<String, String> {
    let mut by_branch = HashMap::new();
    for block in out.split("\n\n").skip(1) {
        let path = block.lines().find_map(|l| l.strip_prefix(WORKTREE_KEY));
        let branch = block.lines().find_map(|l| l.strip_prefix(WORKTREE_BRANCH_KEY));
        if let (Some(path), Some(branch)) = (path, branch) {
            by_branch.insert(branch.to_string(), path.to_string());
        }
    }
    by_branch
}

/// `task/<id>` -> `<id>` (solo per un branch locale).
fn task_id(branch: &RawBranch) -> Option<String> {
    branch.name.strip_prefix(TASK_BRANCH_PREFIX).filter(|id| !branch.is_remote && !id.is_empty()).map(str::to_string)
}

/// Righe `<riferimento>\x1f<ahead> <behind>` di `for-each-ref --format=%(ahead-behind:...)`.
fn parse_ahead_behind_lines(out: &str) -> HashMap<String, (u32, u32)> {
    out.lines()
        .filter_map(|line| {
            let (full_ref, counts) = line.split_once(FIELD_SEP)?;
            Some((full_ref.to_string(), parse_counts(counts)?))
        })
        .collect()
}

/// `<ahead> <behind>` (o `<behind>\t<ahead>`: vedi `base_counts`) in una coppia di numeri.
fn parse_counts(counts: &str) -> Option<(u32, u32)> {
    let mut parts = counts.split_whitespace();
    let first = parts.next()?.parse().ok()?;
    let second = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((first, second))
}

/// Branch base: quello configurato, poi il default di `origin`, poi il branch corrente.
fn base_branch(runner: &dyn GitRunner, configured: Option<&str>, branches: &[RawBranch]) -> Option<String> {
    let valid = |name: &str| input::ref_name(name).ok().map(str::to_string);
    if let Some(name) = configured.and_then(valid) {
        return Some(name);
    }
    let remote_default = run_ok(
        runner,
        "git symbolic-ref",
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
        OutputCap::head(super::runner::LIST_OUTPUT_BYTES),
    )
    .ok()
    .and_then(|r| r.trim().strip_prefix(ORIGIN_PREFIX).and_then(valid));
    remote_default.or_else(|| branches.iter().find(|b| b.is_head && !b.is_remote).and_then(|b| valid(&b.name)))
}

/// Riferimento completo che rappresenta il branch base: il locale, altrimenti `origin/<base>`.
fn base_ref<'a>(branches: &'a [RawBranch], base: &str) -> Option<&'a str> {
    let remote = format!("{ORIGIN_PREFIX}{base}");
    let find = |name: &str, is_remote: bool| branches.iter().find(|b| b.is_remote == is_remote && b.name == name);
    find(base, false).or_else(|| find(&remote, true)).map(|b| b.full_ref.as_str())
}

/// Un riferimento si puo' scrivere dentro un `--format` senza che `%` o `)` ne cambino il senso.
fn is_format_safe(full_ref: &str) -> bool {
    full_ref.chars().all(|c| c.is_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
}

/// (ahead, behind) di ogni riferimento rispetto a `base`, in una sola chiamata (git >= 2.41).
fn counts_in_one_call(runner: &dyn GitRunner, base: &str) -> Option<HashMap<String, (u32, u32)>> {
    if !is_format_safe(base) {
        return None;
    }
    let format = format!("--format=%(refname)%1f%(ahead-behind:{base})");
    let out =
        run_ok(runner, "git for-each-ref", &["for-each-ref", &format, LOCAL_PREFIX, REMOTE_PREFIX], list_cap()).ok()?;
    Some(parse_ahead_behind_lines(&out))
}

/// (ahead, behind) di un branch con `rev-list --left-right --count`: un processo per branch.
fn counts_of_one(runner: &dyn GitRunner, base: &str, full_ref: &str) -> Option<(u32, u32)> {
    let range = format!("{base}...{full_ref}");
    let out = run_ok(
        runner,
        "git rev-list",
        &["rev-list", "--left-right", "--count", &range, "--"],
        OutputCap::head(super::runner::LIST_OUTPUT_BYTES),
    )
    .ok()?;
    // `--left-right --count base...ref` stampa `<solo in base>\t<solo in ref>`: behind, ahead.
    parse_counts(&out).map(|(behind, ahead)| (ahead, behind))
}

fn ahead_behind(runner: &dyn GitRunner, base: &str, branches: &[RawBranch]) -> HashMap<String, (u32, u32)> {
    if let Some(all) = counts_in_one_call(runner, base) {
        return all;
    }
    branches
        .iter()
        .filter(|b| !b.is_remote)
        .take(MAX_PER_BRANCH_COUNTS)
        .filter_map(|b| Some((b.full_ref.clone(), counts_of_one(runner, base, &b.full_ref)?)))
        .collect()
}

fn assemble(
    runner: &dyn GitRunner,
    mut raw: Vec<RawBranch>,
    counts: &HashMap<String, (u32, u32)>,
    worktrees: &HashMap<String, String>,
) -> Vec<GitBranch> {
    // Locali prima dei remoti, poi dal commit piu' recente.
    raw.sort_by(|a, b| {
        (a.is_remote, std::cmp::Reverse(a.last_commit_millis))
            .cmp(&(b.is_remote, std::cmp::Reverse(b.last_commit_millis)))
    });
    raw.into_iter()
        .map(|b| {
            let ab = counts.get(&b.full_ref);
            GitBranch {
                task_id: task_id(&b),
                worktree_path: worktrees.get(&b.full_ref).map(|p| runner.native_path(p)),
                ahead: ab.map(|c| c.0),
                behind: ab.map(|c| c.1),
                name: b.name,
                is_remote: b.is_remote,
                is_head: b.is_head,
                upstream: b.upstream,
                last_commit_date: b.last_commit_millis,
            }
        })
        .collect()
}

/// Branch del repository. `configured_base` e' il `base_branch` del repository nelle impostazioni
/// del workspace. Una cartella assente o non git ha una lista vuota.
pub fn branches(runner: &dyn GitRunner, configured_base: Option<&str>) -> Result<GitBranchList, String> {
    let empty = GitBranchList { base_branch: None, branches: Vec::new() };
    if !runner.dir_exists() {
        return Ok(empty);
    }
    let out = runner.run(&["for-each-ref", REF_FORMAT, LOCAL_PREFIX, REMOTE_PREFIX], list_cap())?;
    if !out.ok {
        return if out.stderr.contains(NOT_A_REPO_MARKER) {
            Ok(empty)
        } else {
            Err(super::runner::failure("git for-each-ref", &out))
        };
    }
    let raw = parse_refs(&out.stdout);
    let base = base_branch(runner, configured_base, &raw);
    let counts = base
        .as_deref()
        .and_then(|b| base_ref(&raw, b))
        .map(|base_full| ahead_behind(runner, base_full, &raw))
        .unwrap_or_default();
    // I worktree sono un di piu': senza (git vecchio, errore) i branch si elencano comunque.
    let worktrees = run_ok(runner, "git worktree", &["worktree", "list", "--porcelain"], list_cap())
        .map(|o| parse_worktrees(&o))
        .unwrap_or_default();
    Ok(GitBranchList { base_branch: base, branches: assemble(runner, raw, &counts, &worktrees) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::FakeRunner;

    fn line(full: &str, head: &str, upstream: &str, date: &str) -> String {
        format!("{full}{FIELD_SEP}{head}{FIELD_SEP}{upstream}{FIELD_SEP}{date}\n")
    }

    fn refs_output() -> String {
        [
            line("refs/heads/main", "*", "origin/main", "1700000300"),
            line("refs/heads/task/t-7", " ", "", "1700000200"),
            line("refs/heads/feat/x", " ", "", "1700000100"),
            line("refs/remotes/origin/HEAD", " ", "", "1700000300"),
            line("refs/remotes/origin/main", " ", "", "1700000300"),
            line("refs/remotes/origin/task/t-9", " ", "", "1700000400"),
        ]
        .concat()
    }

    #[test]
    fn parses_local_and_remote_branches_and_skips_the_remote_head_alias() {
        let raw = parse_refs(&refs_output());
        let names: Vec<_> = raw.iter().map(|b| (b.name.as_str(), b.is_remote, b.is_head)).collect();
        assert_eq!(
            names,
            [
                ("main", false, true),
                ("task/t-7", false, false),
                ("feat/x", false, false),
                ("origin/main", true, false),
                ("origin/task/t-9", true, false),
            ]
        );
        assert_eq!(raw[0].upstream.as_deref(), Some("origin/main"));
        assert_eq!(raw[1].upstream, None);
        assert_eq!(raw[0].last_commit_millis, 1_700_000_300_000);
    }

    #[test]
    fn malformed_lines_are_ignored() {
        assert!(parse_refs("refs/heads/x\nrefs/tags/v1\u{1f} \u{1f}\u{1f}1\n\n").is_empty());
        let raw = parse_refs(&line("refs/heads/x", " ", "", "soon"));
        assert_eq!(raw[0].last_commit_millis, 0, "una data illeggibile vale 0, il branch resta");
    }

    #[test]
    fn only_local_task_branches_carry_a_task_id() {
        let raw = parse_refs(&refs_output());
        let ids: Vec<_> = raw.iter().map(task_id).collect();
        assert_eq!(ids, [None, Some("t-7".to_string()), None, None, None]);
        assert_eq!(task_id(&parse_refs(&line("refs/heads/task/", " ", "", "1"))[0]), None);
    }

    const WORKTREES: &str = "worktree /repo\nHEAD aaa\nbranch refs/heads/main\n\n\
worktree /repo/.worktrees/t-7\nHEAD bbb\nbranch refs/heads/task/t-7\n\n\
worktree /repo/.worktrees/detached dir\nHEAD ccc\ndetached\n\n\
worktree /elsewhere/other\nHEAD ddd\nbranch refs/heads/feat/x\nlocked\n";

    #[test]
    fn worktrees_map_branches_to_linked_folders_only() {
        let map = parse_worktrees(WORKTREES);
        assert_eq!(map.get("refs/heads/task/t-7").map(String::as_str), Some("/repo/.worktrees/t-7"));
        assert_eq!(map.get("refs/heads/feat/x").map(String::as_str), Some("/elsewhere/other"));
        assert!(!map.contains_key("refs/heads/main"), "il checkout principale non e' un worktree collegato");
        assert_eq!(map.len(), 2, "il worktree con HEAD staccato non ha branch");
    }

    #[test]
    fn worktrees_of_a_repo_with_a_single_checkout_are_empty() {
        assert!(parse_worktrees("worktree /repo\nHEAD aaa\nbranch refs/heads/main\n").is_empty());
        assert!(parse_worktrees("").is_empty());
    }

    #[test]
    fn counts_parse_two_numbers_only() {
        assert_eq!(parse_counts("3 1"), Some((3, 1)));
        assert_eq!(parse_counts("2\t5\n"), Some((2, 5)));
        for bad in ["", "1", "a b", "1 2 3"] {
            assert_eq!(parse_counts(bad), None, "{bad:?}");
        }
    }

    fn runner_with_refs() -> FakeRunner {
        FakeRunner::new()
            .on(&["for-each-ref", REF_FORMAT], &refs_output())
            .on_fail(&["symbolic-ref"], "fatal: ref refs/remotes/origin/HEAD is not a symbolic ref")
            .on(&["worktree"], WORKTREES)
    }

    #[test]
    fn branches_are_listed_with_counts_from_a_single_call() {
        let counts = format!(
            "refs/heads/main{FIELD_SEP}0 0\nrefs/heads/task/t-7{FIELD_SEP}4 2\nrefs/remotes/origin/main{FIELD_SEP}0 0\n"
        );
        let runner =
            runner_with_refs().on(&["for-each-ref", "--format=%(refname)%1f%(ahead-behind:refs/heads/main)"], &counts);
        let list = branches(&runner, None).unwrap();
        assert_eq!(list.base_branch.as_deref(), Some("main"), "senza configurazione: il branch corrente");
        let task = list.branches.iter().find(|b| b.name == "task/t-7").unwrap();
        assert_eq!((task.ahead, task.behind), (Some(4), Some(2)));
        assert_eq!(task.task_id.as_deref(), Some("t-7"));
        assert_eq!(task.worktree_path.as_deref(), Some("/repo/.worktrees/t-7"));
        let free = list.branches.iter().find(|b| b.name == "feat/x").unwrap();
        assert_eq!((free.ahead, free.behind), (None, None), "senza dati di scarto resta ignoto, non 0");
    }

    #[test]
    fn local_branches_come_first_then_remotes_newest_first() {
        let runner = runner_with_refs();
        let names: Vec<_> = branches(&runner, None).unwrap().branches.into_iter().map(|b| b.name).collect();
        assert_eq!(names, ["main", "task/t-7", "feat/x", "origin/task/t-9", "origin/main"]);
    }

    #[test]
    fn old_git_falls_back_to_one_rev_list_per_local_branch() {
        let runner = runner_with_refs()
            .on_fail(
                &["for-each-ref", "--format=%(refname)%1f%(ahead-behind"],
                "fatal: unknown field name: ahead-behind:refs/heads/main",
            )
            .on(&["rev-list", "--left-right", "--count", "refs/heads/main...refs/heads/task/t-7"], "2\t4\n")
            .on(&["rev-list"], "0\t0\n");
        let list = branches(&runner, None).unwrap();
        let task = list.branches.iter().find(|b| b.name == "task/t-7").unwrap();
        assert_eq!((task.ahead, task.behind), (Some(4), Some(2)), "il lato destro e' avanti, il sinistro indietro");
        let remote = list.branches.iter().find(|b| b.name == "origin/main").unwrap();
        assert_eq!(remote.ahead, None, "i remoti non si contano uno a uno");
    }

    #[test]
    fn configured_base_wins_and_falls_back_to_the_origin_branch_when_not_local() {
        let refs = refs_output() + &line("refs/remotes/origin/develop", " ", "", "1700000500");
        let runner = FakeRunner::new()
            .on(&["for-each-ref", REF_FORMAT], &refs)
            .on(&["for-each-ref", "--format=%(refname)%1f%(ahead-behind:refs/remotes/origin/develop)"], "")
            .on(&["worktree"], "");
        let list = branches(&runner, Some("develop")).unwrap();
        assert_eq!(list.base_branch.as_deref(), Some("develop"));
        assert!(runner.calls().iter().all(|c| c[0] != "symbolic-ref"), "la configurazione evita di interrogare origin");
    }

    #[test]
    fn an_invalid_configured_base_is_ignored() {
        let runner = runner_with_refs();
        let list = branches(&runner, Some("--evil")).unwrap();
        assert_eq!(list.base_branch.as_deref(), Some("main"));
    }

    #[test]
    fn origin_default_branch_is_the_base_when_known() {
        let runner = FakeRunner::new()
            .on(&["for-each-ref", REF_FORMAT], &refs_output())
            .on(&["symbolic-ref"], "origin/develop\n")
            .on(&["worktree"], "");
        let list = branches(&runner, None).unwrap();
        assert_eq!(list.base_branch.as_deref(), Some("develop"));
        assert!(list.branches.iter().all(|b| b.ahead.is_none()), "develop non esiste: nessuno scarto");
    }

    #[test]
    fn a_missing_or_non_git_folder_has_no_branches() {
        assert!(branches(&FakeRunner::new().without_dir(), None).unwrap().branches.is_empty());
        let runner = FakeRunner::new().on_fail(&["for-each-ref"], "fatal: not a git repository");
        assert!(branches(&runner, None).unwrap().branches.is_empty());
    }

    #[test]
    fn an_empty_repository_has_no_branches_and_no_base() {
        let runner =
            FakeRunner::new().on(&["for-each-ref"], "").on_fail(&["symbolic-ref"], "fatal").on(&["worktree"], "");
        let list = branches(&runner, None).unwrap();
        assert_eq!((list.base_branch, list.branches.len()), (None, 0));
    }

    #[test]
    fn a_failing_worktree_list_does_not_hide_the_branches() {
        let runner = FakeRunner::new()
            .on(&["for-each-ref", REF_FORMAT], &refs_output())
            .on_fail(&["symbolic-ref"], "fatal")
            .on_fail(&["worktree"], "fatal: not a git command");
        let list = branches(&runner, Some("main")).unwrap();
        assert_eq!(list.branches.len(), 5);
        assert!(list.branches.iter().all(|b| b.worktree_path.is_none()));
    }

    #[test]
    fn refs_with_format_metacharacters_never_enter_the_format() {
        assert!(is_format_safe("refs/heads/feat/x-1_2.3"));
        assert!(!is_format_safe("refs/heads/a)%(refname"));
    }
}
