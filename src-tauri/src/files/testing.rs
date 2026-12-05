//! Supporto dei test: un `FileSystem` finto e una cartella temporanea vera.

use super::fs::{FileSystem, RawBody, RawEntry, RawFile, RawListing};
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

/// File system in memoria: i percorsi sono stringhe, `canonicalize` e' l'identita'
/// salvo i link e i percorsi mancanti dichiarati.
#[derive(Default)]
pub struct FakeFileSystem {
    links: HashMap<String, String>,
    missing: HashSet<String>,
    dirs: HashMap<String, RawListing>,
    files: HashMap<String, Vec<u8>>,
    canonicalized: RefCell<Vec<(String, String)>>,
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
        self.files.insert(path.to_string(), content.to_vec());
        self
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
        let bytes = self.files.get(path).ok_or_else(|| format!("{path}: non e' un file"))?;
        let size = bytes.len() as u64;
        let body = if size > max_bytes { RawBody::TooLarge } else { RawBody::Bytes(bytes.clone()) };
        Ok(RawFile { size, body })
    }
}
