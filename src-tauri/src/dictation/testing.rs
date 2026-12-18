//! Cartelle temporanee e un catalogo finto per i test: nessuna rete e nessun motore vero.

use super::catalog::{Asset, Catalog, DictationModel, EngineFile};
use super::layout::Layout;
use crate::net::DownloadError;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// Cartella temporanea che si elimina da sola.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("cc-dictation-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

const ENGINE_FILES: [(&str, &[u8]); 2] = [("whisper-cli.exe", b"programma finto"), ("ggml.dll", b"libreria finta")];
const BASE: &[u8] = b"modello base";
const SMALL: &[u8] = b"modello small, piu' grande";

/// Testo che vive quanto i test: il catalogo contiene solo riferimenti.
fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn fingerprint(content: &[u8]) -> &'static str {
    leaked(Sha256::digest(content).iter().map(|b| format!("{b:02x}")).collect())
}

fn asset(url: &'static str, content: &[u8]) -> Asset<'static> {
    Asset { url, bytes: content.len() as u64, sha256: fingerprint(content) }
}

/// Un catalogo con due file del motore e due modelli di pochi byte.
pub struct FakeCatalog {
    catalog: Catalog<'static>,
    archive: Vec<u8>,
}

impl FakeCatalog {
    pub fn new() -> Self {
        let names = ENGINE_FILES.map(|(name, _)| format!("Release/{name}"));
        let entries: Vec<(&str, &[u8])> =
            names.iter().zip(ENGINE_FILES).map(|(name, (_, content))| (name.as_str(), content)).collect();
        let archive = zip_of(&entries);
        let files = ENGINE_FILES.map(|(name, content)| EngineFile { name, sha256: fingerprint(content) });
        let catalog = Catalog {
            engine_archive: asset("https://example.test/engine.zip", &archive),
            engine_prefix: "Release/",
            engine_files: Box::leak(Box::new(files)),
            base: asset("https://example.test/base.bin", BASE),
            small: asset("https://example.test/small.bin", SMALL),
        };
        Self { catalog, archive }
    }

    pub fn catalog(&self) -> Catalog<'static> {
        self.catalog
    }

    /// Il download finto: scrive il contenuto giusto di `asset`, a meta' e poi per intero.
    pub fn serve(
        &self,
        asset: &Asset<'_>,
        dir: &Path,
        name: &str,
        on_progress: &dyn Fn(u64),
    ) -> Result<(), DownloadError> {
        let content: &[u8] = match asset.url {
            url if url == self.catalog.engine_archive.url => &self.archive,
            url if url == self.catalog.base.url => BASE,
            url if url == self.catalog.small.url => SMALL,
            other => panic!("download inatteso: {other}"),
        };
        on_progress(asset.bytes / 2);
        std::fs::write(dir.join(name), content).unwrap();
        on_progress(asset.bytes);
        Ok(())
    }

    /// La cartella dati con il motore e il modello base gia' installati.
    pub fn installed(&self, data_dir: &Path) -> Layout {
        let layout = Layout::new(data_dir);
        std::fs::create_dir_all(layout.engine_dir()).unwrap();
        std::fs::create_dir_all(layout.models_dir()).unwrap();
        for (name, content) in ENGINE_FILES {
            std::fs::write(layout.engine_file(name), content).unwrap();
        }
        std::fs::write(layout.model_file(DictationModel::Base), BASE).unwrap();
        layout
    }
}
