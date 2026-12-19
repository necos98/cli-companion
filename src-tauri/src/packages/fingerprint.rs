//! Controllo dell'impronta SHA-256 dei file, dopo il download e prima dell'uso.

use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

const READ_CHUNK_BYTES: usize = 1024 * 1024;

/// Impronta SHA-256 di un file in esadecimale minuscolo, letto a blocchi. `Interrupted` se `cancelled`.
pub(super) fn sha256_file(path: &Path, cancelled: &dyn Fn() -> bool) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0u8; READ_CHUNK_BYTES];
    loop {
        if cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "annullato"));
        }
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Dimensione e data di un file gia' verificato: se cambiano si ricalcola l'impronta.
type Stamp = (u64, Option<SystemTime>);

fn stamp_of(meta: &Metadata) -> Stamp {
    (meta.len(), meta.modified().ok())
}

/// I file gia' verificati da quando l'app e' aperta: rileggere un modello da centinaia
/// di MB a ogni uso costerebbe secondi.
#[derive(Debug, Default)]
pub(crate) struct Verified(Mutex<HashMap<PathBuf, Stamp>>);

impl Verified {
    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, Stamp>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Il file corrisponde all'impronta. Bloccante.
    pub fn matches(&self, path: &Path, sha256: &str, cancelled: &dyn Fn() -> bool) -> io::Result<bool> {
        let stamp = stamp_of(&std::fs::metadata(path)?);
        if self.lock().get(path) == Some(&stamp) {
            return Ok(true);
        }
        if sha256_file(path, cancelled)? != sha256 {
            return Ok(false);
        }
        self.lock().insert(path.to_path_buf(), stamp);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::testing::{fingerprint, TempDir};

    #[test]
    fn the_fingerprint_is_the_standard_sha256() {
        let dir = TempDir::new("sha");
        let path = dir.path().join("abc");
        std::fs::write(&path, b"abc").unwrap();
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_file(&path, &|| false).unwrap(), expected);
        assert_eq!(sha256_file(&path, &|| true).unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(sha256_file(&dir.path().join("manca"), &|| false).is_err());
    }

    #[test]
    fn a_verified_file_is_checked_again_when_it_changes() {
        let dir = TempDir::new("verified");
        let path = dir.path().join("modello");
        std::fs::write(&path, b"giusto").unwrap();
        let verified = Verified::default();
        let matches = || verified.matches(&path, fingerprint(b"giusto"), &|| false).unwrap();
        assert!(matches() && matches());

        std::fs::write(&path, b"un contenuto diverso").unwrap();
        assert!(!matches());
        std::fs::remove_file(&path).unwrap();
        let missing = verified.matches(&path, fingerprint(b"giusto"), &|| false);
        assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
