//! Lettura di una cartella di ricerca: le sue sottocartelle dirette che possono essere un
//! progetto. Sola lettura e senza comandi Git: di ogni sottocartella si guarda `.git` e,
//! se manca, se contiene solo worktree.

use std::fs::{self, DirEntry, File, Metadata};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

/// Sottocartelle lette al massimo in una cartella di ricerca.
const MAX_PROJECTS: usize = 1000;
/// Voci guardate al massimo per capire se una cartella contiene solo worktree.
const MAX_PEEKED_ENTRIES: usize = 1000;
/// Un file `.git` e' una riga sola: oltre non si legge.
const MAX_GIT_FILE_BYTES: u64 = 8 * 1024;
const GIT_ENTRY: &str = ".git";
const GIT_FILE_PREFIX: &str = "gitdir:";
/// Il repository tiene i dati di ogni worktree in `<git dir>/worktrees/<nome>`.
const WORKTREES_DIR: &str = "worktrees";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DiskFolder {
    pub name: String,
    pub path: String,
    pub git: bool,
    /// La cartella c'e' ma non si riesce a guardarci dentro.
    pub error: Option<String>,
}

/// Le sottocartelle trovate; con `error` l'elenco manca di qualcosa (o di tutto).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DiskListing {
    pub folders: Vec<DiskFolder>,
    pub error: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum GitKind {
    Repository,
    Worktree,
    Missing,
}

/// Bloccante: su una cartella di rete assente puo' impiegare molto (vedi `shared_read`).
pub(super) fn read_folder(root: &Path) -> DiskListing {
    let mut listing = DiskListing::default();
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) => {
            listing.error = Some(describe(&e));
            return listing;
        }
    };
    for entry in entries {
        match entry.and_then(|e| inspect(&e)) {
            Ok(Some(_)) if listing.folders.len() == MAX_PROJECTS => {
                listing.error = Some(format!("troppe cartelle: lette solo le prime {MAX_PROJECTS}"));
                break;
            }
            Ok(Some(folder)) => listing.folders.push(folder),
            Ok(None) => {}
            Err(e) => listing.error = Some(describe(&e)),
        }
    }
    listing
}

/// La sottocartella da proporre; `None` se non e' un progetto.
fn inspect(entry: &DirEntry) -> io::Result<Option<DiskFolder>> {
    if !is_visible_folder(entry)? {
        return Ok(None);
    }
    let path = entry.path();
    let (Some(name), Some(text)) = (path.file_name().and_then(|n| n.to_str()), path.to_str()) else {
        return Err(io::Error::new(ErrorKind::InvalidData, format!("nome non leggibile: {}", path.display())));
    };
    let folder = |git, error| Some(DiskFolder { name: name.to_string(), path: text.to_string(), git, error });
    Ok(match is_project(&path) {
        Ok(Some(git)) => folder(git, None),
        Ok(None) => None,
        Err(e) => folder(false, Some(describe(&e))),
    })
}

/// `Some(ha un repository Git)`, o `None` per un worktree e per una cartella di soli worktree.
fn is_project(dir: &Path) -> io::Result<Option<bool>> {
    Ok(match git_kind(dir)? {
        GitKind::Repository => Some(true),
        GitKind::Worktree => None,
        GitKind::Missing if holds_only_worktrees(dir)? => None,
        GitKind::Missing => Some(false),
    })
}

/// Cartella vera, non nascosta ne' di sistema. Un link non conta: la cartella sta altrove.
fn is_visible_folder(entry: &DirEntry) -> io::Result<bool> {
    if !entry.file_type()?.is_dir() || entry.file_name().to_string_lossy().starts_with('.') {
        return Ok(false);
    }
    Ok(!has_hidden_attribute(&entry.metadata()?))
}

#[cfg(windows)]
fn has_hidden_attribute(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

/// Fuori da Windows una cartella nascosta si riconosce solo dal punto iniziale.
#[cfg(not(windows))]
fn has_hidden_attribute(_meta: &Metadata) -> bool {
    false
}

fn git_kind(dir: &Path) -> io::Result<GitKind> {
    let path = dir.join(GIT_ENTRY);
    let meta = match fs::metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(GitKind::Missing),
        Err(e) => return Err(e),
    };
    if meta.is_dir() {
        return Ok(GitKind::Repository);
    }
    if !meta.is_file() {
        return Ok(GitKind::Missing);
    }
    let mut bytes = Vec::new();
    File::open(&path)?.take(MAX_GIT_FILE_BYTES).read_to_end(&mut bytes)?;
    Ok(git_file_kind(&String::from_utf8_lossy(&bytes)))
}

/// Cosa dice un file `.git`: un worktree punta a `<git dir>/worktrees/<nome>` di un altro
/// repository; ogni altra destinazione (`--separate-git-dir`, submodule) e' il proprio.
fn git_file_kind(text: &str) -> GitKind {
    let Some(target) = text.trim().strip_prefix(GIT_FILE_PREFIX) else { return GitKind::Missing };
    let target = target.trim().replace('\\', "/");
    let mut components = target.rsplit('/').filter(|c| !c.is_empty());
    match (components.next(), components.next()) {
        (None, _) => GitKind::Missing,
        (_, Some(WORKTREES_DIR)) => GitKind::Worktree,
        _ => GitKind::Repository,
    }
}

