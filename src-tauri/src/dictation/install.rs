//! Installazione del motore e di un modello: download, controllo dell'impronta ed
//! estrazione avvengono in una cartella di lavoro; nelle cartelle definitive si arriva
//! solo con un rename, a file completi e verificati.

use super::catalog::{Catalog, DictationModel};
use super::layout::Layout;
use crate::packages::{
    extract_zip, remove_dir_if_present, Asset, Downloads, Fetch, InstallError, InstallProgress, Wanted,
};
use crate::store::rename_retrying;
use std::path::{Path, PathBuf};

const ARCHIVE_FILE: &str = "engine.zip";
const MODEL_FILE: &str = "model.bin";
const EXTRACTED_DIR: &str = "engine";
/// Dimensione massima di un singolo file del motore (il piu' grande e' circa 1,4 MB).
const MAX_ENGINE_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// Un'installazione: cosa puo' essere scaricato, come, e chi la segue.
pub struct Installer<'a> {
    pub layout: &'a Layout,
    pub catalog: &'a Catalog<'a>,
    pub fetch: &'a Fetch<'a>,
    pub on_progress: &'a dyn Fn(InstallProgress),
    pub cancelled: &'a dyn Fn() -> bool,
}

impl Installer<'_> {
    /// Installa `model` e, se manca, il motore. Gia' installati: non scarica nulla. Bloccante.
    pub fn run(&self, model: DictationModel) -> Result<(), InstallError> {
        let engine = (!self.layout.has_engine(self.catalog)).then_some(self.catalog.engine_archive);
        let weights = (!self.layout.has_model(model)).then(|| self.catalog.model(model));
        if engine.is_none() && weights.is_none() {
            return Ok(());
        }
        let total = [engine, weights].iter().flatten().map(|asset| asset.bytes).sum();
        let downloads = Downloads::new(self.fetch, self.on_progress, self.cancelled, total);
        let staging = self.layout.create_staging()?;

        let engine = match engine {
            Some(asset) => Some(self.prepare_engine(&downloads, &asset, staging.path())?),
            None => None,
        };
        let weights = match weights {
            Some(asset) => Some(downloads.get(&asset, staging.path(), MODEL_FILE)?),
            None => None,
        };

        downloads.stop_if_cancelled()?;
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
    fn prepare_engine(
        &self,
        downloads: &Downloads<'_>,
        asset: &Asset<'_>,
        staging: &Path,
    ) -> Result<PathBuf, InstallError> {
        let archive = downloads.get(asset, staging, ARCHIVE_FILE)?;
        let dest = staging.join(EXTRACTED_DIR);
        std::fs::create_dir(&dest)?;
        let files = self.catalog.engine_files;
        let wanted = Wanted { prefix: self.catalog.engine_prefix, files, max_file_bytes: MAX_ENGINE_FILE_BYTES };
        extract_zip(&archive, &dest, &wanted, self.cancelled)?;
        downloads.expect_files(&dest, files)?;
        Ok(dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::testing::FakeCatalog;
    use crate::net::DownloadError;
    use crate::packages::testing::TempDir;
    use std::cell::RefCell;

    /// Installa il modello base con un download finto; restituisce l'esito e l'avanzamento ricevuto.
    fn install(
        layout: &Layout,
        fake: &FakeCatalog,
        fetch: &Fetch<'_>,
        cancelled: &dyn Fn() -> bool,
    ) -> (Result<(), InstallError>, Vec<InstallProgress>) {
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
}
