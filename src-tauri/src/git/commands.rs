//! Comandi Tauri di sola lettura sullo stato Git dei repository di un workspace.

use super::dto::{
    GitBranchList, GitCommit, GitCommitDetail, GitFileDiff, GitIdentity, GitLogFilter, GitPullRequestFilter,
    GitPullRequestsResult, GitStatusSummary,
};
use super::gh_accounts::GhAccounts;
use super::gh_login::LinkedGh;
use super::pr_cache::{cached_or_fetch, shared_cache};
use super::pull_requests::{link_tasks, TaskPrLink};
use super::runner::RepoRunner;
use super::workspace_identities::{workspace_identities, WorkspaceSource};
use super::{branches, commit, gh, log, status};
use crate::automation::{AutomationState, TauriHost};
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

/// Le identita' git del workspace: quella della root o, se la root non e' un repository, quelle dei
/// repository rilevati. Vuoto = nessun utente (cartella non git o identita' non configurata).
#[tauri::command]
pub async fn git_identities(app: AppHandle, workspace_id: String) -> Result<Vec<GitIdentity>, String> {
    crate::blocking(move || {
        let Target { ws, .. } = Target::resolve(&app, &workspace_id, None)?;
        workspace_identities(&WorkspaceSource { ws, host: TauriHost(app.clone()) }, GhAccounts::shared())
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

/// Diff unificato di un file in un commit, troncato se enorme. `old_path`: il
/// percorso di origine di un file rinominato (`GitFileChange::old_path`).
#[tauri::command]
pub async fn git_file_diff(
    app: AppHandle,
    workspace_id: String,
    repo: Option<String>,
    hash: String,
    path: String,
    old_path: Option<String>,
) -> Result<GitFileDiff, String> {
    crate::blocking(move || {
        let target = Target::resolve(&app, &workspace_id, repo.as_deref())?;
        commit::file_diff(&target.runner(), &hash, &path, old_path.as_deref())
    })
    .await
}

/// Pull request del repository (aperte, unite, chiuse) lette con GitHub CLI,
/// ciascuna collegata al task che l'ha aperta. `gh` assente, non autenticato o
/// un repository senza remote GitHub sono risposte tipizzate, non errori. Il
/// risultato resta in cache per poco: `refresh` forza la rilettura.
#[tauri::command]
pub async fn git_pull_requests(
    app: AppHandle,
    workspace_id: String,
    repo: Option<String>,
    state: GitPullRequestFilter,
    refresh: bool,
) -> Result<GitPullRequestsResult, String> {
    crate::blocking(move || {
        let target = Target::resolve(&app, &workspace_id, repo.as_deref())?;
        let key = (target.ws.id.clone(), crate::board::repo_key(target.repo.as_deref()), state);
        let listed =
            cached_or_fetch(shared_cache(), key, refresh, || gh::pull_requests(&LinkedGh(target.runner()), state))?;
        Ok(with_task_links(&app, &workspace_id, listed))
    })
    .await
}

/// Collega le pull request ai task del workspace. Si fa a ogni risposta, non
/// nella cache: i task cambiano piu' in fretta dell'elenco.
fn with_task_links(app: &AppHandle, workspace_id: &str, mut listed: GitPullRequestsResult) -> GitPullRequestsResult {
    if let GitPullRequestsResult::Ok { pull_requests } = &mut listed {
        let links = app.state::<AutomationState>().with_board_tasks(workspace_id, |tasks| {
            tasks
                .iter()
                .filter_map(|t| Some(TaskPrLink { task_id: t.id.clone(), pr_url: t.report()?.pr_url.clone()? }))
                .collect::<Vec<_>>()
        });
        link_tasks(pull_requests, &links);
    }
    listed
}
