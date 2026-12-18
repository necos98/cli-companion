//! Collegamento a un repository esistente: file conservati, storia, conferma, errori, account.

use super::support::*;
use crate::git::gh_login::{linked_account, ACCOUNT_KEY};
use crate::git::link::connect::connect;
use crate::git::link::dto::{GitLinkNotice, GitLinkOutcome, GitLinkRequest};
use crate::git::link::failure::CANCELLED;
use crate::git::link::inspect::BROKEN_GIT;
use crate::git::link::staging::STAGING_DIR;
use crate::git::temp_repo::{path_str, TempRepo};
use std::io::Write;
use std::process::{Command, Stdio};

/// Una cartella di lavoro senza Git.
fn project() -> TempRepo {
    let folder = TempRepo::folder("link");
    folder.write("README.md", b"la mia versione\r\n");
    folder.write("src/nuovo è.txt", b"solo mio\0binario");
    folder
}

fn link(env: &TestEnv, folder: &TempRepo, request: &GitLinkRequest) -> Result<GitLinkOutcome, String> {
    connect(env, &path_str(&folder.dir), false, request)
}

fn origin(folder: &TempRepo) -> String {
    folder.git(&["config", "--local", "--get-all", "remote.origin.url"])
}

fn has_git(folder: &TempRepo) -> bool {
    folder.dir.join(".git").exists()
}

#[test]
fn a_folder_without_git_is_linked_to_an_empty_repository() {
    let folder = project();
    let before = files(&folder);
    let env = TestEnv::new(&folder);
    env.host(APP, true);
    let outcome = link(&env, &folder, &existing(APP_URL, Some("octo"))).unwrap();
    assert_eq!(outcome, GitLinkOutcome { origin: APP_URL.into(), notices: Vec::new() });
    assert_eq!(files(&folder), before);
    assert_eq!(origin(&folder), APP_URL);
    assert_eq!(folder.git(&["ls-files"]), "", "nessun file pronto per un commit");
}

#[test]
fn a_folder_without_git_takes_the_history_and_keeps_its_files() {
    let folder = project();
    let before = files(&folder);
    let env = TestEnv::new(&folder);
    let hash = env.host_with(APP, &[("README.md", "versione remota\n"), ("solo-remoto.txt", "x\n")]);
    let outcome = link(&env, &folder, &existing(APP_URL, Some("octo"))).unwrap();
    assert_eq!(outcome.notices, [GitLinkNotice::HistoryAdopted]);
    assert_eq!(files(&folder), before);
    assert_eq!(folder.git(&["rev-parse", "HEAD"]), hash);
    assert_eq!(folder.git(&["rev-parse", "--abbrev-ref", "main@{u}"]), "origin/main");
    assert_eq!(folder.git(&["symbolic-ref", "refs/remotes/origin/HEAD"]), "refs/remotes/origin/main");
    let status = folder.git(&["status", "--porcelain"]);
    let mut changes: Vec<&str> = status.lines().map(str::trim).collect();
    changes.sort_unstable();
    assert_eq!(changes, ["?? src/", "D solo-remoto.txt", "M README.md"]);
}

#[test]
fn a_failure_before_the_end_leaves_the_folder_as_it_was() {
    let folder = project();
    let before = files(&folder);
    let env = TestEnv::new(&folder);
    env.host_with(APP, &[("README.md", "versione remota\n")]);
    for command in ["ls-remote", "init", "remote", "fetch", "update-ref", "read-tree"] {
        env.failing_git.set(Some((command, "fatal: boom")));
        let error = link(&env, &folder, &existing(APP_URL, Some("octo"))).unwrap_err();
        assert!(error.contains("boom"), "{command}: {error}");
        assert_eq!(files(&folder), before, "{command}");
        assert!(!has_git(&folder), "{command}");
    }
    env.failing_git.set(None);
    link(&env, &folder, &existing(APP_URL, Some("octo"))).expect("si puo' riprovare");
}

#[test]
fn cancelling_leaves_the_folder_as_it_was() {
    for command in ["ls-remote", "fetch"] {
        let folder = project();
        let before = files(&folder);
        let env = TestEnv::new(&folder);
        env.host_with(APP, &[("README.md", "versione remota\n")]);
        env.cancel_during.set(Some(command));
        assert_eq!(link(&env, &folder, &existing(APP_URL, Some("octo"))).unwrap_err(), CANCELLED);
        assert_eq!(files(&folder), before);
        assert!(!has_git(&folder));
    }
}

