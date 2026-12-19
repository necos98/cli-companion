//! Il collegamento provato con git vero e repository locali: `https://github.com/` porta a una cartella
//! temporanea e GitHub e' un `gh` finto.

use crate::automation::{CancelFlag, GitOut};
use crate::files::FileSystem;
use crate::git::link::dto::{GitLinkRequest, GitLinkTarget};
use crate::git::link::env::{FolderState, LinkEnv, WorkspaceEnv};
use crate::git::runner::GitRunner;
use crate::git::temp_repo::{path_str, TempRepo};
use crate::platform::TargetKind;
use crate::workspaces::Workspace;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Duration;

pub const APP: &str = "octo/app";
pub const APP_URL: &str = "https://github.com/octo/app.git";
const TIMED_OUT: &str = "gh repo create: timed out after 120 s";

/// Comandi e opzioni che un collegamento non deve mai usare.
const FORBIDDEN_GIT: [&str; 11] =
    ["checkout", "switch", "restore", "reset", "clean", "stash", "commit", "push", "--global", "--system", "--force"];
const FORBIDDEN_GH_AUTH: [&str; 5] = ["switch", "login", "logout", "setup-git", "refresh"];

pub fn done(stdout: &str) -> GitOut {
    GitOut { ok: true, stdout: stdout.into(), stderr: String::new(), truncated: false }
}

pub fn failed(stderr: &str) -> GitOut {
    GitOut { ok: false, stdout: String::new(), stderr: stderr.into(), truncated: false }
}

pub struct Hosted {
    pub private: bool,
    /// Chi lo vede, e se puo' fare push.
    pub access: Vec<(&'static str, bool)>,
}

/// Come va a finire `gh repo create`.
#[derive(Clone, Copy)]
pub enum CreateReply {
    Created,
    /// Il repository nasce, ma la risposta non arriva.
    CreatedWithoutReply,
    Failed(&'static str),
}

/// Una chiamata a `gh`: l'account e gli argomenti.
type GhCall = (Option<String>, Vec<String>);

pub struct TestEnv {
    real: WorkspaceEnv,
    /// La cartella con i repository `proprietario/nome.git`.
    pub github: TempRepo,
    pub hosted: RefCell<HashMap<String, Hosted>>,
    pub create_reply: Cell<CreateReply>,
    /// Risposte fisse di `gh`, per inizio del percorso dell'API o del comando.
    replies: RefCell<Vec<(String, Result<GitOut, String>)>>,
    pub gh_calls: RefCell<Vec<GhCall>>,
    /// Il comando git che fallisce, con il suo errore.
    pub failing_git: Cell<Option<(&'static str, &'static str)>>,
    /// Il comando git durante il quale l'utente annulla.
    pub cancel_during: Cell<Option<&'static str>>,
}

impl TestEnv {
    pub fn new(folder: &TempRepo) -> Self {
        let ws = Workspace::new("ws".into(), "ws".into(), TargetKind::Windows, path_str(&folder.dir));
        Self {
            real: WorkspaceEnv { ws, cancel: CancelFlag::default() },
            github: TempRepo::folder("github"),
            hosted: RefCell::default(),
            create_reply: Cell::new(CreateReply::Created),
            replies: RefCell::default(),
            gh_calls: RefCell::default(),
            failing_git: Cell::new(None),
            cancel_during: Cell::new(None),
        }
    }

    /// Un repository vuoto su GitHub, che `octo` puo' usare.
    pub fn host(&self, full_name: &str, private: bool) {
        self.github.git(&["init", "-q", "--bare", "-b", "main", &format!("{full_name}.git")]);
        self.hosted.borrow_mut().insert(full_name.into(), Hosted { private, access: vec![("octo", true)] });
    }

    /// Un repository privato su GitHub con un commit che contiene `files`; risponde con l'hash.
    pub fn host_with(&self, full_name: &str, files: &[(&str, &str)]) -> String {
        self.host(full_name, true);
        let author = TempRepo::init("author");
        for (path, content) in files {
            author.write(path, content.as_bytes());
        }
        let hash = author.commit_all("storia remota");
        self.push(&author, full_name);
        hash
    }

    /// Un repository privato su GitHub che contiene solo il collegamento simbolico `link` verso `target`.
    /// Si scrive nell'indice, senza estrarlo: cosi' nasce anche dove il disco non ha collegamenti.
    pub fn host_with_link(&self, full_name: &str, link: &str, target: &str) {
        self.host(full_name, true);
        let author = TempRepo::init("author");
        author.write("target", target.as_bytes());
        let blob = author.git(&["hash-object", "-w", "target"]);
        author.git(&["update-index", "--add", "--cacheinfo", &format!("120000,{blob},{link}")]);
        author.git(&["commit", "-q", "-m", "collegamento"]);
        self.push(&author, full_name);
    }

    fn push(&self, author: &TempRepo, full_name: &str) {
        author.git(&["push", "-q", &path_str(&self.github.dir.join(format!("{full_name}.git"))), "main"]);
    }

    pub fn reply(&self, prefix: &str, reply: Result<GitOut, String>) {
        self.replies.borrow_mut().push((prefix.into(), reply));
    }

    /// Quante volte si e' chiesto di creare un repository.
    pub fn creations(&self) -> usize {
        self.gh_calls.borrow().iter().filter(|(_, args)| args[..2] == ["repo", "create"]).count()
    }

