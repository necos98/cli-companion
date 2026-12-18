//! Comandi Tauri del collegamento. Le letture prendono una cartella, che puo' non essere ancora un
//! workspace; il collegamento lavora su un workspace gia' aggiunto.

use super::address::RemoteAddress;
use super::connect::INVALID_ACCOUNT;
use super::dto::{
    GhAccountList, GitAddressCheck, GitFolder, GitFolderLinks, GitHubRepositories, GitLinkOutcome, GitLinkRequest,
};
use super::env::WorkspaceEnv;
use super::operations::LinkOperations;
use super::{connect, github, state};
use crate::automation::{repo_dir, CancelFlag, TauriHost};
use crate::board::repo_key;
use crate::git::gh_accounts::GhAccounts;
use crate::git::gh_login::is_account;
use crate::git::pr_cache::{forget_repository, shared_cache};
use crate::git::workspace_identities::{IdentitySource, WorkspaceSource};
use crate::validate::normalize_repo;
use crate::workspaces::{unsaved_workspace, Workspace, WorkspaceStore, WORKSPACE_NOT_FOUND};
use tauri::{AppHandle, Manager};

fn workspace_of(folder: GitFolder) -> Result<Workspace, String> {
    unsaved_workspace(folder.kind, folder.path, folder.distro)
}

fn env_of(folder: GitFolder) -> Result<WorkspaceEnv, String> {
    Ok(WorkspaceEnv { ws: workspace_of(folder)?, cancel: CancelFlag::default() })
}

fn checked_account(account: &str) -> Result<&str, String> {
    is_account(account).then_some(account).ok_or_else(|| INVALID_ACCOUNT.to_string())
}

/// Il repository della cartella, o quelli che contiene, con `origin` e utente Git.
#[tauri::command]
pub async fn git_folder_links(app: AppHandle, folder: GitFolder) -> Result<GitFolderLinks, String> {
    crate::blocking(move || {
        let source = WorkspaceSource { ws: workspace_of(folder)?, host: TauriHost(app.clone()) };
        state::folder_links(&source, GhAccounts::shared())
    })
    .await
}

/// Gli account di GitHub CLI nell'ambiente della cartella.
#[tauri::command]
pub async fn git_link_accounts(folder: GitFolder) -> Result<GhAccountList, String> {
    crate::blocking(move || github::accounts(&env_of(folder)?)).await
}

/// I repository a cui un account puo' accedere.
#[tauri::command]
pub async fn git_link_repositories(folder: GitFolder, account: String) -> Result<GitHubRepositories, String> {
    crate::blocking(move || github::repositories(&env_of(folder)?, checked_account(&account)?)).await
}

/// L'account e le organizzazioni che possono possedere un repository nuovo.
#[tauri::command]
pub async fn git_link_owners(folder: GitFolder, account: String) -> Result<Vec<String>, String> {
    crate::blocking(move || github::owners(&env_of(folder)?, checked_account(&account)?)).await
}

/// Valida un indirizzo e propone l'account con cui usarlo.
#[tauri::command]
pub async fn git_link_check_address(folder: GitFolder, address: String) -> Result<GitAddressCheck, String> {
    crate::blocking(move || {
        let address = RemoteAddress::parse(&address)?;
        Ok(github::check_address(&env_of(folder)?, &address))
    })
    .await
}

/// Collega un repository del workspace (`"."` = la root) a uno esistente o a uno nuovo su GitHub.
#[tauri::command]
pub async fn git_link_connect(
    app: AppHandle,
    workspace_id: String,
    repo: String,
    request: GitLinkRequest,
) -> Result<GitLinkOutcome, String> {
    crate::blocking(move || {
        let repo = normalize_repo(&repo)?;
        let key = repo_key(repo.as_deref());
        let ws = app.state::<WorkspaceStore>().find(&workspace_id).ok_or_else(|| WORKSPACE_NOT_FOUND.to_string())?;
        let operations = app.state::<LinkOperations>();
        let running = operations.begin((workspace_id.clone(), key.clone()))?;
        let source = WorkspaceSource { ws: ws.clone(), host: TauriHost(app.clone()) };
        let detected = source.detected_repos()?;
        if repo.is_some() && !detected.contains(&key) {
            return Err("il repository non si trova più nel workspace".to_string());
        }
        let contains_repos = detected.iter().any(|r| *r != key);
        let dir = repo_dir(&ws, repo.as_deref());
        let env = WorkspaceEnv { ws, cancel: running.cancel.clone() };
        let outcome = connect::connect(&env, &dir, contains_repos, &request);
        // Anche dopo un errore: `origin` puo' essere gia' cambiato.
        forget_repository(shared_cache(), &workspace_id, &key);
        outcome
    })
    .await
}

/// Ferma il collegamento in corso di un repository, se ce n'e' uno. Risponde subito: l'esito arriva da
/// `git_link_connect`.
#[tauri::command]
pub async fn git_link_cancel(app: AppHandle, workspace_id: String, repo: String) -> Result<(), String> {
    let repo = normalize_repo(&repo)?;
    app.state::<LinkOperations>().cancel(&(workspace_id, repo_key(repo.as_deref())));
    Ok(())
}