#[test]
fn what_an_interrupted_link_left_behind_does_not_block_the_next_one() {
    let folder = project();
    let before = files(&folder);
    folder.write(&format!("{STAGING_DIR}/.git/HEAD"), b"a meta'");
    let env = TestEnv::new(&folder);
    env.host(APP, true);
    link(&env, &folder, &existing(APP_URL, None)).unwrap();
    assert_eq!(files(&folder), before);
}

#[test]
fn a_remote_without_a_default_branch_is_refused_before_changing_the_folder() {
    let folder = project();
    let env = TestEnv::new(&folder);
    env.host_with(APP, &[("a.txt", "a\n")]);
    env.github.git(&["--git-dir=octo/app.git", "symbolic-ref", "HEAD", "refs/heads/altro"]);
    let error = link(&env, &folder, &existing(APP_URL, None)).unwrap_err();
    assert!(error.contains("predefinito"), "{error}");
    assert!(!has_git(&folder));
}

#[test]
fn a_repository_without_origin_is_linked_and_keeps_its_own_history() {
    let folder = TempRepo::init("link-no-origin");
    folder.write("README.md", b"mio\n");
    let commit = folder.commit_all("storia mia");
    folder.write("README.md", b"modifica in corso\n");
    let before = files(&folder);
    let env = TestEnv::new(&folder);
    env.host_with(APP, &[("README.md", "versione remota\n")]);
    let outcome = link(&env, &folder, &existing(APP_URL, Some("octo"))).unwrap();
    assert_eq!(outcome.notices, [GitLinkNotice::SeparateHistory]);
    assert_eq!(files(&folder), before);
    assert_eq!((origin(&folder).as_str(), folder.git(&["rev-parse", "HEAD"])), (APP_URL, commit));
    assert_eq!(folder.git(&["log", "--format=%s", "origin/main"]), "storia remota");
}

#[test]
fn without_the_remote_history_the_link_is_kept_and_says_so() {
    let folder = TempRepo::init("link-no-fetch");
    let env = TestEnv::new(&folder);
    env.host_with(APP, &[("a.txt", "a\n")]);
    env.failing_git.set(Some(("fetch", "fatal: early EOF")));
    let outcome = link(&env, &folder, &existing(APP_URL, None)).unwrap();
    assert_eq!(outcome.notices, [GitLinkNotice::FetchFailed]);
    assert_eq!(origin(&folder), APP_URL);
}

#[test]
fn an_origin_changes_only_if_the_user_confirmed_that_one() {
    const OLD: &str = "https://octo:ghp_secret@example.com/old.git";
    let folder = TempRepo::init("link-replace");
    folder.git(&["remote", "add", "origin", OLD]);
    let env = TestEnv::new(&folder);
    env.host(APP, true);
    let mut request = existing(APP_URL, Some("octo"));
    for confirmed in [None, Some("https://example.com/altro.git".to_string())] {
        request.replace = confirmed;
        let error = link(&env, &folder, &request).unwrap_err();
        assert!(error.contains("https://example.com/old.git") && !error.contains("ghp_secret"), "{error}");
        assert_eq!(origin(&folder), OLD);
    }
    request.replace = Some("https://example.com/old.git".into());
    link(&env, &folder, &request).unwrap();
    assert_eq!(origin(&folder), APP_URL);
}

#[test]
fn the_account_of_a_linked_repository_changes_without_a_confirmation() {
    let folder = TempRepo::init("link-account");
    let env = TestEnv::new(&folder);
    env.host(APP, true);
    link(&env, &folder, &existing(APP_URL, Some("octo"))).unwrap();
    env.hosted.borrow_mut().get_mut(APP).unwrap().access = vec![("octo-work", false)];
    let outcome = link(&env, &folder, &existing(APP_URL, Some("octo-work"))).unwrap();
    assert_eq!(outcome.notices, [GitLinkNotice::ReadOnlyAccount]);
    assert_eq!(linked_account(&folder.runner()).unwrap().as_deref(), Some("octo-work"));
}

