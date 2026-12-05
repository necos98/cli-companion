//! La tab File contro il disco e un git veri (cartella temporanea): verificano che i
//! formati che il codice si aspetta siano quelli che git e il sistema scrivono.

use super::dto::{FilesGitChange, FilesGitState, FilesListing, FilesRoot};
#[cfg_attr(not(windows), allow(unused_imports))] // non usato su Linux
use super::fs::FileSystem;
use super::local::LocalFileSystem;
use super::root::Root;
use super::testing::TempDir;
use super::{content, list, open, status};
use crate::git::runner::RepoRunner;
use crate::platform::{Target, TargetKind};
use crate::workspaces::Workspace;
use std::process::Command;

/// `git <args>` in `dir`, con un'identita' fissa: panico se fallisce.
fn git(dir: &TempDir, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn repo(name: &str) -> TempDir {
    let dir = TempDir::new(name);
    git(&dir, &["init", "-q", "-b", "main"]);
    dir
}

fn root_of(dir: &TempDir) -> Root {
    Root { kind: TargetKind::Windows, dir: dir.path().to_string_lossy().into_owned() }
}

fn runner(dir: &TempDir) -> RepoRunner {
    let ws = Workspace::new("ws".into(), "ws".into(), TargetKind::Windows, dir.path().to_string_lossy().into_owned());
    RepoRunner::at(ws, root_of(dir).dir)
}

fn list(dir: &TempDir, rel: &[&str], show_ignored: bool) -> FilesListing {
    list::list_directory(&LocalFileSystem, &runner(dir), &root_of(dir), rel, show_ignored).unwrap()
}

fn names(l: &FilesListing) -> Vec<&str> {
    l.entries.iter().map(|e| e.name.as_str()).collect()
}

#[test]
fn git_ignored_entries_are_hidden_and_flagged_on_request() {
    let dir = repo("ignored");
    dir.write(".gitignore", b"dist/\n*.log\n");
    dir.write("dist/out.js", b"x");
    dir.write("src/a.rs", b"x");
    dir.write("src/debug.log", b"x");
    dir.write("app.log", b"x");
    dir.write("readme.md", b"x");
    dir.write(".github/ci.yml", b"x");

    assert_eq!(names(&list(&dir, &[], false)), [".github", "src", ".gitignore", "readme.md"]);
    assert_eq!(names(&list(&dir, &["src"], false)), ["a.rs"]);

    let all = list(&dir, &[], true);
    let flagged: Vec<_> = all.entries.iter().filter(|e| e.ignored).map(|e| e.name.as_str()).collect();
    assert_eq!(flagged, ["dist", "app.log"]);
}

#[test]
fn inside_an_ignored_folder_everything_is_ignored() {
    let dir = repo("inside-ignored");
    dir.write(".gitignore", b"dist/\n");
    dir.write("dist/out.js", b"x");
    dir.write("dist/deep/more.js", b"x");

    assert!(list(&dir, &["dist"], false).entries.is_empty());
    let shown = list(&dir, &["dist"], true);
    assert_eq!(names(&shown), ["deep", "out.js"]);
    assert!(shown.entries.iter().all(|e| e.ignored));
}

#[test]
fn a_tracked_file_matching_gitignore_is_not_ignored() {
    let dir = repo("tracked");
    dir.write("kept.log", b"x");
    git(&dir, &["add", "kept.log"]);
    dir.write(".gitignore", b"*.log\n");
    dir.write("other.log", b"x");
    assert_eq!(names(&list(&dir, &[], false)), [".gitignore", "kept.log"]);
}

#[test]
fn the_git_folder_is_never_listed() {
    let dir = repo("service");
    dir.write("a.txt", b"x");
    assert_eq!(names(&list(&dir, &[], true)), ["a.txt"]);
}

#[test]
fn a_folder_with_glob_characters_is_taken_literally() {
    let dir = repo("glob");
    dir.write(".gitignore", b"*.log\n");
    dir.write("[ab]/x.log", b"x");
    dir.write("[ab]/y.txt", b"x");
    dir.write("a/x.log", b"x");
    assert_eq!(names(&list(&dir, &["[ab]"], false)), ["y.txt"]);
}

#[test]
fn outside_a_repo_the_fixed_rules_apply() {
    let dir = TempDir::new("plain");
    dir.write("node_modules/x.js", b"x");
    dir.write(".cache/y", b"x");
    dir.write(".env", b"x");
    dir.write("src/a.rs", b"x");
    assert_eq!(names(&list(&dir, &[], false)), ["src", ".env"]);
    assert_eq!(names(&list(&dir, &[], true)), [".cache", "node_modules", "src", ".env"]);
}

#[test]
fn status_reports_what_git_writes() {
    let dir = repo("status");
    dir.write("tracked.txt", b"one");
    dir.write("old name.txt", b"some content that is long enough to be detected as a rename");
    dir.write("gone.txt", b"x");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    dir.write("tracked.txt", b"two");
    std::fs::remove_file(dir.path().join("gone.txt")).unwrap();
    git(&dir, &["mv", "old name.txt", "new name.txt"]);
    dir.write("build/out.o", b"x");
    dir.write("fresh.txt", b"x");
    dir.write("staged.txt", b"x");
    git(&dir, &["add", "staged.txt"]);

    let result = status::git_status(&runner(&dir)).unwrap();
    assert!(result.is_repo && !result.truncated);
    let mut got: Vec<_> = result.changes.iter().map(|c| (c.path.as_str(), c.state)).collect();
    got.sort_by_key(|(path, _)| *path);
    assert_eq!(
        got,
        [
            ("build/", FilesGitState::Untracked),
            ("fresh.txt", FilesGitState::Untracked),
            ("gone.txt", FilesGitState::Deleted),
            ("new name.txt", FilesGitState::Renamed),
            ("staged.txt", FilesGitState::Added),
            ("tracked.txt", FilesGitState::Modified),
        ]
    );
}

#[test]
fn a_merge_conflict_is_reported_as_such() {
    let dir = repo("conflict");
    dir.write("f.txt", b"base\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    git(&dir, &["checkout", "-q", "-b", "other"]);
    dir.write("f.txt", b"other\n");
    git(&dir, &["commit", "-q", "-am", "other"]);
    git(&dir, &["checkout", "-q", "main"]);
    dir.write("f.txt", b"main\n");
    git(&dir, &["commit", "-q", "-am", "main"]);
    let merge = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false"])
        .args(["merge", "other"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!merge.status.success(), "il merge doveva andare in conflitto");

    let result = status::git_status(&runner(&dir)).unwrap();
    assert_eq!(result.changes, [FilesGitChange { path: "f.txt".into(), state: FilesGitState::Conflict }]);
}

#[test]
fn status_of_a_plain_folder_is_not_a_repo() {
    let dir = TempDir::new("status-plain");
    assert!(!status::git_status(&runner(&dir)).unwrap().is_repo);
}

#[test]
fn reads_real_files_of_every_kind() {
    let dir = TempDir::new("read");
    dir.write("text.txt", "ciao è\n".as_bytes());
    dir.write("bin.dat", b"\x00\x01\x02");
    dir.write("latin1.txt", b"caf\xe9");
    let root = root_of(&dir);
    let read = |rel: &str| content::read_file(&LocalFileSystem, &root, &[rel]).unwrap();
    assert_eq!(read("text.txt").text.as_deref(), Some("ciao è\n"));
    assert!(read("bin.dat").binary);
    assert_eq!(read("latin1.txt").text.as_deref(), Some("caf\u{fffd}"));
    assert!(content::read_file(&LocalFileSystem, &root, &["missing"]).is_err());
}

#[test]
fn a_file_over_the_read_cap_is_not_read() {
    let dir = TempDir::new("big");
    dir.write("big.txt", &vec![b'x'; usize::try_from(content::MAX_READ_BYTES).unwrap() + 1]);
    let c = content::read_file(&LocalFileSystem, &root_of(&dir), &["big.txt"]).unwrap();
    assert!(c.too_large && c.text.is_none());
    assert_eq!(c.size, content::MAX_READ_BYTES + 1);
}

/// Crea un link a una cartella: una junction su Windows (non servono privilegi ne'
/// modalita' sviluppatore), un link simbolico altrove. Panico se non riesce: un test
/// sui link non deve mai passare senza averli creati.
#[cfg(windows)]
fn dir_link(target: &std::path::Path, link: &std::path::Path) {
    let out = Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output().unwrap();
    assert!(out.status.success(), "mklink /J: {}", String::from_utf8_lossy(&out.stderr));
}

#[cfg(not(windows))]
fn dir_link(target: &std::path::Path, link: &std::path::Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn a_real_link_leaving_the_root_is_refused_and_one_inside_is_followed() {
    let outside = TempDir::new("outside");
    outside.write("secret.txt", b"secret");
    let dir = TempDir::new("links");
    dir.write("real/ok.txt", b"ok");
    dir_link(outside.path(), &dir.path().join("out"));
    dir_link(&dir.path().join("real"), &dir.path().join("in"));
    let root = root_of(&dir);
    assert!(content::read_file(&LocalFileSystem, &root, &["out", "secret.txt"]).is_err());
    assert!(root.locate(&LocalFileSystem, &["out"]).is_err());
    assert_eq!(content::read_file(&LocalFileSystem, &root, &["in", "ok.txt"]).unwrap().text.as_deref(), Some("ok"));
    let listed = list::list_directory(&LocalFileSystem, &runner(&dir), &root, &[], true).unwrap();
    assert!(listed.entries.iter().any(|e| e.name == "out" && e.kind == super::dto::FilesEntryKind::Symlink));
    assert!(open::plan_open(&LocalFileSystem, &root, &Target::Windows, &["out"], super::dto::FilesOpenAction::Reveal)
        .is_err());
}

#[cfg(windows)]
#[test]
fn the_real_path_returned_by_windows_opens_without_the_verbatim_prefix() {
    let dir = TempDir::new("open");
    dir.write("sub/a.txt", b"x");
    let root = root_of(&dir);
    let request = open::plan_open(
        &LocalFileSystem,
        &root,
        &Target::Windows,
        &["sub", "a.txt"],
        super::dto::FilesOpenAction::Open,
    )
    .unwrap();
    assert!(!request.path.starts_with(r"\\?\") && request.path.ends_with(r"sub\a.txt"), "{}", request.path);
    assert!(std::path::Path::new(&request.path).exists());
    assert!(LocalFileSystem.is_dir(&root.dir).unwrap());
}

/// Un workspace vero: un repository `apps` (con la sua `.git`), la `.git` della root,
/// un worktree in `.worktrees/t2`, una cartella qualunque e un link verso fuori.
fn workspace_on_disk(outside: &TempDir) -> TempDir {
    let dir = repo("ws-root");
    dir.write("apps/a.txt", b"x");
    git(&dir, &["init", "-q", "apps"]);
    dir.write(".worktrees/t2/b.txt", b"x");
    dir.write("plain/c.txt", b"x");
    dir_link(outside.path(), &dir.path().join("escape"));
    dir
}

fn resolve_repo(dir: &TempDir, repo: &str, detected: &[&str]) -> Result<Root, String> {
    let ws = Workspace::new("ws".into(), "ws".into(), TargetKind::Windows, dir.path().to_string_lossy().into_owned());
    let detected = || Ok(detected.iter().map(ToString::to_string).collect());
    let no_task = |_: &str| -> Result<String, String> { panic!("nessun task") };
    Root::resolve(&ws, &LocalFileSystem, &FilesRoot::Repo { repo: repo.into() }, detected, no_task)
}

#[test]
fn only_the_root_and_the_known_repos_of_a_real_workspace_are_browsable() {
    let outside = TempDir::new("ws-outside");
    outside.write("secret.txt", b"secret");
    let dir = workspace_on_disk(&outside);
    let apps = resolve_repo(&dir, "apps", &["apps"]).unwrap();
    assert_eq!(content::read_file(&LocalFileSystem, &apps, &["a.txt"]).unwrap().text.as_deref(), Some("x"));
    assert!(resolve_repo(&dir, ".", &[]).is_ok());

    for repo in [".git", "apps/.git", ".worktrees/t2", ".GIT", ".git."] {
        let err = resolve_repo(&dir, repo, &[repo]).err().unwrap();
        assert!(err.starts_with("repository non consentito"), "{repo}: {err}");
    }
    assert!(resolve_repo(&dir, "plain", &["apps"]).is_err(), "cartella non registrata");
    let err = resolve_repo(&dir, "escape", &["escape"]).err().unwrap();
    assert!(err.starts_with("il repository punta fuori dal workspace"), "{err}");
}
