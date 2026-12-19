//! Supporto dei test: un `FileSystem` finto e una cartella temporanea vera.

use super::fs::{FileSystem, RawBody, RawEntry, RawFile, RawListing, WriteDone, WriteMode};
use super::text::content_hash;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

/// Cartella temporanea vera, rimossa a fine test.
pub struct TempDir {
    dir: PathBuf,
}

impl TempDir {
    pub fn new(name: &str) -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mc-files-{name}-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }

    /// Scrive `rel` (creando le cartelle intermedie).
    pub fn write(&self, rel: &str, content: &[u8]) {
        let path = self.dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Crea un link a una cartella: una junction su Windows (non servono privilegi ne'
/// modalita' sviluppatore), un link simbolico altrove. Panico se non riesce: un test
/// sui link non deve mai passare senza averli creati.
#[cfg(windows)]
pub fn dir_link(target: &Path, link: &Path) {
    // `mklink` prende una `/` per un'opzione.
    let [target, link] = [target, link].map(|path| path.components().collect::<PathBuf>());
    let out =
        std::process::Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output().unwrap();
    assert!(out.status.success(), "mklink /J: {}", String::from_utf8_lossy(&out.stderr));
}

#[cfg(not(windows))]
pub fn dir_link(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// File system in memoria: i percorsi sono stringhe, `canonicalize` e' l'identita'
/// salvo i link e i percorsi mancanti dichiarati.
#[derive(Default)]
pub struct FakeFileSystem {
    links: HashMap<String, String>,
    missing: HashSet<String>,
    dirs: HashMap<String, RawListing>,
    files: RefCell<HashMap<String, Vec<u8>>>,
    canonicalized: RefCell<Vec<(String, String)>>,
    /// Contenuto che un "agente" scrive appena prima del salvataggio (vedi `race`).
    races: RefCell<HashMap<String, Option<Vec<u8>>>>,
}

impl FakeFileSystem {
    /// `from` si risolve in `to` (anche quando e' un prefisso di un percorso piu' lungo).
    pub fn link(mut self, from: &str, to: &str) -> Self {
        self.links.insert(from.to_string(), to.to_string());
        self
    }

    pub fn missing(mut self, path: &str) -> Self {
        self.missing.insert(path.to_string());
        self
    }

    pub fn dir(mut self, path: &str, entries: Vec<RawEntry>) -> Self {
        self.dirs.insert(path.to_string(), RawListing { entries, truncated: false });
        self
    }

    pub fn file(mut self, path: &str, content: &[u8]) -> Self {
        self.files.get_mut().insert(path.to_string(), content.to_vec());
        self
    }

    /// Subito prima della prossima scrittura di `path` un altro processo lo riscrive
    /// con `content` (o lo cancella, con `None`): l'ultimo controllo di `write` lo vede.
    pub fn race(self, path: &str, content: Option<&[u8]>) -> Self {
        self.races.borrow_mut().insert(path.to_string(), content.map(<[u8]>::to_vec));
        self
    }

    /// Il contenuto attuale di un file (dopo le scritture).
    pub fn content(&self, path: &str) -> Option<Vec<u8>> {
        self.files.borrow().get(path).cloned()
    }

    /// Le coppie (radice, destinazione) passate a `canonicalize`, in ordine.
    #[cfg_attr(not(windows), allow(dead_code))] // usata solo dai test con path Windows
    pub fn canonicalized(&self) -> Vec<(String, String)> {
        self.canonicalized.borrow().clone()
    }

    fn real(&self, path: &str) -> Result<String, String> {
        if self.missing.contains(path) {
            return Err(format!("{path}: non trovato"));
        }
        let linked = self.links.iter().find_map(|(from, to)| {
            let rest = path.strip_prefix(from.as_str())?;
            (rest.is_empty() || rest.starts_with(['/', '\\'])).then(|| format!("{to}{rest}"))
        });
        Ok(linked.unwrap_or_else(|| path.to_string()))
    }
}

impl FileSystem for FakeFileSystem {
    fn canonicalize(&self, root: &str, target: &str) -> Result<(String, String), String> {
        self.canonicalized.borrow_mut().push((root.to_string(), target.to_string()));
        Ok((self.real(root)?, self.real(target)?))
    }

    fn is_dir(&self, path: &str) -> Result<bool, String> {
        Ok(self.dirs.contains_key(path))
    }

    fn list_dir(&self, dir: &str) -> Result<RawListing, String> {
        let listing = self.dirs.get(dir).ok_or_else(|| format!("{dir}: non e' una cartella"))?;
        Ok(RawListing { entries: listing.entries.clone(), truncated: listing.truncated })
    }

    fn read(&self, path: &str, max_bytes: u64) -> Result<RawFile, String> {
        let files = self.files.borrow();
        let bytes = files.get(path).ok_or_else(|| format!("{path}: non e' un file"))?;
        let size = bytes.len() as u64;
        let body = if size > max_bytes { RawBody::TooLarge } else { RawBody::Bytes(bytes.clone()) };
        Ok(RawFile { size, body })
    }

    fn exists(&self, path: &str) -> Result<bool, String> {
        Ok(self.files.borrow().contains_key(path) || self.dirs.contains_key(path) || self.links.contains_key(path))
    }

    fn write(&self, path: &str, bytes: &[u8], mode: WriteMode) -> Result<WriteDone, String> {
        if let Some(raced) = self.races.borrow_mut().remove(path) {
            let mut files = self.files.borrow_mut();
            match raced {
                Some(content) => files.insert(path.to_string(), content),
                None => files.remove(path),
            };
        }
        let unchanged = match mode {
            WriteMode::Create => !self.exists(path)?,
            WriteMode::Replace { expected_hash } => {
                self.files.borrow().get(path).is_some_and(|b| content_hash(b) == expected_hash)
            }
        };
        if !unchanged {
            return Ok(WriteDone::Changed);
        }
        self.files.borrow_mut().insert(path.to_string(), bytes.to_vec());
        Ok(WriteDone::Written)
    }
}
