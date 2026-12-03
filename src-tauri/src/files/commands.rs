//! Comandi Tauri della tab File: risolvono workspace e radice, validano i percorsi
//! e delegano. Nessuno scrive sul disco.

use super::dto::{FilesContent, FilesGitStatus, FilesListing, FilesOpenAction, FilesRoot};
use super::fs::{for_workspace, FileSystem};
use super::root::{task_worktree, Root};
use super::{content, list, open, path, status};
use crate::automation::{AutomationState, Host, TauriHost};
use crate::git::runner::RepoRunner;
use crate::workspaces::{Workspace, WorkspaceStore, WORKSPACE_NOT_FOUND};
use tauri::{AppHandle, Manager};

fn workspace(app: &AppHandle, workspace_id: &str) -> Result<Workspace, String> {
    app.state::<WorkspaceStore>().find(workspace_id).ok_or_else(|| WORKSPACE_NOT_FOUND.to_string())
}

/// La radice sfogliata: un repository configurato o rilevato del workspace, oppure il
/// worktree di un task, che si cerca fra i task della board del workspace.
fn root(app: &AppHandle, ws: &Workspace, fs: &dyn FileSystem, root: &FilesRoot) -> Result<Root, String> {
    let detected_repos = || TauriHost(app.clone()).list_repos(ws);
    let worktree_of =
        |task_id: &str| app.state::<AutomationState>().with_board_tasks(&ws.id, |tasks| task_worktree(tasks, task_id));
    Root::resolve(ws, fs, root, detected_repos, worktree_of)
}

/// Il contenuto di una cartella: cartelle prima, poi file. Le voci ignorate da git (o,
/// fuori da un repository, le cartelle nascoste e `node_modules`) si omettono, salvo
/// `show_ignored`. `.git` e `.worktrees` non compaiono mai.
#[tauri::command]
pub async fn files_list(
    app: AppHandle,
    workspace_id: String,
    root: FilesRoot,
    rel_dir: String,
    show_ignored: bool,
) -> Result<FilesListing, String> {
    crate::blocking(move || {
        let ws = workspace(&app, &workspace_id)?;
        let rel = path::rel_dir(&rel_dir, ws.kind)?;
        let fs = for_workspace(&ws)?;
        let root = self::root(&app, &ws, fs.as_ref(), &root)?;
        let git = RepoRunner::at(ws.clone(), root.dir.clone());
        list::list_directory(fs.as_ref(), &git, &root, &rel, show_ignored)
    })
    .await
}

/// Il testo di un file (fino a 1 MiB); un file binario o troppo grande risponde senza testo.
#[tauri::command]
pub async fn files_read(
    app: AppHandle,
    workspace_id: String,
    root: FilesRoot,
    rel_path: String,
) -> Result<FilesContent, String> {
    crate::blocking(move || {
        let ws = workspace(&app, &workspace_id)?;
        let rel = path::rel_path(&rel_path, ws.kind)?;
        let fs = for_workspace(&ws)?;
        let root = self::root(&app, &ws, fs.as_ref(), &root)?;
        content::read_file(fs.as_ref(), &root, &rel)
    })
    .await
}

/// I percorsi cambiati rispetto a HEAD nella radice. Una cartella non git risponde `is_repo: false`.
#[tauri::command]
pub async fn files_git_status(app: AppHandle, workspace_id: String, root: FilesRoot) -> Result<FilesGitStatus, String> {
    crate::blocking(move || {
        let ws = workspace(&app, &workspace_id)?;
        let root = self::root(&app, &ws, for_workspace(&ws)?.as_ref(), &root)?;
        status::git_status(&RepoRunner::at(ws, root.dir))
    })
    .await
}

/// Apre un file (con l'applicazione predefinita) o una cartella in Esplora risorse, oppure
/// ne mostra il percorso selezionato. Si aprono solo i tipi di file visualizzabili (vedi
/// `viewable`): gli altri si possono solo mostrare.
#[tauri::command]
pub async fn files_open(
    app: AppHandle,
    workspace_id: String,
    root: FilesRoot,
    rel_path: String,
    action: FilesOpenAction,
) -> Result<(), String> {
    crate::blocking(move || {
        let ws = workspace(&app, &workspace_id)?;
        let rel = path::rel_path(&rel_path, ws.kind)?;
        let fs = for_workspace(&ws)?;
        let root = self::root(&app, &ws, fs.as_ref(), &root)?;
        let request = open::plan_open(fs.as_ref(), &root, &ws.target()?, &rel, action)?;
        open::launch(&request)
    })
    .await
}