    fn find(&self, account: &str, full_name: &str) -> GitOut {
        let hosted = self.hosted.borrow();
        let visible = hosted.get(full_name).and_then(|repo| {
            let can_push = repo.access.iter().find(|(login, _)| *login == account)?.1;
            Some(serde_json::json!({ "full_name": full_name, "private": repo.private, "can_push": can_push }))
        });
        visible.map_or_else(|| failed("gh: Not Found (HTTP 404)"), |json| done(&json.to_string()))
    }

    fn create(&self, full_name: &str, visibility: &str) -> Result<GitOut, String> {
        assert!(matches!(visibility, "--private" | "--public"), "{visibility}");
        if let CreateReply::Failed(stderr) = self.create_reply.get() {
            return Ok(failed(stderr));
        }
        assert!(!self.hosted.borrow().contains_key(full_name), "creato due volte");
        self.host(full_name, visibility == "--private");
        match self.create_reply.get() {
            CreateReply::CreatedWithoutReply => Err(TIMED_OUT.into()),
            _ => Ok(done(&format!("https://github.com/{full_name}\n"))),
        }
    }
}

impl LinkEnv for TestEnv {
    fn reader(&self, dir: &str) -> Box<dyn GitRunner + '_> {
        self.real.reader(dir)
    }

    fn git(&self, dir: &str, args: &[&str], timeout: Duration) -> Result<GitOut, String> {
        assert!(!args.iter().any(|a| FORBIDDEN_GIT.contains(a)), "comando vietato: git {args:?}");
        if self.cancel_during.get().is_some_and(|command| args.contains(&command)) {
            self.real.cancel.cancel();
        }
        if let Some((_, stderr)) = self.failing_git.get().filter(|(command, _)| args.contains(command)) {
            return Ok(failed(stderr));
        }
        let base = path_str(&self.github.dir).replace('\\', "/");
        let redirect = format!("url.{base}/.insteadOf=https://github.com/");
        self.real.git(dir, &[&["-c", redirect.as_str()], args].concat(), timeout)
    }

    fn gh(&self, account: Option<&str>, args: &[&str]) -> Result<GitOut, String> {
        assert!(args[0] != "auth" || !FORBIDDEN_GH_AUTH.contains(&args[1]), "comando vietato: gh {args:?}");
        assert!(!["--show-token", "--push", "--source"].iter().any(|a| args.contains(a)), "gh {args:?}");
        self.gh_calls.borrow_mut().push((account.map(str::to_string), args.iter().map(ToString::to_string).collect()));
        // `gh api --hostname github.com <percorso> ...`
        let subject = if args[0] == "api" { args[3].to_string() } else { args.join(" ") };
        if let Some((_, reply)) = self.replies.borrow().iter().find(|(prefix, _)| subject.starts_with(prefix)) {
            return reply.clone();
        }
        match (args, subject.strip_prefix("repos/")) {
            (["repo", "create", full_name, visibility], _) => self.create(full_name, visibility),
            (_, Some(full_name)) => Ok(self.find(account.expect("un account"), full_name)),
            _ => panic!("chiamata gh inattesa: {args:?}"),
        }
    }

    fn join(&self, dir: &str, name: &str) -> String {
        self.real.join(dir, name)
    }

    fn neutral_dir(&self) -> String {
        self.real.neutral_dir()
    }

    fn disk(&self) -> Result<Box<dyn FileSystem + '_>, String> {
        self.real.disk()
    }

    fn exists(&self, path: &str) -> bool {
        self.real.exists(path)
    }

    fn folder_state(&self, path: &str) -> Result<FolderState, String> {
        self.real.folder_state(path)
    }

    fn create_dirs(&self, path: &str) -> Result<(), String> {
        self.real.create_dirs(path)
    }

    fn remove_empty_dir(&self, path: &str) -> Result<(), String> {
        self.real.remove_empty_dir(path)
    }

    fn move_new(&self, from: &str, to: &str) -> Result<(), String> {
        self.real.move_new(from, to)
    }

    fn remove_dir(&self, path: &str) -> Result<(), String> {
        self.real.remove_dir(path)
    }

    fn cancelled(&self) -> bool {
        self.real.cancelled()
    }
}

/// Ogni file della cartella (tranne `.git`) con il suo contenuto.
pub fn files(folder: &TempRepo) -> BTreeMap<String, Vec<u8>> {
    fn collect(root: &Path, dir: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path_str(path.strip_prefix(root).unwrap()).replace('\\', "/");
            if name == ".git" {
                continue;
            }
            if path.is_dir() {
                found.insert(format!("{name}/"), Vec::new());
                collect(root, &path, found);
            } else {
                found.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut found = BTreeMap::new();
    collect(&folder.dir, &folder.dir, &mut found);
    found
}

pub fn existing(address: &str, account: Option<&str>) -> GitLinkRequest {
    let target = GitLinkTarget::Existing { address: address.into(), account: account.map(str::to_string) };
    GitLinkRequest { target, replace: None }
}

/// La creazione di `APP`, privato, con l'account `octo`.
pub fn create_app() -> GitLinkRequest {
    let target =
        GitLinkTarget::Create { account: "octo".into(), owner: "octo".into(), name: "app".into(), private: true };
    GitLinkRequest { target, replace: None }
}
