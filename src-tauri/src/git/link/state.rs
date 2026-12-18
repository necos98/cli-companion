//! A che cosa e' collegata una cartella: sola lettura, con git e senza rete.

use super::dto::{GitFolderLinks, GitRepoLink};
use super::inspect::{inspect, BROKEN_GIT};
use crate::board::repo_key;
use crate::git::dto::GitIdentity;
use crate::git::gh_accounts::GhAccounts;
use crate::git::identity::{configured_identity, resolve, without_output};
use crate::git::runner::GitRunner;
use crate::git::workspace_identities::IdentitySource;

/// Repository letti in una cartella che ne contiene molti.
const MAX_REPOS: usize = 30;

pub(super) fn folder_links(folder: &dyn IdentitySource, accounts: &GhAccounts) -> Result<GitFolderLinks, String> {
    let root_key = repo_key(None);
    let only = |link: GitRepoLink| GitFolderLinks { repos: vec![link], unread: 0 };
    let root = folder.git(None);
    if let Some(info) = inspect(&*root)? {
        let user = user_of(folder, accounts, None, &*root);
        return Ok(only(GitRepoLink { repo: root_key, git: true, origin: info.origin, user, locked: info.locked }));
    }
    let detected = folder.detected_repos()?;
    if detected.contains(&root_key) {
        return Ok(only(locked(root_key, BROKEN_GIT.to_string())));
    }
    if detected.is_empty() {
        return Ok(only(GitRepoLink { repo: root_key, git: false, origin: None, user: None, locked: None }));
    }
    let unread = u32::try_from(detected.len().saturating_sub(MAX_REPOS)).unwrap_or(u32::MAX);
    let repos = detected.into_iter().take(MAX_REPOS).map(|repo| repo_link(folder, accounts, repo)).collect();
    Ok(GitFolderLinks { repos, unread })
}

/// Un repository illeggibile lo dice al suo posto, senza nascondere gli altri.
fn repo_link(folder: &dyn IdentitySource, accounts: &GhAccounts, repo: String) -> GitRepoLink {
    let git = folder.git(Some(&repo));
    match inspect(&*git) {
        Ok(Some(info)) => {
            let user = user_of(folder, accounts, Some(&repo), &*git);
            GitRepoLink { repo, git: true, origin: info.origin, user, locked: info.locked }
        }
        Ok(None) => locked(repo, BROKEN_GIT.to_string()),
        Err(e) => locked(repo, e),
    }
}

fn locked(repo: String, why: String) -> GitRepoLink {
    GitRepoLink { repo, git: true, origin: None, user: None, locked: Some(why) }
}

/// L'utente git del repository. Se non si legge, il collegamento si vede lo stesso.
fn user_of(
    folder: &dyn IdentitySource,
    accounts: &GhAccounts,
    repo: Option<&str>,
    git: &dyn GitRunner,
) -> Option<GitIdentity> {
    let read = || -> Result<Option<GitIdentity>, String> {
        let target = folder.target()?;
        let Some(configured) = configured_identity(git)? else { return Ok(None) };
        let found = resolve(&configured, || accounts.logins(&target, &*folder.gh()));
        Ok(found.map(|(name, source)| GitIdentity { repo: repo_key(repo), name, source }))
    };
    read().unwrap_or_else(|e| {
        log::warn!("utente git della cartella non letto: {}", without_output(&e));
        None
    })
}
