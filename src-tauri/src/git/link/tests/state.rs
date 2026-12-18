//! La situazione di una cartella, letta da repository veri.

use crate::git::dto::GitIdentitySource;
use crate::git::gh::GhRunner;
use crate::git::gh_accounts::GhAccounts;
use crate::git::link::dto::GitFolderLinks;
use crate::git::link::inspect::BROKEN_GIT;
use crate::git::link::state::folder_links;
use crate::git::runner::{GitRunner, RepoRunner};
use crate::git::temp_repo::{path_str, TempRepo};
use crate::git::testing::{gh_hosts, FakeGh};
use crate::git::workspace_identities::IdentitySource;
use crate::platform::{Target, TargetKind};
use crate::workspaces::Workspace;
use std::time::Duration;

pub struct Folder<'a> {
    pub dir: &'a TempRepo,
    pub detected: &'a [&'a str],
}

impl IdentitySource for Folder<'_> {
    fn target(&self) -> Result<Target, String> {
        Ok(Target::Windows)
    }

    fn git(&self, repo: Option<&str>) -> Box<dyn GitRunner + '_> {
        let ws = Workspace::new("ws".into(), "ws".into(), TargetKind::Windows, path_str(&self.dir.dir));
        Box::new(RepoRunner::new(ws, repo))
    }

    fn gh(&self) -> Box<dyn GhRunner + '_> {
        Box::new(FakeGh::stdout(&gh_hosts(&[])))
    }

    fn detected_repos(&self) -> Result<Vec<String>, String> {
        Ok(self.detected.iter().map(ToString::to_string).collect())
    }
}

fn links(dir: &TempRepo, detected: &[&str]) -> GitFolderLinks {
    folder_links(&Folder { dir, detected }, &GhAccounts::new(Duration::ZERO)).unwrap()
}

#[test]
fn a_linked_repository_shows_its_address_and_its_user() {
    let repo = TempRepo::init("state-linked");
    repo.git(&["remote", "add", "origin", "https://octo:ghp_secret@github.com/octo/app.git"]);
    repo.git(&["config", "cli-companion.account", "octo-work"]);
    let found = links(&repo, &["."]);
    assert_eq!(found.repos.len(), 1);
    let link = &found.repos[0];
    assert_eq!((link.repo.as_str(), link.git, link.locked.as_deref()), (".", true, None));
    assert_eq!(link.origin.as_deref(), Some("https://github.com/octo/app.git"));
    let user = link.user.as_ref().unwrap();
    assert_eq!((user.name.as_str(), user.source), ("octo-work", GitIdentitySource::LinkedAccount));
}

#[test]
fn no_origin_and_no_git_are_two_different_answers() {
    let repo = TempRepo::init("state-no-origin");
    let link = &links(&repo, &["."]).repos[0];
    assert_eq!((link.git, link.origin.as_deref(), link.locked.as_deref()), (true, None, None));
    let plain = TempRepo::folder("state-plain");
    let link = &links(&plain, &[]).repos[0];
    assert_eq!((link.git, link.origin.as_deref(), link.locked.as_deref()), (false, None, None));
}

#[test]
fn a_folder_of_repositories_lists_them_and_a_broken_one_does_not_hide_the_others() {
    let folder = TempRepo::folder("state-many");
    folder.git(&["init", "-q", "api"]);
    folder.git(&["-C", "api", "remote", "add", "origin", "git@github.com:octo/api.git"]);
    folder.write("rotto/.git/HEAD", b"x");
    let found = links(&folder, &["api", "rotto"]);
    let seen: Vec<_> =
        found.repos.iter().map(|r| (r.repo.as_str(), r.origin.as_deref(), r.locked.as_deref())).collect();
    assert_eq!(seen, [("api", Some("git@github.com:octo/api.git"), None), ("rotto", None, Some(BROKEN_GIT))]);
    assert_eq!(found.unread, 0);
}

#[test]
fn a_git_folder_git_does_not_recognise_is_never_a_folder_without_git() {
    let folder = TempRepo::folder("state-broken");
    folder.write(".git/HEAD", b"x");
    let link = &links(&folder, &["."]).repos[0];
    assert_eq!((link.git, link.locked.as_deref()), (true, Some(BROKEN_GIT)));
}

#[test]
fn only_the_first_repositories_of_a_huge_folder_are_read() {
    let folder = TempRepo::folder("state-huge");
    let names: Vec<String> = (0..32).map(|i| format!("r{i:02}")).collect();
    let detected: Vec<&str> = names.iter().map(String::as_str).collect();
    let found = links(&folder, &detected);
    assert_eq!((found.repos.len(), found.unread), (30, 2));
}
