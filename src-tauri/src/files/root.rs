//! La radice sfogliata (checkout di un repository o worktree di un task) e la
//! localizzazione di un percorso relativo al suo interno.

use super::dto::FilesRoot;
use super::fs::FileSystem;
use super::path::{is_service_name, segments_within};
use crate::automation::{join_path, repo_dir};
use crate::board::Task;
use crate::platform::TargetKind;
use crate::validate::{clip, normalize_repo};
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
    /// Risolve `root` per il workspace. Un repository deve essere la root (`"."`), uno
    /// configurato nel workspace o uno di quelli che risponde `detected_repos` (vedi
    /// `Host::list_repos`, chiamato solo se serve), e la sua cartella reale deve stare
    /// dentro quella reale del workspace. `worktree_of` risponde con il percorso del
    /// worktree del task (vedi `task_worktree`), che e' la radice. La cartella deve esistere.
    pub fn resolve(
        ws: &Workspace,
        fs: &dyn FileSystem,
        root: &FilesRoot,
        detected_repos: impl FnOnce() -> Result<Vec<String>, String>,
        worktree_of: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Self, String> {
        let dir = match root {
            FilesRoot::Repo { repo } => {
                let repo = browsable_repo(ws, repo, detected_repos)?;
                let dir = repo_dir(ws, repo.as_deref());
                ensure_inside_workspace(ws, fs, &dir)?;
                dir
            }
            FilesRoot::Task { task_id } => {
                let dir = worktree_of(task_id)?;
                fs.canonicalize(&dir, &dir).map_err(|e| unreachable_dir(&e))?;
                dir
            }
        };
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

/// Il repository `repo` normalizzato (`None` = la root del workspace), se si puo'
/// sfogliare: mai una cartella di servizio (`.git`, `.worktrees`, a qualunque livello),
/// e soltanto un repository configurato o rilevato del workspace.
fn browsable_repo(
    ws: &Workspace,
    repo: &str,
    detected_repos: impl FnOnce() -> Result<Vec<String>, String>,
) -> Result<Option<String>, String> {
    let Some(repo) = normalize_repo(repo)? else { return Ok(None) };
    if repo.split('/').any(is_service_name) {
        return Err(format!("repository non consentito: {}", clip(&repo)));
    }
    if ws.repos.contains_key(&repo) {
        return Ok(Some(repo));
    }
    let detected = detected_repos().map_err(|e| format!("impossibile rilevare i repository del workspace: {e}"))?;
    if detected.contains(&repo) {
        Ok(Some(repo))
    } else {
        Err(format!("il repository non appartiene al workspace: {}", clip(&repo)))
    }
}

/// La cartella reale di `dir` sta dentro quella reale del workspace e non passa da una
/// cartella di servizio: un repository che e' un link (o una junction) verso fuori e' un errore.
fn ensure_inside_workspace(ws: &Workspace, fs: &dyn FileSystem, dir: &str) -> Result<(), String> {
    let (ws_real, dir_real) = fs.canonicalize(&ws.path, dir).map_err(|e| unreachable_dir(&e))?;
    segments_within(Path::new(&ws_real), Path::new(&dir_real))
        .map(drop)
        .map_err(|_| format!("il repository punta fuori dal workspace o in una cartella di servizio: {dir}"))
}

fn unreachable_dir(cause: &str) -> String {
    format!("la cartella non esiste o non e' raggiungibile: {cause}")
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
    use crate::workspaces::RepoConfig;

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

    fn workspace(kind: TargetKind, path: &str, registered: &[&str]) -> Workspace {
        let mut ws = Workspace::new("w".into(), "w".into(), kind, path.into());
        ws.repos = registered.iter().map(|r| (r.to_string(), RepoConfig::default())).collect();
        ws
    }

    fn resolve_repo(ws: &Workspace, fs: &FakeFileSystem, repo: &str, detected: &[&str]) -> Result<String, String> {
        let detected = || Ok(detected.iter().map(ToString::to_string).collect());
        let no_task = |_: &str| -> Result<String, String> { panic!("nessun task") };
        Root::resolve(ws, fs, &FilesRoot::Repo { repo: repo.into() }, detected, no_task).map(|r| r.dir)
    }

    #[test]
    #[cfg(windows)] // fixture con path Windows (C:\) e std::path
    fn the_workspace_root_and_its_known_repos_are_browsable() {
        let fs = FakeFileSystem::default();
        let windows = workspace(TargetKind::Windows, "C:\\proj", &["libs/core"]);
        assert_eq!(resolve_repo(&windows, &fs, ".", &[]).unwrap(), "C:\\proj");
        assert_eq!(resolve_repo(&windows, &fs, "apps/web", &["apps/web"]).unwrap(), "C:\\proj\\apps\\web");
        assert_eq!(resolve_repo(&windows, &fs, "libs\\core", &[]).unwrap(), "C:\\proj\\libs\\core");
        let wsl = workspace(TargetKind::Wsl, "/home/me", &[]);
        assert_eq!(resolve_repo(&wsl, &fs, "./svc/", &["svc"]).unwrap(), "/home/me/svc");
    }

    #[test]
    fn detection_runs_only_for_a_repo_that_is_not_registered() {
        let fs = FakeFileSystem::default();
        let ws = workspace(TargetKind::Wsl, "/p", &["api"]);
        let failing = || Err("wsl down".to_string());
        let no_task = |_: &str| -> Result<String, String> { panic!("nessun task") };
        assert!(Root::resolve(&ws, &fs, &FilesRoot::Repo { repo: "api".into() }, failing, no_task).is_ok());
        let err = Root::resolve(&ws, &fs, &FilesRoot::Repo { repo: "web".into() }, failing, no_task).err().unwrap();
        assert!(err.contains("wsl down"), "{err}");
    }

    #[test]
    fn a_malformed_repo_is_refused() {
        let ws = workspace(TargetKind::Wsl, "/home/me", &[]);
        for bad in ["", "../x", "/etc", "C:\\x", "a/../b"] {
            assert!(resolve_repo(&ws, &FakeFileSystem::default(), bad, &[bad]).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_service_folder_is_never_a_repo_even_if_registered_or_detected() {
        let fs = FakeFileSystem::default();
        for bad in [".git", "x/.git", ".worktrees/t2", ".GIT", ".git.", "apps/.Worktrees /t1", ".worktrees"] {
            let ws = workspace(TargetKind::Windows, "C:\\p", &[bad]);
            let err = resolve_repo(&ws, &fs, bad, &[bad]).unwrap_err();
            assert!(err.starts_with("repository non consentito"), "{bad}: {err}");
        }
    }

    #[test]
    fn a_folder_that_is_neither_registered_nor_detected_is_refused() {
        let ws = workspace(TargetKind::Wsl, "/p", &["api"]);
        let err = resolve_repo(&ws, &FakeFileSystem::default(), "secrets", &["web"]).unwrap_err();
        assert_eq!(err, "il repository non appartiene al workspace: secrets");
        assert!(resolve_repo(&ws, &FakeFileSystem::default(), "API", &["web"]).is_err(), "le maiuscole contano");
    }

    #[test]
    fn a_repo_linked_out_of_the_workspace_or_into_a_service_folder_is_refused() {
        let fs = FakeFileSystem::default().link("/p/out", "/").link("/p/side", "/p2").link("/p/sneaky", "/p/.git");
        let ws = workspace(TargetKind::Wsl, "/p", &[]);
        for repo in ["out", "side", "sneaky"] {
            let err = resolve_repo(&ws, &fs, repo, &[repo]).unwrap_err();
            assert!(err.starts_with("il repository punta fuori dal workspace"), "{repo}: {err}");
        }
        let inside = FakeFileSystem::default().link("/p/web", "/p/apps/web");
        assert_eq!(resolve_repo(&ws, &inside, "web", &["web"]).unwrap(), "/p/web");
    }

    #[test]
    fn a_workspace_reached_through_a_link_still_contains_its_repos() {
        let fs = FakeFileSystem::default().link("/home/me/proj", "/mnt/data/proj");
        let ws = workspace(TargetKind::Wsl, "/home/me/proj", &[]);
        assert_eq!(resolve_repo(&ws, &fs, "api", &["api"]).unwrap(), "/home/me/proj/api");
    }

    #[test]
    fn a_missing_root_is_an_error() {
        let fs = FakeFileSystem::default().missing("/p/gone").missing("/p/.worktrees/t1");
        let ws = workspace(TargetKind::Wsl, "/p", &[]);
        assert!(resolve_repo(&ws, &fs, "gone", &["gone"]).unwrap_err().starts_with("la cartella non esiste"));
        let no_repos = || -> Result<Vec<String>, String> { panic!("non serve") };
        let task = FilesRoot::Task { task_id: "t1".into() };
        let worktree = |_: &str| Ok("/p/.worktrees/t1".to_string());
        assert!(Root::resolve(&ws, &fs, &task, no_repos, worktree).is_err());
    }

    #[test]
    fn a_task_root_is_its_worktree_even_under_the_service_folder() {
        let ws = workspace(TargetKind::Wsl, "/p", &[]);
        let no_repos = || -> Result<Vec<String>, String> { panic!("non serve") };
        let worktree = |id: &str| Ok(format!("/p/.worktrees/{id}"));
        let task = FilesRoot::Task { task_id: "t1".into() };
        let root = Root::resolve(&ws, &FakeFileSystem::default(), &task, no_repos, worktree).unwrap();
        assert_eq!(root.dir, "/p/.worktrees/t1");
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
    #[cfg(windows)] // fixture con path Windows (C:\) e std::path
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
