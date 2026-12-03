//! Comandi Tauri di sola lettura sullo stato Git dei repository di un workspace.

use super::dto::{GitBranchList, GitCommit, GitCommitDetail, GitFileDiff, GitLogFilter, GitStatusSummary};
use super::runner::RepoRunner;
use super::{branches, commit, log, status};
use crate::validate::normalize_repo;
use crate::workspaces::{Workspace, WorkspaceStore, WORKSPACE_NOT_FOUND};
use tauri::{AppHandle, Manager};

/// Workspace e repository richiesti, validati: `repo` assente o `"."` e' la root.
struct Target {
    ws: Workspace,
    repo: Option<String>,
}

impl Target {
    fn resolve(app: &AppHandle, workspace_id: &str, repo: Option<&str>) -> Result<Self, String> {
        let repo = repo.map(normalize_repo).transpose()?.flatten();
        let ws = app.state::<WorkspaceStore>().find(workspace_id).ok_or_else(|| WORKSPACE_NOT_FOUND.to_string())?;
        Ok(Self { ws, repo })
    }

    /// `base_branch` configurato per il repository.
    fn configured_base(&self) -> Option<String> {
        let key = crate::board::repo_key(self.repo.as_deref());
        self.ws.repos.get(&key).and_then(|c| c.base_branch.clone())
    }

    fn runner(self) -> RepoRunner {
        RepoRunner::new(self.ws, self.repo.as_deref())
    }
}

/// Stato del checkout principale. Una cartella non git risponde `is_repo: false`.
#[tauri::command]
pub async fn git_status_summary(
    app: AppHandle,
    workspace_id: String,
    repo: Option<String>,
) -> Result<GitStatusSummary, String> {
    crate::blocking(move || {
        let target = Target::resolve(&app, &workspace_id, repo.as_deref())?;
        status::status_summary(&target.runner())
    })
    .await
}

/// Una pagina di storia (`limit` al massimo 200).
#[tauri::command]
pub async fn git_log(
    app: AppHandle,
    workspace_id: String,
    repo: Option<String>,
    filter: GitLogFilter,
    skip: u32,
    limit: u32,
) -> Result<Vec<GitCommit>, String> {
    crate::blocking(move || {
        let target = Target::resolve(&app, &workspace_id, repo.as_deref())?;
        log::log(&target.runner(), &filter, skip, limit)
    })
    .await
}

/// Branch locali e remoti, con lo scarto dal branch base del repository.
#[tauri::command]
pub async fn git_branches(app: AppHandle, workspace_id: String, repo: Option<String>) -> Result<GitBranchList, String> {
    crate::blocking(move || {
        let target = Target::resolve(&app, &workspace_id, repo.as_deref())?;
        let base = target.configured_base();
        branches::branches(&target.runner(), base.as_deref())
    })
    .await
}

/// Messaggio e file toccati da un commit.
#[tauri::command]
pub async fn git_commit_detail(
    app: AppHandle,
    workspace_id: String,
    repo: Option<String>,
    hash: String,
) -> Result<GitCommitDetail, String> {
    crate::blocking(move || {
        let target = Target::resolve(&app, &workspace_id, repo.as_deref())?;
        commit::commit_detail(&target.runner(), &hash)
    })
    .await
}

/// Diff unificato di un file in un commit, troncato se enorme.
#[tauri::command]
pub async fn git_file_diff(
    app: AppHandle,
    workspace_id: String,
    repo: Option<String>,
    hash: String,
    path: String,
) -> Result<GitFileDiff, String> {
    crate::blocking(move || {
        let target = Target::resolve(&app, &workspace_id, repo.as_deref())?;
        commit::file_diff(&target.runner(), &hash, &path)
    })
    .await
}
