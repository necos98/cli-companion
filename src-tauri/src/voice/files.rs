//! I componenti su disco e la loro installazione:
//!
//! ```text
//! <data_dir>/voice/
//!   <componente>/     una cartella per componente, completa o assente
//!   staging-<pid>/    download ed estrazione in corso; non sopravvive all'installazione
//! ```
//!
//! Download, controllo dell'impronta ed estrazione avvengono nella cartella di lavoro: in
//! quelle definitive si arriva solo con un rename, a file completi e verificati.

use super::catalog::{Package, Packing};
use crate::packages::{
    dir_bytes, extract_tar_bz2, remove_dir_if_present, Downloads, Fetch, InstallError, InstallProgress, Staging,
    Verified, Wanted,
};
use crate::store::rename_retrying;
use std::io;
use std::path::{Path, PathBuf};

pub const ROOT_DIR: &str = "voice";
const ARCHIVE_FILE: &str = "archivio";

pub struct VoiceFiles<'a> {
    root: PathBuf,
    packages: &'a [Package<'a>],
}

impl<'a> VoiceFiles<'a> {
    pub fn new(data_dir: &Path, packages: &'a [Package<'a>]) -> Self {
        Self { root: data_dir.join(ROOT_DIR), packages }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// I file ci sono tutti (l'impronta si controlla con `check`, prima dell'uso).
    pub fn has(&self, package: &Package<'_>) -> bool {
        let dir = self.root.join(package.dir);
        package.files.iter().all(|file| dir.join(file.name).is_file())
    }

    pub fn disk_bytes(&self) -> u64 {
        dir_bytes(&self.root)
    }

    /// Scarica e installa i componenti che mancano. Un componente gia' installato resta anche
    /// se il successivo fallisce: la volta dopo si riparte da li'. Bloccante.
    pub fn install(
        &self,
        fetch: &Fetch<'_>,
        on_progress: &dyn Fn(InstallProgress),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), InstallError> {
        let missing: Vec<&Package<'_>> = self.packages.iter().filter(|package| !self.has(package)).collect();
        let total = missing.iter().map(|package| package.asset.bytes).sum();
        let downloads = Downloads::new(fetch, on_progress, cancelled, total);
        for package in missing {
            let staging = Staging::create(&self.root)?;
            let ready = staging.path().join(package.dir);
            std::fs::create_dir(&ready)?;
            match package.packing {
                Packing::TarBz2(prefix) => {
                    let archive = downloads.get(&package.asset, staging.path(), ARCHIVE_FILE)?;
                    let wanted = Wanted { prefix, files: package.files, max_file_bytes: package.max_file_bytes };
                    extract_tar_bz2(&archive, &ready, &wanted, cancelled)?;
                    downloads.expect_files(&ready, package.files)?;
                }
                Packing::Plain => {
                    for file in package.files {
                        downloads.get(&package.asset, &ready, file.name)?;
                    }
                }
            }
            downloads.stop_if_cancelled()?;
            // Un componente a cui manca qualche file non si ripara: si sostituisce.
            let dest = self.root.join(package.dir);
            remove_dir_if_present(&dest)?;
            rename_retrying(&ready, &dest)?;
        }
        Ok(())
    }

    /// Controlla che i file siano quelli fissati nel codice. Un componente alterato si elimina,
    /// cosi' la prossima installazione lo riscarica, e la risposta e' `false`. Bloccante.
    pub fn check(&self, verified: &Verified, cancelled: &dyn Fn() -> bool) -> io::Result<bool> {
        for package in self.packages {
            let dir = self.root.join(package.dir);
            for file in package.files {
                if !verified.matches(&dir.join(file.name), file.sha256, cancelled)? {
                    log::warn!("componente della voce con un'impronta inattesa ({}): eliminato", package.dir);
                    remove_dir_if_present(&dir)?;
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// Libera tutto lo spazio.
    pub fn remove(&self) -> io::Result<()> {
        remove_dir_if_present(&self.root)
    }

    /// All'avvio: via i resti di un'installazione interrotta e i componenti di altre versioni.
    pub fn clean_up(&self) -> io::Result<()> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let known = self.packages.iter().any(|package| name.to_str() == Some(package.dir));
            if !known && entry.file_type()?.is_dir() {
                remove_dir_if_present(&entry.path())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::DownloadError;
    use crate::packages::testing::{asset, fingerprint, tar_bz2_of, TempDir};
    use crate::packages::{Asset, PackedFile};
    use std::cell::RefCell;

    const LIBRARY: &[u8] = b"libreria finta";
    const MODEL: &[u8] = b"modello finto";

    /// Un componente in un archivio e uno di un file solo.
    struct Fake {
        archive: Vec<u8>,
        packages: Vec<Package<'static>>,
    }

    impl Fake {
        fn new() -> Self {
            let archive = tar_bz2_of(&[("motore/lib/a.dll", LIBRARY), ("motore/bin/b.exe", b"non serve")]);
            let files = |name, content| -> &'static [PackedFile<'static>] {
                Box::leak(Box::new([PackedFile { name, sha256: fingerprint(content) }]))
            };
            let package = |dir, asset, packing, files| Package {
                dir,
                title: "",
                source: "",
                licence: "",
                asset,
                packing,
                files,
                max_file_bytes: 1024,
            };
            let packages = vec![
                package(
                    "motore-1",
                    asset("https://example.test/a", &archive),
                    Packing::TarBz2("motore/lib/"),
                    files("a.dll", LIBRARY),
                ),
                package("modello-1", asset("https://example.test/b", MODEL), Packing::Plain, files("m.onnx", MODEL)),
            ];
            Self { archive, packages }
        }

        fn serve(&self, asset: &Asset<'_>, dir: &Path, name: &str, on: &dyn Fn(u64)) -> Result<(), DownloadError> {
            let content = if asset.url.ends_with("/a") { &self.archive } else { MODEL };
            on(asset.bytes / 2);
            std::fs::write(dir.join(name), content).unwrap();
            Ok(())
        }

        fn install(&self, files: &VoiceFiles<'_>) -> Vec<InstallProgress> {
            let seen = RefCell::new(Vec::new());
            let fetch =
                |a: &Asset<'_>, d: &Path, n: &str, p: &dyn Fn(u64), _: &dyn Fn() -> bool| self.serve(a, d, n, p);
            files.install(&fetch, &|p| seen.borrow_mut().push(p), &|| false).unwrap();
            seen.into_inner()
        }
    }

    fn complete(files: &VoiceFiles<'_>) -> bool {
        files.packages.iter().all(|package| files.has(package))
    }

    fn folders(files: &VoiceFiles<'_>) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(files.root())
            .map(|entries| entries.map(|e| e.unwrap().file_name().into_string().unwrap()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn everything_is_installed_with_a_growing_progress() {
        let (dir, fake) = (TempDir::new("voice-ok"), Fake::new());
        let files = VoiceFiles::new(dir.path(), &fake.packages);
        assert!(!complete(&files));
        let progress = fake.install(&files);
        assert!(complete(&files) && files.check(&Verified::default(), &|| false).unwrap());
        assert_eq!(folders(&files), ["modello-1", "motore-1"]);
        assert_eq!(files.disk_bytes(), (LIBRARY.len() + MODEL.len()) as u64);
        let total = (fake.archive.len() + MODEL.len()) as u64;
        assert!(progress.iter().all(|p| p.total_bytes == total));
        assert!(progress.windows(2).all(|pair| pair[0].done_bytes <= pair[1].done_bytes));
        assert_eq!(progress.last().unwrap().done_bytes, total);
        assert!(fake.install(&files).is_empty(), "nulla da riscaricare");
    }

    #[test]
    fn a_component_installed_before_a_failure_is_kept() {
        let (dir, fake) = (TempDir::new("voice-half"), Fake::new());
        let files = VoiceFiles::new(dir.path(), &fake.packages);
        let fetch = |asset: &Asset<'_>, d: &Path, n: &str, p: &dyn Fn(u64), _: &dyn Fn() -> bool| {
            if asset.url.ends_with("/a") {
                return fake.serve(asset, d, n, p);
            }
            std::fs::write(d.join(n), b"mezzo").unwrap();
            Err(DownloadError::Failed("rete assente".into()))
        };
        let failed = files.install(&fetch, &|_| {}, &|| false);
        assert_eq!(failed, Err(InstallError::Failed("rete assente".into())));
        assert_eq!(folders(&files), ["motore-1"]);
        assert!(!complete(&files));
    }

    #[test]
    fn a_wrong_fingerprint_or_a_cancellation_installs_nothing() {
        let (dir, fake) = (TempDir::new("voice-hash"), Fake::new());
        let files = VoiceFiles::new(dir.path(), &fake.packages);
        let altered = |_: &Asset<'_>, d: &Path, n: &str, _: &dyn Fn(u64), _: &dyn Fn() -> bool| {
            std::fs::write(d.join(n), b"altro").unwrap();
            Ok(())
        };
        let result = files.install(&altered, &|_| {}, &|| false);
        assert!(matches!(result, Err(InstallError::Failed(m)) if m.contains("impronta")));
        let good = |a: &Asset<'_>, d: &Path, n: &str, p: &dyn Fn(u64), _: &dyn Fn() -> bool| fake.serve(a, d, n, p);
        assert_eq!(files.install(&good, &|_| {}, &|| true), Err(InstallError::Cancelled));
        assert!(folders(&files).is_empty());
    }

    #[test]
    fn altered_files_are_removed_and_missing_ones_are_an_error() {
        let (dir, fake) = (TempDir::new("voice-altered"), Fake::new());
        let files = VoiceFiles::new(dir.path(), &fake.packages);
        fake.install(&files);
        std::fs::write(files.root().join("motore-1/a.dll"), b"una libreria estranea").unwrap();
        let verified = Verified::default();
        assert!(!files.check(&verified, &|| false).unwrap());
        assert_eq!(folders(&files), ["modello-1"]);
        assert_eq!(files.check(&verified, &|| false).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn startup_removes_leftovers_and_other_versions() {
        let (dir, fake) = (TempDir::new("voice-cleanup"), Fake::new());
        let files = VoiceFiles::new(dir.path(), &fake.packages);
        files.clean_up().unwrap();
        fake.install(&files);
        for stale in ["staging-1", "motore-0"] {
            std::fs::create_dir_all(files.root().join(stale)).unwrap();
        }
        files.clean_up().unwrap();
        assert_eq!(folders(&files), ["modello-1", "motore-1"]);
        files.remove().unwrap();
        assert!(!files.root().exists());
    }
}