/// Ha almeno una sottocartella e sono tutte worktree. I file sciolti accanto (log, patch)
/// non contano.
fn holds_only_worktrees(dir: &Path) -> io::Result<bool> {
    let mut found = false;
    for entry in fs::read_dir(dir)?.take(MAX_PEEKED_ENTRIES) {
        let entry = entry?;
        if !is_visible_folder(&entry)? {
            continue;
        }
        if git_kind(&entry.path())? != GitKind::Worktree {
            return Ok(false);
        }
        found = true;
    }
    Ok(found)
}

/// Motivo leggibile, senza il percorso: l'errore si mostra accanto alla sua cartella.
fn describe(e: &io::Error) -> String {
    match e.kind() {
        ErrorKind::NotFound => "cartella non trovata".to_string(),
        ErrorKind::PermissionDenied => "accesso negato".to_string(),
        ErrorKind::NotADirectory => "non è una cartella".to_string(),
        _ => format!("lettura non riuscita: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::testing::TempDir;

    const WORKTREE: &[u8] = b"gitdir: C:/Projects/app/.git/worktrees/t1\n";

    fn mkdir(dir: &TempDir, rel: &str) {
        fs::create_dir_all(dir.path().join(rel)).unwrap();
    }

    /// (nome, git) di cio' che si propone, in ordine di nome; nessun errore atteso.
    fn found(dir: &TempDir) -> Vec<(String, bool)> {
        let listing = read_folder(dir.path());
        assert_eq!(listing.error, None);
        assert!(listing.folders.iter().all(|f| f.error.is_none()), "{listing:?}");
        let mut out: Vec<_> = listing.folders.into_iter().map(|f| (f.name, f.git)).collect();
        out.sort();
        out
    }

    fn names(expected: &[(&str, bool)]) -> Vec<(String, bool)> {
        expected.iter().map(|(n, g)| (n.to_string(), *g)).collect()
    }

    #[test]
    fn direct_folders_are_found_with_and_without_git() {
        let dir = TempDir::new("disc-direct");
        mkdir(&dir, "con-git/.git");
        mkdir(&dir, "senza/src/profonda/.git");
        mkdir(&dir, "vuota");
        dir.write("separata/.git", b"gitdir: /srv/git/separata.git\n");
        dir.write("file.txt", b"x");
        let expected = [("con-git", true), ("senza", false), ("separata", true), ("vuota", false)];
        assert_eq!(found(&dir), names(&expected));
        let listing = read_folder(dir.path());
        let one = listing.folders.iter().find(|f| f.name == "vuota").unwrap();
        assert_eq!(Path::new(&one.path), dir.path().join("vuota"));
    }

    #[test]
    fn worktrees_and_folders_of_only_worktrees_are_left_out() {
        let dir = TempDir::new("disc-worktrees");
        dir.write("wt/.git", WORKTREE);
        dir.write("contenitore/t1/.git", WORKTREE);
        dir.write("contenitore/t2/.git", WORKTREE);
        dir.write("contenitore/note.log", b"x");
        dir.write("misto/t1/.git", WORKTREE);
        mkdir(&dir, "misto/src");
        assert_eq!(found(&dir), names(&[("misto", false)]));
    }

    #[test]
    fn hidden_folders_are_left_out() {
        let dir = TempDir::new("disc-hidden");
        mkdir(&dir, ".cache/.git");
        mkdir(&dir, "visibile");
        assert_eq!(found(&dir), names(&[("visibile", false)]));
    }

    #[cfg(windows)]
    #[test]
    fn folders_with_the_hidden_or_system_attribute_are_left_out() {
        let dir = TempDir::new("disc-attributes");
        for (name, flag) in [("nascosta", "+h"), ("sistema", "+s")] {
            mkdir(&dir, name);
            let done = std::process::Command::new("attrib").arg(flag).arg(dir.path().join(name)).status().unwrap();
            assert!(done.success());
        }
        mkdir(&dir, "visibile");
        assert_eq!(found(&dir), names(&[("visibile", false)]));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_left_out() {
        let dir = TempDir::new("disc-links");
        mkdir(&dir, "vera/.git");
        std::os::unix::fs::symlink(dir.path().join("vera"), dir.path().join("link")).unwrap();
        assert_eq!(found(&dir), names(&[("vera", true)]));
    }

    #[test]
    fn a_git_file_is_a_worktree_only_if_it_points_into_worktrees() {
        for text in ["gitdir: /a/.git/worktrees/x", "gitdir: C:\\a\\.git\\worktrees\\x\r\n", "gitdir:../r/worktrees/x/"]
        {
            assert_eq!(git_file_kind(text), GitKind::Worktree, "{text}");
        }
        for text in ["gitdir: ../.git/modules/x", "gitdir: /srv/worktrees/x/git"] {
            assert_eq!(git_file_kind(text), GitKind::Repository, "{text}");
        }
        for text in ["", "altro", "gitdir:", "gitdir: /"] {
            assert_eq!(git_file_kind(text), GitKind::Missing, "{text}");
        }
    }

    #[test]
    fn a_missing_folder_or_a_file_is_an_error_not_an_empty_list() {
        let dir = TempDir::new("disc-missing");
        dir.write("file.txt", b"x");
        let missing = read_folder(&dir.path().join("assente"));
        assert_eq!(missing, DiskListing { folders: vec![], error: Some("cartella non trovata".to_string()) });
        assert!(read_folder(&dir.path().join("file.txt")).error.is_some());
    }
}
