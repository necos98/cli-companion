//! Le query contro un repository git vero (git del sistema, cartella temporanea):
//! verificano che i formati che il codice si aspetta siano quelli che git scrive.

use super::dto::{GitFileStatus, GitIdentitySource, GitLogFilter, GitRefKind};
use super::runner::{list_cap, GitRunner, RepoRunner};
use super::{branches, commit, identity, log, status};
use crate::platform::TargetKind;
use crate::workspaces::Workspace;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);
/// Orologio dei commit di test (secondi Unix): ogni invocazione di git lo fa
/// avanzare, cosi' due commit consecutivi non cadono mai nello stesso secondo
/// e l'ordine per data della storia e' stabile.
static COMMIT_CLOCK: AtomicI64 = AtomicI64::new(1_700_000_000);

/// `git <args>` in `dir`, con un'identita' fissa, date crescenti e senza firme:
/// stdout, o panico con lo stderr.
fn git_in(dir: &Path, args: &[&str]) -> String {
    let date = format!("@{} +0000", COMMIT_CLOCK.fetch_add(1, Ordering::Relaxed));
    let out = Command::new("git")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "core.autocrlf=false"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

struct TempRepo {
    dir: PathBuf,
}

impl TempRepo {
    /// Cartella vuota (non ancora un repository).
    fn folder(name: &str) -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mc-git-{name}-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn init(name: &str) -> Self {
        let repo = Self::folder(name);
        repo.git(&["init", "-q", "-b", "main"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.dir, args)
    }

    fn write(&self, rel: &str, content: &[u8]) {
        let path = self.dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn commit_all(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn runner(&self) -> RepoRunner {
        let ws = Workspace::new("ws".into(), "ws".into(), TargetKind::Windows, path_str(&self.dir));
        RepoRunner::new(ws, None)
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[test]
fn a_plain_folder_is_not_a_repository() {
    let folder = TempRepo::folder("plain");
    let s = status::status_summary(&folder.runner()).unwrap();
    assert!(!s.is_repo);
}

#[test]
fn git_runs_with_english_messages_whatever_the_user_locale() {
    let folder = TempRepo::folder("locale");
    let alias = "alias.locale=!echo \"$LC_ALL/$LANGUAGE\"";
    let out = folder.runner().run(&["-c", alias, "locale"], list_cap()).unwrap();
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(out.stdout.trim(), "C/C");
}

#[test]
fn a_missing_folder_is_not_a_repository_either() {
    let folder = TempRepo::folder("gone");
    let runner = folder.runner();
    std::fs::remove_dir_all(&folder.dir).unwrap();
    assert!(!status::status_summary(&runner).unwrap().is_repo);
    assert!(branches::branches(&runner, None).unwrap().branches.is_empty());
}

#[test]
fn an_empty_repository_has_a_branch_no_commits_and_no_history() {
    let repo = TempRepo::init("empty");
    let s = status::status_summary(&repo.runner()).unwrap();
    assert!(s.is_repo);
    assert_eq!((s.branch.as_deref(), s.head, s.changed), (Some("main"), None, 0));
    assert!(log::log(&repo.runner(), &GitLogFilter::All, 0, 50).unwrap().is_empty());
    assert!(branches::branches(&repo.runner(), None).unwrap().branches.is_empty());
}

#[test]
fn status_counts_modified_untracked_and_renamed_files() {
    let repo = TempRepo::init("status");
    repo.write("a b.txt", b"one\n");
    repo.write("old.txt", b"x\n");
    repo.commit_all("first");
    repo.write("a b.txt", b"two\n");
    repo.write("new file.txt", b"untracked\n");
    repo.git(&["mv", "old.txt", "renamed.txt"]);
    let s = status::status_summary(&repo.runner()).unwrap();
    assert_eq!((s.branch.as_deref(), s.changed, s.upstream), (Some("main"), 3, None));
    assert_eq!(s.head.as_deref().map(str::len), Some(7));
}

#[test]
fn status_reports_a_detached_head() {
    let repo = TempRepo::init("detached");
    repo.write("a.txt", b"1");
    let hash = repo.commit_all("first");
    repo.git(&["checkout", "-q", "--detach", &hash]);
    let s = status::status_summary(&repo.runner()).unwrap();
    assert!(s.detached && s.branch.is_none());
}

#[test]
fn log_lists_commits_with_parents_refs_and_pages() {
    let repo = TempRepo::init("log");
    repo.write("a.txt", b"1");
    let first = repo.commit_all("Primo commit: più spazi");
    repo.git(&["tag", "v1"]);
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("s.txt", b"s");
    repo.commit_all("side work");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("b.txt", b"2");
    repo.commit_all("main work");
    repo.git(&["merge", "-q", "--no-ff", "side", "-m", "Merge side"]);

    let all = log::log(&repo.runner(), &GitLogFilter::All, 0, 50).unwrap();
    assert_eq!(all.len(), 4);
    let merge = &all[0];
    assert_eq!((merge.subject.as_str(), merge.parents.len()), ("Merge side", 2));
    assert!(merge.refs.iter().any(|r| r.name == "main" && r.kind == GitRefKind::Branch && r.is_head));
    let root = all.last().unwrap();
    assert_eq!((root.hash.as_str(), root.subject.as_str()), (first.as_str(), "Primo commit: più spazi"));
    assert!(root.parents.is_empty());
    assert!(root.refs.iter().any(|r| r.name == "v1" && r.kind == GitRefKind::Tag));
    assert_eq!(root.author_name, "Test");

    let page = log::log(&repo.runner(), &GitLogFilter::All, 1, 2).unwrap();
    assert_eq!(page.iter().map(|c| &c.hash).collect::<Vec<_>>(), all[1..3].iter().map(|c| &c.hash).collect::<Vec<_>>());

    let side = log::log(&repo.runner(), &GitLogFilter::Branch { name: "side".into() }, 0, 50).unwrap();
    assert_eq!(side.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["side work", "Primo commit: più spazi"]);
}

#[test]
fn log_of_an_unknown_branch_is_an_error() {
    let repo = TempRepo::init("log-unknown");
    repo.write("a.txt", b"1");
    repo.commit_all("first");
    let err = log::log(&repo.runner(), &GitLogFilter::Branch { name: "nope".into() }, 0, 10).unwrap_err();
    assert!(err.starts_with("git log:"), "{err}");
}

#[test]
fn branches_show_tasks_worktrees_and_distance_from_the_base() {
    let repo = TempRepo::init("branches");
    repo.write("a.txt", b"1");
    repo.commit_all("base");
    let worktree = repo.dir.join(".worktrees").join("t-1");
    repo.git(&["worktree", "add", "-q", &path_str(&worktree), "-b", "task/t-1"]);
    std::fs::write(worktree.join("t.txt"), "task").unwrap();
    git_in(&worktree, &["add", "-A"]);
    git_in(&worktree, &["commit", "-q", "-m", "task work"]);
    repo.write("b.txt", b"2");
    repo.commit_all("main moves on");

    let list = branches::branches(&repo.runner(), None).unwrap();
    assert_eq!(list.base_branch.as_deref(), Some("main"));
    let task = list.branches.iter().find(|b| b.name == "task/t-1").unwrap();
    assert_eq!(task.task_id.as_deref(), Some("t-1"));
    assert_eq!((task.ahead, task.behind), (Some(1), Some(1)));
    // Git espande i nomi brevi 8.3 della cartella temporanea sui runner Windows.
    let actual = std::fs::canonicalize(task.worktree_path.as_ref().unwrap()).unwrap();
    assert_eq!(actual, worktree.canonicalize().unwrap());
    let main = list.branches.iter().find(|b| b.name == "main").unwrap();
    assert!(main.is_head && main.worktree_path.is_none() && main.task_id.is_none());
    assert_eq!((main.ahead, main.behind), (Some(0), Some(0)));
    assert!(main.last_commit_date > 0);
}

#[test]
fn a_configured_base_changes_the_distance() {
    let repo = TempRepo::init("base");
    repo.write("a.txt", b"1");
    repo.commit_all("base");
    repo.git(&["branch", "release"]);
    repo.write("b.txt", b"2");
    repo.commit_all("ahead of release");
    let list = branches::branches(&repo.runner(), Some("release")).unwrap();
    assert_eq!(list.base_branch.as_deref(), Some("release"));
    let main = list.branches.iter().find(|b| b.name == "main").unwrap();
    assert_eq!((main.ahead, main.behind), (Some(1), Some(0)));
}

#[test]
fn commit_detail_lists_renames_binaries_and_counts() {
    let repo = TempRepo::init("detail");
    repo.write("dir with space/a b.txt", b"one\ntwo\n");
    repo.write("old.txt", b"same content here\nline two\nline three\n");
    repo.commit_all("first");
    repo.git(&["mv", "old.txt", "new name.txt"]);
    repo.write("dir with space/a b.txt", b"one\ntwo\nthree\n");
    repo.write("image.bin", &[0u8, 1, 2, 0, 255, 0, 7]);
    repo.write("gone.txt", b"x\n");
    let hash = {
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "Second", "-m", "Corpo del messaggio\n\nSeconda riga"]);
        repo.git(&["rev-parse", "HEAD"])
    };
    let detail = commit::commit_detail(&repo.runner(), &hash).unwrap();
    assert_eq!(detail.commit.subject, "Second");
    assert_eq!(detail.body, "Corpo del messaggio\n\nSeconda riga");
    let by_path =
        |p: &str| detail.files.iter().find(|f| f.path == p).unwrap_or_else(|| panic!("{p}: {:?}", detail.files));
    let text = by_path("dir with space/a b.txt");
    assert_eq!((text.status, text.additions, text.deletions), (GitFileStatus::M, 1, 0));
    let renamed = by_path("new name.txt");
    assert_eq!((renamed.status, renamed.old_path.as_deref()), (GitFileStatus::R, Some("old.txt")));
    assert!(by_path("image.bin").binary && by_path("image.bin").status == GitFileStatus::A);
    assert!(!detail.files_truncated);
}

#[test]
fn commit_detail_works_for_the_root_commit_and_for_merges() {
    let repo = TempRepo::init("detail-special");
    repo.write("a.txt", b"1\n");
    let root = repo.commit_all("root");
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("s.txt", b"s\n");
    repo.commit_all("side");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("m.txt", b"m\n");
    repo.commit_all("main");
    repo.git(&["merge", "-q", "--no-ff", "side", "-m", "Merge"]);
    let merge = repo.git(&["rev-parse", "HEAD"]);

    let root_detail = commit::commit_detail(&repo.runner(), &root).unwrap();
    assert_eq!(
        root_detail.files.iter().map(|f| (f.path.as_str(), f.status)).collect::<Vec<_>>(),
        [("a.txt", GitFileStatus::A)]
    );
    let merge_detail = commit::commit_detail(&repo.runner(), &merge).unwrap();
    assert_eq!(merge_detail.commit.parents.len(), 2);
    assert_eq!(
        merge_detail.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["s.txt"],
        "diff contro il primo genitore"
    );
}

#[test]
fn commit_detail_of_an_unknown_hash_is_an_error() {
    let repo = TempRepo::init("detail-unknown");
    repo.write("a.txt", b"1");
    repo.commit_all("first");
    assert!(commit::commit_detail(&repo.runner(), "deadbeef").is_err());
}

#[test]
fn file_diff_returns_the_patch_of_that_file_only() {
    let repo = TempRepo::init("diff");
    repo.write("a.txt", b"one\n");
    repo.write("b.txt", b"keep\n");
    repo.commit_all("first");
    repo.write("a.txt", b"one\ntwo\n");
    repo.write("b.txt", b"changed\n");
    let hash = repo.commit_all("second");
    let diff = commit::file_diff(&repo.runner(), &hash, "a.txt", None).unwrap();
    assert!(!diff.truncated);
    assert!(diff.diff.contains("+two") && !diff.diff.contains("changed"), "{}", diff.diff);
}

#[test]
fn file_diff_of_a_renamed_file_shows_only_the_changed_lines() {
    let repo = TempRepo::init("diff-rename");
    let body: String = (0..20).map(|i| format!("line {i}\n")).collect();
    repo.write("old.txt", body.as_bytes());
    repo.commit_all("first");
    std::fs::remove_file(repo.dir.join("old.txt")).unwrap();
    repo.write("new.txt", format!("{body}added\n").as_bytes());
    let hash = repo.commit_all("rename");
    let diff = commit::file_diff(&repo.runner(), &hash, "new.txt", Some("old.txt")).unwrap();
    assert!(diff.diff.contains("rename from old.txt") && diff.diff.contains("rename to new.txt"), "{}", diff.diff);
    assert!(diff.diff.contains("+added") && !diff.diff.contains("+line 0"), "{}", diff.diff);
}

#[test]
fn a_non_utf8_diff_under_the_byte_limit_is_not_truncated() {
    let repo = TempRepo::init("diff-latin1");
    // Latin-1: ogni `0xE9` diventa U+FFFD (3 byte) nel testo, ma i byte grezzi stanno sotto il tetto.
    let line = [vec![0xE9u8; 99], vec![b'\n']].concat();
    repo.write("latin1.txt", &line.repeat(commit::MAX_DIFF_BYTES / 2 / line.len()));
    let hash = repo.commit_all("latin1");
    let diff = commit::file_diff(&repo.runner(), &hash, "latin1.txt", None).unwrap();
    assert!(diff.diff.len() > commit::MAX_DIFF_BYTES, "il testo lossy deve superare il tetto");
    assert!(!diff.truncated);
}

#[test]
fn file_diff_treats_pathspec_magic_as_a_literal_name() {
    let repo = TempRepo::init("diff-literal");
    repo.write("a.txt", b"one\n");
    repo.write("b.txt", b"two\n");
    let hash = repo.commit_all("first");
    let diff = commit::file_diff(&repo.runner(), &hash, "*.txt", None).unwrap();
    assert!(diff.diff.is_empty(), "il glob non deve espandersi: {}", diff.diff);
}

#[test]
fn a_huge_diff_is_truncated() {
    let repo = TempRepo::init("diff-huge");
    let big: String = (0..commit::MAX_DIFF_LINES * 2).map(|i| format!("line {i}\n")).collect();
    repo.write("big.txt", big.as_bytes());
    let hash = repo.commit_all("big");
    let diff = commit::file_diff(&repo.runner(), &hash, "big.txt", None).unwrap();
    assert!(diff.truncated);
    assert!(diff.diff.lines().count() <= commit::MAX_DIFF_LINES && diff.diff.ends_with('\n'));
}

#[test]
fn a_huge_single_line_diff_is_truncated_by_bytes() {
    let repo = TempRepo::init("diff-bytes");
    repo.write("wide.txt", "x".repeat(commit::MAX_DIFF_BYTES * 2).as_bytes());
    let hash = repo.commit_all("wide");
    let diff = commit::file_diff(&repo.runner(), &hash, "wide.txt", None).unwrap();
    assert!(diff.truncated);
    assert!(diff.diff.len() <= commit::MAX_DIFF_BYTES);
}

#[test]
fn the_identity_follows_an_include_chosen_by_the_remote() {
    let repo = TempRepo::init("identity");
    // Nella configurazione del repository: vince su quella globale di chi esegue i test.
    repo.git(&["config", "github.user", "octo-home"]);
    repo.git(&["config", "includeIf.hasconfig:remote.*.url:git@github-work:*/**.path", "work.inc"]);
    repo.write(".git/work.inc", b"[github]\n\tuser = octo-work\n");
    let name = || {
        let configured = identity::configured_identity(&repo.runner()).unwrap().unwrap();
        identity::resolve(&configured, Vec::<String>::new).unwrap()
    };
    assert_eq!(name(), ("octo-home".to_string(), GitIdentitySource::GithubUser));
    repo.git(&["remote", "add", "origin", "git@github-work:octo-org/app.git"]);
    assert_eq!(name(), ("octo-work".to_string(), GitIdentitySource::GithubUser));
}

#[test]
fn a_plain_folder_has_no_identity_whatever_the_global_configuration() {
    let folder = TempRepo::folder("identity-plain");
    assert!(identity::configured_identity(&folder.runner()).unwrap().is_none());
}
