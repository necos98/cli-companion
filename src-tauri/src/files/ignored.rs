//! Quali voci di una cartella git ignora: `git ls-files --others --ignored
//! --exclude-standard --directory` elenca i percorsi ignorati (una cartella
//! interamente ignorata come un solo `cartella/`). Fuori da un repository
//! valgono regole fisse (`is_heuristically_ignored`).

use super::dto::FilesEntryKind;
use super::fs::RawEntry;
use crate::automation::OutputCap;
use crate::git::runner::{failure, GitRunner, LIST_OUTPUT_BYTES, NOT_A_REPO_MARKER};
use std::collections::HashSet;

/// Cartelle che, fuori da un repository, si nascondono comunque oltre a quelle che iniziano con `.`.
const HEAVY_FOLDERS: [&str; 1] = ["node_modules"];

/// Percorsi ignorati, relativi alla radice del repository, con `/` (le cartelle con `/` finale).
pub struct IgnoredSet(HashSet<String>);

impl IgnoredSet {
    /// `ls-files -z`: un percorso per record. L'ultimo record, se l'output e' stato
    /// tagliato dal tetto, e' incompleto e si scarta (un `dist` monco sembrerebbe un file).
    pub(super) fn parse(out: &str) -> Self {
        let complete = out.rfind('\0').map_or("", |end| &out[..end]);
        Self(complete.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect())
    }

    /// `entry`, figlia della cartella `dir` (segmenti reali sotto la radice), e' ignorata?
    pub fn is_ignored(&self, dir: &[String], entry: &RawEntry) -> bool {
        if self.covers(dir) {
            return true;
        }
        let mut path = dir.join("/");
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(&entry.name);
        if entry.kind == FilesEntryKind::Dir {
            path.push('/');
        }
        self.0.contains(&path)
    }

    /// `dir` sta dentro una cartella ignorata (che git elenca come un solo `cartella/`)?
    fn covers(&self, dir: &[String]) -> bool {
        (1..=dir.len()).any(|depth| self.0.contains(&format!("{}/", dir[..depth].join("/"))))
    }
}

/// Insieme dei percorsi ignorati sotto `dir`, oppure `None` se la radice non e' un repository.
pub fn query(runner: &dyn GitRunner, dir: &[String]) -> Result<Option<IgnoredSet>, String> {
    let pathspec = if dir.is_empty() { ".".to_string() } else { format!("{}/", dir.join("/")) };
    // `--literal-pathspecs`: il nome di una cartella (es. `:(top)x` o `*`) non e' una sintassi di git.
    let args = [
        "--literal-pathspecs",
        "ls-files",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--directory",
        "-z",
        "--",
        pathspec.as_str(),
    ];
    let out = runner.run(&args, OutputCap::head(LIST_OUTPUT_BYTES))?;
    if out.ok {
        return Ok(Some(IgnoredSet::parse(&out.stdout)));
    }
    if out.stderr.contains(NOT_A_REPO_MARKER) {
        return Ok(None);
    }
    Err(failure("git ls-files", &out))
}

/// Regola per le cartelle fuori da un repository: nascoste quelle che iniziano con `.` e le pesanti note.
pub fn is_heuristically_ignored(entry: &RawEntry) -> bool {
    entry.kind == FilesEntryKind::Dir && (entry.name.starts_with('.') || HEAVY_FOLDERS.contains(&entry.name.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::FakeRunner;

    fn entry(name: &str, kind: FilesEntryKind) -> RawEntry {
        RawEntry { name: name.to_string(), kind, size: 0 }
    }

    fn dir(segments: &[&str]) -> Vec<String> {
        segments.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn matches_files_by_path_and_folders_with_a_trailing_slash() {
        let set = IgnoredSet::parse("node_modules/\0app.log\0src/debug.log\0");
        let root = dir(&[]);
        assert!(set.is_ignored(&root, &entry("node_modules", FilesEntryKind::Dir)));
        assert!(set.is_ignored(&root, &entry("app.log", FilesEntryKind::File)));
        assert!(!set.is_ignored(&root, &entry("node_modules", FilesEntryKind::File)), "un file non e' la cartella");
        assert!(!set.is_ignored(&root, &entry("app.log", FilesEntryKind::Dir)), "una cartella non e' il file");
        assert!(!set.is_ignored(&root, &entry("src", FilesEntryKind::Dir)));
        assert!(set.is_ignored(&dir(&["src"]), &entry("debug.log", FilesEntryKind::File)));
        assert!(!set.is_ignored(&dir(&["src"]), &entry("app.log", FilesEntryKind::File)));
    }

    #[test]
    fn a_symlink_is_matched_as_a_file() {
        let set = IgnoredSet::parse("link\0");
        assert!(set.is_ignored(&dir(&[]), &entry("link", FilesEntryKind::Symlink)));
    }

    #[test]
    fn everything_inside_an_ignored_folder_is_ignored() {
        let set = IgnoredSet::parse("build/\0");
        assert!(set.is_ignored(&dir(&["build"]), &entry("out.js", FilesEntryKind::File)));
        assert!(set.is_ignored(&dir(&["build", "deep"]), &entry("x", FilesEntryKind::Dir)));
        assert!(!set.is_ignored(&dir(&["builder"]), &entry("x", FilesEntryKind::File)));
    }

    #[test]
    fn a_cut_record_is_dropped() {
        let set = IgnoredSet::parse("a.log\0dis");
        assert!(set.is_ignored(&dir(&[]), &entry("a.log", FilesEntryKind::File)));
        assert!(!set.is_ignored(&dir(&[]), &entry("dis", FilesEntryKind::File)));
    }

    #[test]
    fn asks_git_for_the_ignored_paths_of_one_folder() {
        let runner = FakeRunner::new().on(&["--literal-pathspecs", "ls-files"], "x.log\0");
        query(&runner, &dir(&["src", "ui"])).unwrap().unwrap();
        query(&runner, &dir(&[])).unwrap().unwrap();
        let calls = runner.calls();
        assert_eq!(
            calls[0],
            [
                "--literal-pathspecs",
                "ls-files",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "-z",
                "--",
                "src/ui/"
            ]
        );
        assert_eq!(calls[1].last().map(String::as_str), Some("."));
    }

    #[test]
    fn a_folder_that_is_not_a_repo_has_no_set() {
        let runner = FakeRunner::new()
            .on_fail(&["--literal-pathspecs"], "fatal: not a git repository (or any of the parent directories): .git");
        assert!(query(&runner, &dir(&[])).unwrap().is_none());
    }

    #[test]
    fn other_git_failures_are_errors() {
        let runner = FakeRunner::new().on_fail(&["--literal-pathspecs"], "fatal: detected dubious ownership");
        let err = query(&runner, &dir(&[])).err().unwrap();
        assert!(err.starts_with("git ls-files:") && err.contains("dubious ownership"), "{err}");
    }

    #[test]
    fn outside_a_repo_hidden_and_heavy_folders_are_ignored() {
        assert!(is_heuristically_ignored(&entry(".cache", FilesEntryKind::Dir)));
        assert!(is_heuristically_ignored(&entry("node_modules", FilesEntryKind::Dir)));
        assert!(!is_heuristically_ignored(&entry(".env", FilesEntryKind::File)), "i file nascosti si vedono");
        assert!(!is_heuristically_ignored(&entry(".link", FilesEntryKind::Symlink)));
        assert!(!is_heuristically_ignored(&entry("src", FilesEntryKind::Dir)));
    }
}
