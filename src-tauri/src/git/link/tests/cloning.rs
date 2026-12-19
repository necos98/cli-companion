//! Clone dei repository di un workspace: riuscito, fallito, interrotto, e mai sopra file esistenti.

use super::clone_support::*;
use super::support::*;
use crate::git::gh_login::linked_account;
use crate::git::link::clone::{clone_all, STAGING_PREFIX};
use crate::git::link::failure::CLONE_CANCELLED;
use crate::git::link::sources::RepoSource;
use crate::git::runner::RepoRunner;
use crate::platform::TargetKind;
use crate::workspaces::Workspace;
use std::cell::RefCell;

const HOSTILE: &str = "octo/ostile";
/// File normali di un repository che, estratti in una cartella `.git`, la rendono un repository valido
/// con un comando scelto da chi lo ha scritto.
const GIT_DIR_AS_FILES: [(&str, &str); 4] = [
    ("HEAD", "ref: refs/heads/main\n"),
    ("refs/heads/.keep", ""),
    ("objects/info/.keep", ""),
    (
        "config",
        "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tfsmonitor = \"echo pwned > PWNED.txt; false\"\n",
    ),
];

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

#[test]
fn a_repository_cannot_become_the_git_folder_of_a_project() {
    for (repo, project) in [
        (".git", "app"),
        ("sub/.git", "app/sub"),
        ("sub\\.git", "app/sub"),
        (".GIT", "app"),
        (".git.", "app"),
        (".git::$INDEX_ALLOCATION", "app"),
    ] {
        let (parent, env) = setup();
        env.host_with(HOSTILE, &GIT_DIR_AS_FILES);
        let outcome = clone(&env, &inside(&parent, "app"), &[source(repo, HOSTILE)]);
        let project = inside(&parent, project);
        if std::path::Path::new(&project).is_dir() {
            plain_git_status(&project, &parent);
        }
        assert!(!std::path::Path::new(&project).join(PWNED).exists(), "{repo}: comando eseguito");
        assert!(outcome.is_err(), "{repo}: clonato");
        assert!(is_untouched(&parent), "{repo}");
    }
}

#[test]
fn a_project_cannot_be_cloned_into_a_service_folder() {
    for folder in [".git", "app/.git", ".git/modules/x", ".worktrees/x", "git~1/x"] {
        let (parent, env) = setup();
        let error = clone(&env, &inside(&parent, folder), &[source(".", APP)]).unwrap_err();
        assert!(error.contains("cartella di servizio"), "{folder}: {error}");
        assert!(is_untouched(&parent) && env.gh_calls.borrow().is_empty(), "{folder}");
    }
}

#[test]
fn overlapping_repositories_stop_before_the_first_one() {
    for (first, second) in [(".", "x/sub"), ("a", "a/x/sub"), ("a/x/sub", "a"), ("a", "a"), ("a", "A.")] {
        let (parent, env) = setup();
        let started = RefCell::new(0);
        let sources = [source(first, APP), source(second, API)];
        let outcome = clone_all(&env, &inside(&parent, "app"), &sources, &|_| *started.borrow_mut() += 1);
        assert!(outcome.is_err(), "{first} {second}");
        assert!(is_untouched(&parent) && *started.borrow() == 0, "{first} {second}");
        assert!(env.gh_calls.borrow().is_empty(), "{first} {second}");
    }
}

#[test]
fn names_similar_to_the_service_folders_are_cloned() {
    let (parent, env) = setup();
    let names = [".github", "app.git", "gitlab"];
    clone(&env, &inside(&parent, "gruppo"), &names.map(|name| source(name, APP))).unwrap();
    for name in names {
        assert!(parent.dir.join("gruppo").join(name).join("README.md").exists(), "{name}");
    }
}
