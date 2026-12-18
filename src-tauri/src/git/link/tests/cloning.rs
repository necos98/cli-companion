//! Clone dei repository di un workspace: riuscito, fallito, interrotto, e mai sopra file esistenti.

use super::support::*;
use crate::git::gh_login::linked_account;
use crate::git::link::clone::{clone_all, STAGING_PREFIX};
use crate::git::link::failure::CLONE_CANCELLED;
use crate::git::link::sources::RepoSource;
use crate::git::runner::RepoRunner;
use crate::git::temp_repo::{path_str, TempRepo};
use crate::platform::TargetKind;
use crate::workspaces::Workspace;
use std::cell::RefCell;

const API: &str = "octo/api";

fn source(repo: &str, full_name: &str) -> RepoSource {
    let address = format!("https://github.com/{full_name}.git");
    RepoSource { repo: repo.into(), address, branch: Some("main".into()) }
}

/// Una cartella che contiene i progetti, con due repository su GitHub.
fn setup() -> (TempRepo, TestEnv) {
    let parent = TempRepo::folder("clone");
    let env = TestEnv::new(&parent);
    env.host_with(APP, &[("README.md", "app\n")]);
    env.host_with(API, &[("api.txt", "api\n")]);
    env.reply("auth status", Ok(done(r#"{"hosts":{"github.com":[{"login":"octo","active":true}]}}"#)));
    (parent, env)
}

fn clone(env: &TestEnv, dir: &str, sources: &[RepoSource]) -> Result<(), String> {
    clone_all(env, dir, sources, &|_| {})
}

fn inside(parent: &TempRepo, name: &str) -> String {
    path_str(&parent.dir.join(name))
}

fn is_untouched(parent: &TempRepo) -> bool {
    files(parent).is_empty()
}

#[test]
fn a_missing_folder_becomes_the_project_with_its_account() {
    let (parent, env) = setup();
    let dir = inside(&parent, "nuova/app");
    clone(&env, &dir, &[source(".", APP)]).unwrap();
    assert_eq!(std::fs::read_to_string(format!("{dir}/README.md")).unwrap().trim(), "app");
    let ws = Workspace::new("ws".into(), "ws".into(), TargetKind::Windows, dir);
    let git = RepoRunner::new(ws, None);
    assert_eq!(linked_account(&git).unwrap().as_deref(), Some("octo"));
    assert!(!files(&parent).keys().any(|name| name.contains(STAGING_PREFIX)));
}

#[test]
fn an_empty_folder_is_used_and_a_full_one_never() {
    let (parent, env) = setup();
    std::fs::create_dir(parent.dir.join("vuota")).unwrap();
    clone(&env, &inside(&parent, "vuota"), &[source(".", APP)]).unwrap();

    parent.write("piena/mio.txt", b"mio");
    let before = files(&parent);
    let error = clone(&env, &inside(&parent, "piena"), &[source(".", APP)]).unwrap_err();
    assert!(error.contains("non è vuota"), "{error}");
    assert_eq!(files(&parent), before);
}

#[test]
fn the_repositories_of_a_folder_resume_from_the_missing_one() {
    let (parent, env) = setup();
    let dir = inside(&parent, "gruppo");
    let sources = [source("app", APP), source("servizi/api", API)];
    env.github.git(&["--git-dir=octo/api.git", "symbolic-ref", "HEAD", "refs/heads/main"]);
    std::fs::rename(env.github.dir.join("octo/api.git"), env.github.dir.join("octo/via.git")).unwrap();
    assert!(clone(&env, &dir, &sources).is_err());
    assert!(parent.dir.join("gruppo/app/README.md").exists());

    std::fs::rename(env.github.dir.join("octo/via.git"), env.github.dir.join("octo/api.git")).unwrap();
    let started = RefCell::new(Vec::new());
    clone_all(&env, &dir, &sources, &|index| started.borrow_mut().push(index)).unwrap();
    assert_eq!(*started.borrow(), [0, 1]);
    assert!(parent.dir.join("gruppo/servizi/api/api.txt").exists());
}

#[test]
fn a_failed_or_cancelled_clone_leaves_no_project() {
    for command in ["ls-remote", "clone", "config"] {
        let (parent, env) = setup();
        env.failing_git.set(Some((command, "fatal: boom")));
        let error = clone(&env, &inside(&parent, "app"), &[source(".", APP)]).unwrap_err();
        assert!(error.contains("boom"), "{command}: {error}");
        assert!(is_untouched(&parent), "{command}");
    }
    for command in ["ls-remote", "clone"] {
        let (parent, env) = setup();
        env.cancel_during.set(Some(command));
        let error = clone(&env, &inside(&parent, "app"), &[source(".", APP)]).unwrap_err();
        assert_eq!(error, CLONE_CANCELLED);
        assert!(is_untouched(&parent), "{command}");
    }
}

#[test]
fn what_an_interrupted_clone_left_behind_does_not_look_like_a_project() {
    let (parent, env) = setup();
    parent.write(&format!("{STAGING_PREFIX}app/.git/HEAD"), b"a meta'");
    clone(&env, &inside(&parent, "app"), &[source(".", APP)]).unwrap();
    assert!(parent.dir.join("app/README.md").exists());
    assert!(!files(&parent).keys().any(|name| name.contains(STAGING_PREFIX)));
}

#[test]
fn without_a_default_branch_on_the_server_the_exported_one_is_used() {
    let (parent, env) = setup();
    env.github.git(&["--git-dir=octo/app.git", "symbolic-ref", "HEAD", "refs/heads/altro"]);
    clone(&env, &inside(&parent, "app"), &[source(".", APP)]).unwrap();
    assert!(parent.dir.join("app/README.md").exists());
}

#[test]
fn unsafe_requests_stop_before_any_command() {
    let (parent, env) = setup();
    let hostile = RepoSource { address: "ext::sh -c calc".into(), ..source(".", APP) };
    assert!(clone(&env, &inside(&parent, "app"), std::slice::from_ref(&hostile)).is_err());
    assert!(hostile.checked().is_err());
    assert!(RepoSource { repo: "../fuori".into(), ..source(".", APP) }.checked().is_err());
    assert!(RepoSource { branch: Some("--upload-pack=x".into()), ..source(".", APP) }.checked().is_err());
    assert!(is_untouched(&parent));
}
