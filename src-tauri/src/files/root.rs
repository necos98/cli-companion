//! La radice sfogliata (checkout di un repository o worktree di un task) e la
//! localizzazione di un percorso relativo al suo interno.

use super::dto::FilesRoot;
use super::fs::FileSystem;
use super::path::segments_within;
use crate::automation::{join_path, path_exists_real, repo_dir};
use crate::board::Task;
use crate::platform::TargetKind;
use crate::validate::normalize_repo;
use crate::workspaces::Workspace;
use std::path::Path;

/// Cartella radice, assoluta nell'ambiente del workspace (Windows o distro WSL).
pub struct Root {
    pub kind: TargetKind,
    pub dir: String,
}

/// Un percorso risolto dentro la radice.
#[derive(Debug, PartialEq, Eq)]
pub struct Located {
    /// Percorso reale (symlink risolti), assoluto.
    pub path: String,
    /// Segmenti reali sotto la radice: sono quelli che conoscono git e le regole di esclusione.
    pub rel: Vec<String>,
}

impl Root {
    /// Risolve `root` per il workspace. `worktree_of` risponde con il percorso del
    /// worktree del task (vedi `task_worktree`); la cartella deve esistere ancora.
    pub fn resolve(
        ws: &Workspace,
        root: &FilesRoot,
        worktree_of: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Self, String> {
        let dir = match root {
            FilesRoot::Repo { repo } => repo_root(ws, repo)?,
            FilesRoot::Task { task_id } => worktree_of(task_id)?,
        };
        if !path_exists_real(ws, &dir) {
            return Err(format!("la cartella non esiste: {dir}"));
        }
        Ok(Self { kind: ws.kind, dir })
    }

    /// Risolve `rel` (gia' validato) sotto la radice e verifica che il risultato
    /// reale resti dentro la radice reale: un symlink che esce e' un errore. Fra questo
    /// controllo e l'uso del percorso un altro processo potrebbe sostituire un
    /// componente con un link: la finestra e' accettata, la tab legge soltanto.
    pub fn locate(&self, fs: &dyn FileSystem, rel: &[&str]) -> Result<Located, String> {
        let target = if rel.is_empty() { self.dir.clone() } else { join_path(self.kind, &self.dir, &rel.join("/")) };
        let (root_real, target_real) = fs.canonicalize(&self.dir, &target)?;
        let rel = segments_within(Path::new(&root_real), Path::new(&target_real))?;
        Ok(Located { path: target_real, rel })
    }
}

/// Cartella del repository `repo` del workspace (`"."` = root del workspace).
fn repo_root(ws: &Workspace, repo: &str) -> Result<String, String> {
    Ok(repo_dir(ws, normalize_repo(repo)?.as_deref()))
}

/// Percorso del worktree del task `task_id` fra i task della board: il task deve
/// esistere ed avere un worktree (un task in modalita' libera non ne ha).
pub fn task_worktree(tasks: &[Task], task_id: &str) -> Result<String, String> {
    let task = tasks.iter().find(|t| t.id == task_id).ok_or_else(|| format!("task non trovato: {task_id}"))?;
    task.worktree.as_ref().map(|w| w.path.clone()).ok_or_else(|| format!("il task {task_id} non ha un worktree"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::WorktreeInfo;
    use crate::files::testing::FakeFileSystem;

    fn task(id: &str, worktree: Option<&str>) -> Task {
        let worktree = worktree.map(|p| WorktreeInfo {
            path: p.to_string(),
            branch: format!("task/{id}"),
            base: "main".to_string(),
            setup_done: true,
        });
        let mut task = Task::default();
        task.id = id.to_string();
        task.worktree = worktree;
        task
    }

    fn root(kind: TargetKind, dir: &str) -> Root {
        Root { kind, dir: dir.to_string() }
    }

    #[test]
    fn a_task_root_is_its_worktree() {
        let tasks = [task("t1", Some("C:\\p\\.worktrees\\t1")), task("t2", None)];
        assert_eq!(task_worktree(&tasks, "t1").unwrap(), "C:\\p\\.worktrees\\t1");
    }

    #[test]
    fn an_unknown_task_or_one_without_worktree_is_an_error() {
        let tasks = [task("t1", Some("C:\\p\\.worktrees\\t1")), task("t2", None)];
        assert_eq!(task_worktree(&tasks, "nope").unwrap_err(), "task non trovato: nope");
        assert_eq!(task_worktree(&tasks, "t2").unwrap_err(), "il task t2 non ha un worktree");
        assert!(task_worktree(&[], "t1").is_err(), "board vuota");
    }

    #[test]
    fn a_repo_root_is_validated_and_joined_to_the_workspace() {
        let windows = Workspace::new("a".into(), "a".into(), TargetKind::Windows, "C:\\proj".into());
        assert_eq!(repo_root(&windows, ".").unwrap(), "C:\\proj");
        assert_eq!(repo_root(&windows, "apps/web").unwrap(), "C:\\proj\\apps\\web");
        let wsl = Workspace::new("b".into(), "b".into(), TargetKind::Wsl, "/home/me".into());
        assert_eq!(repo_root(&wsl, "./svc/").unwrap(), "/home/me/svc");
        for bad in ["", "../x", "/etc", "C:\\x"] {
            assert!(repo_root(&wsl, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn locate_returns_the_real_path_and_its_segments_under_the_root() {
        let fs = FakeFileSystem::default().link("/r/lnk", "/r/src/real");
        let found = root(TargetKind::Wsl, "/r").locate(&fs, &["lnk", "a.rs"]).unwrap();
        assert_eq!(
            found,
            Located { path: "/r/src/real/a.rs".into(), rel: vec!["src".into(), "real".into(), "a.rs".into()] }
        );
        let at_root = root(TargetKind::Wsl, "/r").locate(&fs, &[]).unwrap();
        assert_eq!(at_root, Located { path: "/r".into(), rel: Vec::new() });
    }

    #[test]
    fn locate_joins_with_the_separator_of_the_environment() {
        let fs = FakeFileSystem::default();
        let found = root(TargetKind::Windows, "C:\\p").locate(&fs, &["a", "b.txt"]);
        assert_eq!(fs.canonicalized(), [("C:\\p".to_string(), "C:\\p\\a\\b.txt".to_string())]);
        assert!(found.is_ok());
        root(TargetKind::Wsl, "/p").locate(&fs, &["a", "b.txt"]).unwrap();
        assert_eq!(fs.canonicalized()[1].1, "/p/a/b.txt");
    }

    #[test]
    fn a_symlink_leaving_the_root_is_refused() {
        let fs = FakeFileSystem::default().link("/r/out", "/etc").link("/r/up", "/r/../secret");
        for rel in [vec!["out"], vec!["out", "passwd"], vec!["up"]] {
            assert!(root(TargetKind::Wsl, "/r").locate(&fs, &rel).is_err(), "{rel:?}");
        }
    }

    #[test]
    fn a_symlink_into_a_service_folder_is_refused() {
        let fs = FakeFileSystem::default().link("/r/sneaky", "/r/.git");
        assert!(root(TargetKind::Wsl, "/r").locate(&fs, &["sneaky", "config"]).is_err());
    }

    #[test]
    fn a_missing_path_is_an_error() {
        let fs = FakeFileSystem::default().missing("/r/gone");
        assert!(root(TargetKind::Wsl, "/r").locate(&fs, &["gone"]).is_err());
    }
}
