//! Installazione del motore e di un modello: download, controllo dell'impronta ed
//! estrazione avvengono in una cartella di lavoro; nelle cartelle definitive si arriva
//! solo con un rename, a file completi e verificati. Il download e' una funzione
//! passata da chi chiama, cosi' i test non usano la rete.

use super::archive::extract_engine;
use super::catalog::{Asset, Catalog, DictationModel};
use super::layout::{remove_dir_if_present, Layout};
use super::verify::sha256_file;
use crate::net::{DownloadError, DISK_WRITE_FAILED};
use crate::store::rename_retrying;
use serde::Serialize;
use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use ts_rs::TS;

const ARCHIVE_FILE: &str = "engine.zip";
const MODEL_FILE: &str = "model.bin";
const EXTRACTED_DIR: &str = "engine";

/// Cosa sta facendo l'installazione.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DictationInstallStep {
    Downloading,
    /// Controllo dell'impronta ed estrazione.
    Verifying,
}

/// Avanzamento dell'installazione, su tutti i file da scaricare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DictationInstallProgress {
    pub step: DictationInstallStep,
    pub done_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InstallError {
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
            _ => Self::Failed(format!("Installazione della dettatura non riuscita: {error}.")),
        }
    }
}

/// Scarica `asset` in `dir/file_name`, riferendo i byte scritti e fermandosi se annullato.
pub type Fetch<'a> = dyn Fn(&Asset<'_>, &Path, &str, &dyn Fn(u64), &dyn Fn() -> bool) -> Result<(), DownloadError> + 'a;

/// Un'installazione: cosa puo' essere scaricato, come, e chi la segue.
pub struct Installer<'a> {
    pub layout: &'a Layout,
    pub catalog: &'a Catalog<'a>,
    pub fetch: &'a Fetch<'a>,
    pub on_progress: &'a dyn Fn(DictationInstallProgress),
    pub cancelled: &'a dyn Fn() -> bool,
}

/// I byte gia' scaricati per intero e quelli da scaricare in tutto.
struct Totals {
    done: Cell<u64>,
    total: u64,
}

