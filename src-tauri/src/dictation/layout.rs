//! La cartella della dettatura su disco:
//!
//! ```text
//! <data_dir>/dictation/
//!   engine-<build>/   il motore e le sue librerie
//!   models/           un file per modello
//!   staging-<pid>/    download ed estrazione in corso; non sopravvive all'installazione
//! ```

use super::catalog::{Catalog, DictationModel, ENGINE_DIR};
use std::io;
use std::path::{Path, PathBuf};

const ROOT_DIR: &str = "dictation";
const MODELS_DIR: &str = "models";
const ENGINE_PREFIX: &str = "engine-";
const STAGING_PREFIX: &str = "staging-";

#[derive(Debug, Clone)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    pub fn new(data_dir: &Path) -> Self {
        Self { root: data_dir.join(ROOT_DIR) }
    }

    pub fn engine_dir(&self) -> PathBuf {
        self.root.join(ENGINE_DIR)
    }

    pub fn engine_file(&self, name: &str) -> PathBuf {
        self.engine_dir().join(name)
    }

    pub fn models_dir(&self) -> PathBuf {
        self.root.join(MODELS_DIR)
    }

    pub fn model_file(&self, model: DictationModel) -> PathBuf {
        self.models_dir().join(model.file_name())
    }

    /// Il percorso del modello visto dalla cartella del motore. Il motore riceve questo e non
    /// quello assoluto: con un profilo utente che contiene accenti va in crash.
    pub fn model_from_engine(model: DictationModel) -> PathBuf {
        Path::new("..").join(MODELS_DIR).join(model.file_name())
    }

    /// I file del motore ci sono tutti (l'impronta la controlla `verify` prima dell'uso).
    pub fn has_engine(&self, catalog: &Catalog<'_>) -> bool {
        catalog.engine_files.iter().all(|f| self.engine_file(f.name).is_file())
    }

    pub fn has_model(&self, model: DictationModel) -> bool {
        self.model_file(model).is_file()
    }

    /// Crea la cartella di lavoro di un'installazione, vuota.
    pub fn create_staging(&self) -> io::Result<Staging> {
        let path = self.root.join(format!("{STAGING_PREFIX}{}", std::process::id()));
        remove_dir_if_present(&path)?;
        std::fs::create_dir_all(&path)?;
        Ok(Staging { path })
    }

    /// Spazio occupato, in byte; quello che non si riesce a leggere non si conta.
    pub fn disk_bytes(&self) -> u64 {
        dir_bytes(&self.root)
    }

    /// Elimina un modello; senza altri modelli il motore non serve piu' e va via anche lui.
    pub fn remove_model(&self, model: DictationModel) -> io::Result<()> {
        match std::fs::remove_file(self.model_file(model)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        if self.has_any_model() {
            return Ok(());
        }
        self.remove_engine()
    }

    pub fn remove_engine(&self) -> io::Result<()> {
        remove_dir_if_present(&self.engine_dir())
    }

    fn has_any_model(&self) -> bool {
        DictationModel::ALL.into_iter().any(|model| self.has_model(model))
    }

    /// All'avvio: via i resti di un'installazione interrotta, i motori di altre versioni e
    /// un motore rimasto senza modelli.
    pub fn clean_up(&self) -> io::Result<()> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let keep_engine = self.has_any_model();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let stale_engine = name.starts_with(ENGINE_PREFIX) && !(keep_engine && name == ENGINE_DIR);
            if name.starts_with(STAGING_PREFIX) || stale_engine {
                remove_dir_if_present(&entry.path())?;
            }
        }
        Ok(())
    }
}

/// La cartella di lavoro di un'installazione: si elimina sempre, anche a meta' lavoro.
#[derive(Debug)]
pub struct Staging {
    path: PathBuf,
}

impl Staging {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(e) = remove_dir_if_present(&self.path) {
            // Ci riprova `clean_up` al prossimo avvio.
            log::warn!("file temporanei della dettatura non eliminati: {e}");
        }
    }
}

pub fn remove_dir_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn dir_bytes(dir: &Path) -> u64 {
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
    use crate::dictation::testing::{FakeCatalog, TempDir};

    #[test]
    fn nothing_is_installed_in_an_empty_folder() {
        let dir = TempDir::new("layout-empty");
        let layout = Layout::new(dir.path());
        assert!(!layout.has_engine(&FakeCatalog::new().catalog()));
        assert!(!layout.has_model(DictationModel::Base));
        assert_eq!(layout.disk_bytes(), 0);
        layout.clean_up().unwrap();
        layout.remove_model(DictationModel::Base).unwrap();
    }

    #[test]
    fn the_space_of_engine_and_models_is_counted() {
        let dir = TempDir::new("layout-size");
        let fake = FakeCatalog::new();
        let layout = fake.installed(dir.path());
        let engine: u64 = ["whisper-cli.exe", "ggml.dll"]
            .map(|name| std::fs::metadata(layout.engine_file(name)).unwrap().len())
            .iter()
            .sum();
        let model = std::fs::metadata(layout.model_file(DictationModel::Base)).unwrap().len();
        assert_eq!(layout.disk_bytes(), engine + model);
    }

    #[test]
    fn the_engine_goes_away_with_the_last_model() {
        let dir = TempDir::new("layout-remove");
        let layout = FakeCatalog::new().installed(dir.path());
        std::fs::write(layout.model_file(DictationModel::Small), b"small").unwrap();

        layout.remove_model(DictationModel::Base).unwrap();
        assert!(!layout.has_model(DictationModel::Base) && layout.engine_dir().is_dir());

        layout.remove_model(DictationModel::Small).unwrap();
        assert!(!layout.engine_dir().exists());
        assert_eq!(layout.disk_bytes(), 0);
    }

    #[test]
    fn startup_removes_leftovers_and_keeps_what_is_installed() {
        let dir = TempDir::new("layout-cleanup");
        let layout = FakeCatalog::new().installed(dir.path());
        let root = dir.path().join(ROOT_DIR);
        for stale in ["staging-1", "engine-b1"] {
            std::fs::create_dir_all(root.join(stale)).unwrap();
            std::fs::write(root.join(stale).join("resto"), b"x").unwrap();
        }
        layout.clean_up().unwrap();
        assert!(!root.join("staging-1").exists() && !root.join("engine-b1").exists());
        assert!(layout.engine_dir().is_dir() && layout.has_model(DictationModel::Base));

        std::fs::remove_file(layout.model_file(DictationModel::Base)).unwrap();
        layout.clean_up().unwrap();
        assert!(!layout.engine_dir().exists(), "un motore senza modelli non resta a occupare spazio");
    }

    #[test]
    fn a_staging_folder_starts_empty_and_is_always_removed() {
        let dir = TempDir::new("layout-staging");
        let layout = Layout::new(dir.path());
        let staging = layout.create_staging().unwrap();
        let path = staging.path().to_path_buf();
        std::fs::write(path.join("parziale"), b"x").unwrap();
        drop(staging);
        assert!(!path.exists());
    }

    #[test]
    fn the_engine_reaches_the_model_with_a_relative_path() {
        let dir = TempDir::new("layout-relative");
        let layout = FakeCatalog::new().installed(dir.path());
        assert!(layout.engine_dir().join(Layout::model_from_engine(DictationModel::Base)).is_file());
    }
}
