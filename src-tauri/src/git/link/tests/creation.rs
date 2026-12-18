//! Creazione di un repository su GitHub: nulla di pubblicato, mai due volte.

use super::support::*;
use crate::git::link::connect::connect;
use crate::git::link::dto::{GitLinkNotice, GitLinkOutcome};
use crate::git::temp_repo::{path_str, TempRepo};

fn run(env: &TestEnv, folder: &TempRepo) -> Result<GitLinkOutcome, String> {
    connect(env, &path_str(&folder.dir), false, &create_app())
}

fn project() -> TempRepo {
    let folder = TempRepo::folder("create");
    folder.write("segreto.env", b"PASSWORD=x\n");
    folder
}

/// Un repository locale con una storia propria.
fn repository() -> TempRepo {
    let folder = TempRepo::init("create-in-repo");
    folder.write("segreto.env", b"PASSWORD=x\n");
    folder.commit_all("storia mia");
    folder
}

#[test]
fn a_private_repository_is_created_with_the_chosen_account_and_stays_empty() {
    for folder in [project(), repository()] {
        let before = files(&folder);
        let env = TestEnv::new(&folder);
        let outcome = run(&env, &folder).unwrap();
        assert_eq!(outcome, GitLinkOutcome { origin: APP_URL.into(), notices: Vec::new() });
        let calls = env.gh_calls.borrow();
        let (account, args) = calls.iter().find(|(_, args)| args[0] == "repo").unwrap();
        assert_eq!(account.as_deref(), Some("octo"));
        assert_eq!(*args, ["repo", "create", APP, "--private"]);
        assert_eq!(env.github.git(&["--git-dir=octo/app.git", "for-each-ref"]), "", "nulla di pubblicato");
        assert_eq!(files(&folder), before);
        assert_eq!(folder.git(&["remote", "get-url", "origin"]), APP_URL);
    }
}

#[test]
fn a_creation_without_a_reply_is_checked_and_not_repeated() {
    let folder = project();
    let env = TestEnv::new(&folder);
    env.create_reply.set(CreateReply::CreatedWithoutReply);
    assert_eq!(run(&env, &folder).unwrap().notices, [GitLinkNotice::AlreadyCreated]);
    assert_eq!(env.creations(), 1);
}

#[test]
fn retrying_after_a_failed_link_uses_the_repository_already_created() {
    let folder = project();
    let env = TestEnv::new(&folder);
    env.failing_git.set(Some(("ls-remote", "fatal: Could not resolve host: github.com")));
    let error = run(&env, &folder).unwrap_err();
    assert!(error.contains("è stato creato, ma non collegato") && error.contains("controlla la rete"), "{error}");
    env.failing_git.set(None);
    assert_eq!(run(&env, &folder).unwrap().notices, [GitLinkNotice::AlreadyCreated]);
    assert_eq!(env.creations(), 1);
}

#[test]
fn an_existing_repository_is_not_taken_if_it_has_a_history_or_another_visibility() {
    let folder = project();
    let env = TestEnv::new(&folder);
    env.host_with(APP, &[("a.txt", "a\n")]);
    assert!(run(&env, &folder).unwrap_err().contains("non è vuoto"));
    assert_eq!(env.creations(), 0);

    let env = TestEnv::new(&folder);
    env.host(APP, false);
    assert!(run(&env, &folder).unwrap_err().contains("pubblico"));
    assert_eq!(env.creations(), 0);
    assert!(!folder.dir.join(".git").exists());
}

#[test]
fn a_refused_creation_changes_nothing_and_says_why() {
    let folder = project();
    let env = TestEnv::new(&folder);
    env.create_reply.set(CreateReply::Failed("GraphQL: octo cannot create a repository (createRepository)"));
    let error = run(&env, &folder).unwrap_err();
    assert!(error.contains("cannot create a repository"), "{error}");
    assert!(!folder.dir.join(".git").exists());
}

#[test]
fn nothing_is_created_for_a_folder_that_cannot_be_linked() {
    let folder = TempRepo::init("create-replace");
    folder.git(&["remote", "add", "origin", "https://example.com/old.git"]);
    let env = TestEnv::new(&folder);
    assert!(run(&env, &folder).unwrap_err().contains("conferma il cambio"));
    assert!(env.gh_calls.borrow().is_empty());
}
