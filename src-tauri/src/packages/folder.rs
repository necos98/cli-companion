//! Cartelle dei file scaricati.

use std::io;
use std::path::{Path, PathBuf};

/// La cartella di lavoro di un'installazione: si elimina sempre, anche a meta' lavoro.
#[derive(Debug)]
pub(crate) struct Staging {
    path: PathBuf,
}

impl Staging {
    pub const PREFIX: &'static str = "staging-";

    /// Crea la cartella in `root`, vuota.
    pub fn create(root: &Path) -> io::Result<Self> {
        let path = root.join(format!("{}{}", Self::PREFIX, std::process::id()));
        remove_dir_if_present(&path)?;
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(e) = remove_dir_if_present(&self.path) {
            // Ci riprova la pulizia del prossimo avvio.
            log::warn!("file temporanei di un'installazione non eliminati: {e}");
        }
    }
}

pub(crate) fn remove_dir_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Spazio occupato, in byte; quello che non si riesce a leggere non si conta.
pub(crate) fn dir_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_bytes(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::testing::TempDir;

    #[test]
    fn a_staging_folder_starts_empty_and_is_always_removed() {
        let dir = TempDir::new("staging");
        let staging = Staging::create(dir.path()).unwrap();
        let path = staging.path().to_path_buf();
        std::fs::write(path.join("parziale"), b"x").unwrap();
        // Un'app uccisa a meta' non passa dal `Drop`.
        std::mem::forget(staging);
        let again = Staging::create(dir.path()).unwrap();
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
        drop(again);
        assert!(!path.exists());
    }
}
