//! Estrazione del motore dall'archivio ufficiale. Si cercano solo i nomi del
//! catalogo: un percorso scritto nell'archivio non decide mai dove si scrive, quindi
//! una voce come `../../x.dll` non puo' uscire dalla cartella di destinazione.

use super::catalog::Catalog;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use zip::result::ZipError;
use zip::ZipArchive;

/// Dimensione massima di un singolo file estratto (il piu' grande e' circa 1,4 MB).
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// Estrae in `dest` (cartella esistente) i file del motore. Non ne verifica le impronte. Bloccante.
pub fn extract_engine(archive: &Path, dest: &Path, catalog: &Catalog<'_>) -> io::Result<()> {
    let mut zip = ZipArchive::new(File::open(archive)?).map_err(zip_error)?;
    for file in catalog.engine_files {
        let entry = zip.by_name(&format!("{}{}", catalog.engine_prefix, file.name)).map_err(zip_error)?;
        let mut out = File::create_new(dest.join(file.name))?;
        // Un byte oltre il limite basta a riconoscere una voce che si espande troppo.
        let written = io::copy(&mut entry.take(MAX_FILE_BYTES + 1), &mut out)?;
        if written > MAX_FILE_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "file dell'archivio troppo grande"));
        }
        out.sync_all()?;
    }
    Ok(())
}

fn zip_error(error: ZipError) -> io::Error {
    match error {
        ZipError::Io(e) => e,
        other => io::Error::new(io::ErrorKind::InvalidData, other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::testing::{zip_of, FakeCatalog, TempDir};

    fn extract(entries: &[(&str, &[u8])], name: &str) -> (TempDir, io::Result<()>) {
        let dir = TempDir::new(name);
        let archive = dir.path().join("engine.zip");
        std::fs::write(&archive, zip_of(entries)).unwrap();
        let dest = dir.path().join("out");
        std::fs::create_dir(&dest).unwrap();
        let result = extract_engine(&archive, &dest, &FakeCatalog::new().catalog());
        (dir, result)
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn only_the_listed_files_are_written_and_never_outside_the_folder() {
        let (dir, result) = extract(
            &[
                ("../evil.dll", b"fuori"),
                ("Release/../../evil.dll", b"fuori"),
                ("C:/evil.dll", b"fuori"),
                ("Release/whisper-cli.exe", b"exe"),
                ("Release/ggml.dll", b"dll"),
                ("Release/altro.exe", b"non serve"),
            ],
            "zip-slip",
        );
        result.unwrap();
        assert_eq!(names_in(&dir.path().join("out")), ["ggml.dll", "whisper-cli.exe"]);
        assert_eq!(names_in(dir.path()), ["engine.zip", "out"]);
    }

    #[test]
    fn an_incomplete_or_damaged_archive_is_an_error() {
        let (_dir, missing) = extract(&[("Release/whisper-cli.exe", b"exe")], "zip-missing");
        assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::InvalidData);

        let dir = TempDir::new("zip-damaged");
        let archive = dir.path().join("engine.zip");
        std::fs::write(&archive, b"non e' uno zip").unwrap();
        assert!(extract_engine(&archive, dir.path(), &FakeCatalog::new().catalog()).is_err());
    }
}
