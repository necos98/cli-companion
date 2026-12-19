//! Scaricare i file di un'installazione in una cartella di lavoro, controllandone
//! l'impronta. Il download e' una funzione passata da chi chiama, cosi' i test non usano la
//! rete.

use super::fingerprint::sha256_file;
use super::{Asset, PackedFile};
use crate::net::{DownloadError, DISK_WRITE_FAILED};
use serde::Serialize;
use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// Cosa sta facendo un'installazione.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum InstallStep {
    Downloading,
    /// Controllo dell'impronta ed estrazione.
    Verifying,
}

/// Avanzamento di un'installazione, su tutti i file da scaricare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InstallProgress {
    pub step: InstallStep,
    pub done_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum InstallError {
    Cancelled,
    /// Messaggio per l'interfaccia.
    Failed(String),
}

impl From<DownloadError> for InstallError {
    fn from(error: DownloadError) -> Self {
        match error {
            DownloadError::Cancelled => Self::Cancelled,
            DownloadError::Failed(message) => Self::Failed(message),
        }
    }
}

impl From<io::Error> for InstallError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::Interrupted => Self::Cancelled,
            io::ErrorKind::StorageFull => Self::Failed(DISK_WRITE_FAILED.to_string()),
            _ => Self::Failed(format!("Installazione non riuscita: {error}.")),
        }
    }
}

/// Scarica `asset` in `dir/file_name`, riferendo i byte scritti e fermandosi se annullato.
pub(crate) type Fetch<'a> =
    dyn Fn(&Asset<'_>, &Path, &str, &dyn Fn(u64), &dyn Fn() -> bool) -> Result<(), DownloadError> + 'a;

/// I download di un'installazione, con un avanzamento unico.
pub(crate) struct Downloads<'a> {
    fetch: &'a Fetch<'a>,
    on_progress: &'a dyn Fn(InstallProgress),
    cancelled: &'a dyn Fn() -> bool,
    /// Byte da scaricare in tutto.
    total: u64,
    /// Byte dei file gia' scaricati per intero.
    done: Cell<u64>,
}

impl<'a> Downloads<'a> {
    pub fn new(
        fetch: &'a Fetch<'a>,
        on_progress: &'a dyn Fn(InstallProgress),
        cancelled: &'a dyn Fn() -> bool,
        total: u64,
    ) -> Self {
        Self { fetch, on_progress, cancelled, total, done: Cell::new(0) }
    }

    /// Scarica un file in `dir/name` e ne controlla l'impronta.
    pub fn get(&self, asset: &Asset<'_>, dir: &Path, name: &str) -> Result<PathBuf, InstallError> {
        let before = self.done.get();
        let report = |step, done_bytes| {
            (self.on_progress)(InstallProgress { step, done_bytes, total_bytes: self.total });
        };
        let on_bytes = |written: u64| report(InstallStep::Downloading, before + written.min(asset.bytes));
        (self.fetch)(asset, dir, name, &on_bytes, self.cancelled)?;
        self.done.set(before + asset.bytes);
        report(InstallStep::Verifying, self.done.get());
        let path = dir.join(name);
        self.expect_fingerprint(&path, asset.sha256)?;
        Ok(path)
    }

    /// Controlla i file estratti in `dir`.
    pub fn expect_files(&self, dir: &Path, files: &[PackedFile<'_>]) -> Result<(), InstallError> {
        files.iter().try_for_each(|file| self.expect_fingerprint(&dir.join(file.name), file.sha256))
    }

    fn expect_fingerprint(&self, path: &Path, sha256: &str) -> Result<(), InstallError> {
        if sha256_file(path, self.cancelled)? == sha256 {
            return Ok(());
        }
        Err(InstallError::Failed(
            "Il file scaricato non corrisponde all'impronta attesa: non è stato installato nulla. Riprova.".to_string(),
        ))
    }

    pub fn stop_if_cancelled(&self) -> Result<(), InstallError> {
        if (self.cancelled)() {
            Err(InstallError::Cancelled)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_explained() {
        let full = InstallError::from(io::Error::from(io::ErrorKind::StorageFull));
        assert!(matches!(full, InstallError::Failed(m) if m.contains("spazio libero")));
    }
}