impl Installer<'_> {
    /// Installa `model` e, se manca, il motore. Gia' installati: non scarica nulla. Bloccante.
    pub fn run(&self, model: DictationModel) -> Result<(), InstallError> {
        let engine = (!self.layout.has_engine(self.catalog)).then_some(self.catalog.engine_archive);
        let weights = (!self.layout.has_model(model)).then(|| self.catalog.model(model));
        if engine.is_none() && weights.is_none() {
            return Ok(());
        }
        let totals =
            Totals { done: Cell::new(0), total: [engine, weights].iter().flatten().map(|asset| asset.bytes).sum() };
        let staging = self.layout.create_staging()?;

        let engine = match engine {
            Some(asset) => Some(self.prepare_engine(&asset, staging.path(), &totals)?),
            None => None,
        };
        let weights = match weights {
            Some(asset) => Some(self.download(&asset, staging.path(), MODEL_FILE, &totals)?),
            None => None,
        };

        self.stop_if_cancelled()?;
        if let Some(prepared) = engine {
            // Un motore a cui manca qualche file non si ripara: si sostituisce.
            remove_dir_if_present(&self.layout.engine_dir())?;
            rename_retrying(&prepared, &self.layout.engine_dir())?;
        }
        if let Some(prepared) = weights {
            std::fs::create_dir_all(self.layout.models_dir())?;
            rename_retrying(&prepared, &self.layout.model_file(model))?;
        }
        Ok(())
    }

    /// Scarica l'archivio e ne estrae il motore, controllando ogni file.
    fn prepare_engine(&self, asset: &Asset<'_>, staging: &Path, totals: &Totals) -> Result<PathBuf, InstallError> {
        let archive = self.download(asset, staging, ARCHIVE_FILE, totals)?;
        let dest = staging.join(EXTRACTED_DIR);
        std::fs::create_dir(&dest)?;
        extract_engine(&archive, &dest, self.catalog)?;
        for file in self.catalog.engine_files {
            self.expect_fingerprint(&dest.join(file.name), file.sha256)?;
        }
        Ok(dest)
    }

    /// Scarica un file e ne controlla l'impronta.
    fn download(
        &self,
        asset: &Asset<'_>,
        staging: &Path,
        name: &str,
        totals: &Totals,
    ) -> Result<PathBuf, InstallError> {
        let before = totals.done.get();
        let report = |step, done_bytes| {
            (self.on_progress)(DictationInstallProgress { step, done_bytes, total_bytes: totals.total });
        };
        let on_bytes = |written: u64| report(DictationInstallStep::Downloading, before + written.min(asset.bytes));
        (self.fetch)(asset, staging, name, &on_bytes, self.cancelled)?;
        totals.done.set(before + asset.bytes);
        report(DictationInstallStep::Verifying, totals.done.get());
        let path = staging.join(name);
        self.expect_fingerprint(&path, asset.sha256)?;
        Ok(path)
    }

    fn expect_fingerprint(&self, path: &Path, sha256: &str) -> Result<(), InstallError> {
        if sha256_file(path, self.cancelled)? == sha256 {
            return Ok(());
        }
        Err(InstallError::Failed(
            "Il file scaricato non corrisponde all'impronta attesa: non è stato installato nulla. Riprova.".to_string(),
        ))
    }

    fn stop_if_cancelled(&self) -> Result<(), InstallError> {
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
    use crate::dictation::testing::{FakeCatalog, TempDir};
    use std::cell::RefCell;

    /// Installa il modello base con un download finto; restituisce l'esito e l'avanzamento ricevuto.
    fn install(
        layout: &Layout,
        fake: &FakeCatalog,
        fetch: &Fetch<'_>,
        cancelled: &dyn Fn() -> bool,
    ) -> (Result<(), InstallError>, Vec<DictationInstallProgress>) {
        let seen = RefCell::new(Vec::new());
        let catalog = fake.catalog();
        let on_progress = |p| seen.borrow_mut().push(p);
        let installer = Installer { layout, catalog: &catalog, fetch, on_progress: &on_progress, cancelled };
        let result = installer.run(DictationModel::Base);
        (result, seen.into_inner())
    }

    fn assert_nothing_installed(layout: &Layout) {
        assert!(!layout.engine_dir().exists() && !layout.has_model(DictationModel::Base));
        assert_eq!(layout.disk_bytes(), 0, "restano file parziali");
    }

    #[test]
    fn engine_and_model_are_installed_with_a_growing_progress() {
        let dir = TempDir::new("install-ok");
        let layout = Layout::new(dir.path());
        let fake = FakeCatalog::new();
        let (result, progress) = install(&layout, &fake, &|a, d, n, p, _| fake.serve(a, d, n, p), &|| false);
        result.unwrap();

        let catalog = fake.catalog();
        assert!(layout.has_engine(&catalog) && layout.has_model(DictationModel::Base));
        assert!(!layout.has_model(DictationModel::Small));
        let total = catalog.engine_archive.bytes + catalog.base.bytes;
        assert!(progress.iter().all(|p| p.total_bytes == total));
        assert!(progress.windows(2).all(|pair| pair[0].done_bytes <= pair[1].done_bytes));
        assert_eq!(progress.last().unwrap().done_bytes, total);
        let installed = std::fs::read_dir(dir.path().join("dictation")).unwrap().count();
        assert_eq!(installed, 2, "solo motore e modelli, nessuna cartella di lavoro");
    }

    #[test]
    fn only_what_is_missing_is_downloaded() {
        let dir = TempDir::new("install-missing");
        let fake = FakeCatalog::new();
        let layout = fake.installed(dir.path());
        let urls = RefCell::new(Vec::new());
        let fetch = |asset: &Asset<'_>, d: &Path, n: &str, p: &dyn Fn(u64), _: &dyn Fn() -> bool| {
            urls.borrow_mut().push(asset.url.to_string());
            fake.serve(asset, d, n, p)
        };
        install(&layout, &fake, &fetch, &|| false).0.unwrap();
        assert!(urls.borrow().is_empty());

        std::fs::remove_file(layout.engine_file("ggml.dll")).unwrap();
        install(&layout, &fake, &fetch, &|| false).0.unwrap();
        assert_eq!(*urls.borrow(), [fake.catalog().engine_archive.url]);
        assert!(layout.has_engine(&fake.catalog()));
    }

    #[test]
    fn a_wrong_fingerprint_installs_nothing() {
        let dir = TempDir::new("install-hash");
        let layout = Layout::new(dir.path());
        let fake = FakeCatalog::new();
        let altered = |_: &Asset<'_>, dir: &Path, name: &str, _: &dyn Fn(u64), _: &dyn Fn() -> bool| {
            std::fs::write(dir.join(name), b"contenuto alterato").unwrap();
            Ok(())
        };
        let (result, _) = install(&layout, &fake, &altered, &|| false);
        assert!(matches!(result, Err(InstallError::Failed(m)) if m.contains("impronta")));
        assert_nothing_installed(&layout);
    }

    #[test]
    fn an_interrupted_download_leaves_no_partial_files() {
        let dir = TempDir::new("install-network");
        let layout = Layout::new(dir.path());
        let fake = FakeCatalog::new();
        // Il motore arriva, il modello si ferma a meta'.
        let fetch = |asset: &Asset<'_>, dir: &Path, name: &str, p: &dyn Fn(u64), _: &dyn Fn() -> bool| {
            if name == ARCHIVE_FILE {
                return fake.serve(asset, dir, name, p);
            }
            std::fs::write(dir.join(name), b"mezzo").unwrap();
            Err(DownloadError::Failed("rete assente".to_string()))
        };
        let (result, _) = install(&layout, &fake, &fetch, &|| false);
        assert_eq!(result, Err(InstallError::Failed("rete assente".to_string())));
        assert_nothing_installed(&layout);
    }

    #[test]
    fn cancelling_stops_before_anything_is_installed() {
        let dir = TempDir::new("install-cancel");
        let layout = Layout::new(dir.path());
        let fake = FakeCatalog::new();
        let stopped = |_: &Asset<'_>, dir: &Path, name: &str, _: &dyn Fn(u64), _: &dyn Fn() -> bool| {
            std::fs::write(dir.join(name), b"mezzo").unwrap();
            Err(DownloadError::Cancelled)
        };
        assert_eq!(install(&layout, &fake, &stopped, &|| false).0, Err(InstallError::Cancelled));
        assert_nothing_installed(&layout);

        // Annullata a download finito, mentre si controlla l'impronta.
        let (result, _) = install(&layout, &fake, &|a, d, n, p, _| fake.serve(a, d, n, p), &|| true);
        assert_eq!(result, Err(InstallError::Cancelled));
        assert_nothing_installed(&layout);
    }

    #[test]
    fn a_full_disk_is_explained() {
        let full = InstallError::from(io::Error::from(io::ErrorKind::StorageFull));
        assert!(matches!(full, InstallError::Failed(m) if m.contains("spazio libero")));
    }
}