#[test]
fn folders_that_would_lose_something_are_refused() {
    let broken = project();
    broken.write(".git/HEAD", b"rotto");
    let env = TestEnv::new(&broken);
    env.host(APP, true);
    assert_eq!(link(&env, &broken, &existing(APP_URL, None)).unwrap_err(), BROKEN_GIT);

    let parent = project();
    let error = connect(&env, &path_str(&parent.dir), true, &existing(APP_URL, None)).unwrap_err();
    assert!(error.contains("contiene già dei repository"), "{error}");
    assert!(!has_git(&parent));

    let mono = TempRepo::init("link-mono");
    mono.write("pacchetto/a.txt", b"a");
    let error = connect(&env, &path_str(&mono.dir.join("pacchetto")), false, &existing(APP_URL, None)).unwrap_err();
    assert!(error.contains("sta dentro il repository"), "{error}");
}

#[test]
fn without_access_or_network_nothing_changes_and_the_error_says_what_to_do() {
    let folder = project();
    let before = files(&folder);
    let env = TestEnv::new(&folder);
    for (stderr, advice) in [
        ("remote: Repository not found.", "altro account"),
        ("fatal: Could not resolve host: github.com", "controlla la rete"),
    ] {
        env.failing_git.set(Some(("ls-remote", stderr)));
        let error = link(&env, &folder, &existing(APP_URL, Some("octo"))).unwrap_err();
        assert!(error.contains(advice), "{error}");
        assert_eq!(files(&folder), before);
        assert!(!has_git(&folder));
    }
}

#[test]
fn invalid_requests_stop_before_any_command() {
    let folder = project();
    let env = TestEnv::new(&folder);
    for request in [existing("ext::sh -c calc", None), existing(APP_URL, Some("--help"))] {
        assert!(link(&env, &folder, &request).is_err());
    }
    assert!(env.gh_calls.borrow().is_empty() && !has_git(&folder));
}

/// Un `gh` che risponde solo a `gh auth token`, con un token che dice per quale account e' stato chiesto.
fn fake_gh() -> TempRepo {
    let gh = TempRepo::folder("fake-gh");
    gh.write("gh", b"#!/bin/sh\n[ \"$1 $2\" = 'auth token' ] && echo \"ghp_secret_of_$6\"\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(gh.dir.join("gh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    gh
}

/// Le credenziali che git userebbe per un push su GitHub dal repository, con quel `gh` nel PATH.
fn credentials(folder: &TempRepo, gh: &TempRepo) -> String {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::iter::once(gh.dir.clone()).chain(std::env::split_paths(&path));
    let mut git = Command::new("git")
        .args(["credential", "fill"])
        .env("PATH", std::env::join_paths(dirs).unwrap())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .current_dir(&folder.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    git.stdin.take().unwrap().write_all(b"protocol=https\nhost=github.com\n\n").unwrap();
    String::from_utf8(git.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn git_asks_the_token_of_the_chosen_account_at_every_use_and_never_saves_it() {
    let (folder, gh) = (TempRepo::init("link-credentials"), fake_gh());
    let env = TestEnv::new(&folder);
    env.host(APP, true);
    for account in ["octo", "octo-work", "octo"] {
        link(&env, &folder, &existing(APP_URL, Some(account))).unwrap();
        let found = credentials(&folder, &gh);
        assert!(found.contains(&format!("username={account}\n")), "{found}");
        assert!(found.contains(&format!("password=ghp_secret_of_{account}\n")), "{found}");
    }
    let config = std::fs::read_to_string(folder.dir.join(".git/config")).unwrap();
    assert!(!config.contains("ghp_") && !config.contains("octo-work"), "{config}");
}

#[test]
fn linking_without_an_account_removes_what_the_app_had_saved_and_nothing_else() {
    const HELPER: &str = "credential.https://github.com.helper";
    let folder = TempRepo::init("link-no-account");
    folder.git(&["config", "--local", HELPER, "mio-helper"]);
    let env = TestEnv::new(&folder);
    env.host(APP, true);
    link(&env, &folder, &existing(APP_URL, Some("octo"))).unwrap();
    link(&env, &folder, &existing(APP_URL, None)).unwrap();
    assert_eq!(folder.git(&["config", "--local", "--get-all", HELPER]), "mio-helper");
    assert!(!folder.git(&["config", "--local", "--list"]).contains(ACCOUNT_KEY));
}
