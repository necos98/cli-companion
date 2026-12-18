//! Dalle cartelle lette sul disco ai progetti da proporre: via quelle gia' collegate a un
//! workspace (archiviati compresi), una nota su quelle che ne contengono uno piu' in basso.

use super::disk::{DiskFolder, DiskListing};
use crate::platform::{folder_key, is_inside_folder, wsl_to_windows_path, TargetKind};
use crate::workspaces::model::Workspace;
use serde::Serialize;
use std::collections::HashSet;
use ts_rs::TS;

/// Una cartella che si puo' aggiungere come workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct NewProject {
    pub name: String,
    pub path: String,
    pub git: bool,
    /// Una sua sottocartella e' gia' un workspace.
    pub contains_workspace: bool,
    /// Perche' non si e' potuto guardare dentro (`git` allora non e' noto).
    pub error: Option<String>,
}

/// L'esito della ricerca in una cartella, senza ordine. Con `error` l'elenco e' incompleto
/// o vuoto: cio' che si e' letto si propone comunque.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FolderScan {
    pub projects: Vec<NewProject>,
    pub error: Option<String>,
}

impl FolderScan {
    pub(super) fn failed(error: String) -> Self {
        Self { projects: Vec::new(), error: Some(error) }
    }
}

pub(super) fn new_projects(listing: DiskListing, workspaces: &[Workspace]) -> FolderScan {
    let linked: HashSet<String> = workspaces.iter().filter_map(host_key).collect();
    let projects = listing.folders.into_iter().filter_map(|folder| new_project(folder, &linked)).collect();
    FolderScan { projects, error: listing.error }
}

fn new_project(folder: DiskFolder, linked: &HashSet<String>) -> Option<NewProject> {
    let key = folder_key(&folder.path);
    if linked.contains(&key) {
        return None;
    }
    let contains_workspace = linked.iter().any(|ws| is_inside_folder(ws, &key));
    let DiskFolder { name, path, git, error } = folder;
    Some(NewProject { name, path, git, contains_workspace, error })
}

/// La cartella del workspace vista da questo sistema: un workspace WSL su `/mnt/c/...` e'
/// la stessa cartella di `C:\...`.
fn host_key(ws: &Workspace) -> Option<String> {
    match ws.kind {
        TargetKind::Windows => Some(folder_key(&ws.path)),
        TargetKind::Wsl => wsl_to_windows_path(ws.distro.as_deref()?, &ws.path).map(|path| folder_key(&path)),
    }
}

#[cfg(test)]
mod tests {
    use super::super::disk::read_folder;
    use super::*;
    use crate::files::testing::TempDir;

    fn folder(name: &str, git: bool) -> DiskFolder {
        DiskFolder { name: name.to_string(), path: format!("C:\\Projects\\{name}"), git, error: None }
    }

    fn ws(kind: TargetKind, path: &str) -> Workspace {
        let mut ws = Workspace::new(path.to_string(), path.to_string(), kind, path.to_string());
        ws.distro = (kind == TargetKind::Wsl).then(|| "Ubuntu".to_string());
        ws
    }

    fn names(scan: &FolderScan) -> Vec<&str> {
        scan.projects.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn linked_folders_are_left_out_however_they_are_written() {
        let folders = ["app", "archiviata", "wsl", "nuova"].map(|n| folder(n, true)).to_vec();
        let mut archived = ws(TargetKind::Windows, "c:/projects/ARCHIVIATA/");
        archived.archived = true;
        let linked =
            [ws(TargetKind::Windows, "C:\\Projects\\App"), archived, ws(TargetKind::Wsl, "/mnt/c/Projects/wsl")];
        let scan = new_projects(DiskListing { folders, error: None }, &linked);
        assert_eq!(names(&scan), ["nuova"]);
    }

    #[test]
    fn a_folder_created_on_disk_is_proposed_until_it_is_added() {
        let dir = TempDir::new("disc-cycle");
        let search = |list: &[Workspace]| new_projects(read_folder(dir.path()), list);
        assert_eq!(search(&[]), FolderScan { projects: vec![], error: None });
        dir.write("nuovo/.git/HEAD", b"ref: refs/heads/main");
        let found = search(&[]);
        assert_eq!(names(&found), ["nuovo"]);
        assert!(found.projects[0].git);
        assert_eq!(search(&[ws(TargetKind::Windows, &found.projects[0].path)]).projects, []);
    }

    #[test]
    fn a_folder_with_a_workspace_deeper_is_proposed_with_a_note() {
        let folders = vec![folder("clienti", false), folder("cli", false)];
        let linked = [ws(TargetKind::Windows, "C:\\Projects\\Clienti\\rossi\\sito")];
        let scan = new_projects(DiskListing { folders, error: None }, &linked);
        let notes: Vec<_> = scan.projects.iter().map(|p| (p.name.as_str(), p.contains_workspace)).collect();
        assert_eq!(notes, [("clienti", true), ("cli", false)]);
    }

    #[test]
    fn a_partial_error_keeps_what_was_read() {
        let mut locked = folder("chiusa", false);
        locked.error = Some("accesso negato".to_string());
        let listing = DiskListing { folders: vec![locked, folder("ok", true)], error: Some("incompleto".to_string()) };
        let scan = new_projects(listing, &[]);
        assert_eq!(names(&scan), ["chiusa", "ok"]);
        assert_eq!(scan.projects[0].error.as_deref(), Some("accesso negato"));
        assert_eq!(scan.error.as_deref(), Some("incompleto"));
    }
}
