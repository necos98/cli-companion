//! Estrazione di file noti da un archivio. Si cercano solo i nomi chiesti: un percorso
//! scritto nell'archivio non decide mai dove si scrive, quindi una voce come `../../x.dll`
//! non puo' uscire dalla cartella di destinazione.

use super::PackedFile;
use bzip2::read::BzDecoder;
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::Path;
use zip::result::ZipError;
use zip::ZipArchive;

/// Byte copiati fra un controllo dell'annullamento e il successivo.
const COPY_CHUNK_BYTES: usize = 256 * 1024;

/// Cosa estrarre.
pub(crate) struct Wanted<'a> {
    /// Cartella dei file dentro l'archivio, con la barra finale.
    pub prefix: &'a str,
    pub files: &'a [PackedFile<'a>],
    /// Dimensione massima di un singolo file estratto.
    pub max_file_bytes: u64,
}

/// Estrae in `dest` (cartella esistente) i file chiesti, senza verificarne le impronte.
/// `Interrupted` se `cancelled`. Bloccante.
pub(crate) fn extract_zip(
    archive: &Path,
    dest: &Path,
    wanted: &Wanted<'_>,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<()> {
    let mut zip = ZipArchive::new(File::open(archive)?).map_err(zip_error)?;
    for file in wanted.files {
        let mut entry = zip.by_name(&format!("{}{}", wanted.prefix, file.name)).map_err(zip_error)?;
        write_file(&mut entry, &dest.join(file.name), wanted.max_file_bytes, cancelled)?;
    }
    Ok(())
}

/// Come `extract_zip`, da un `.tar.bz2`. Si legge una volta sola, fino all'ultimo file chiesto.
pub(crate) fn extract_tar_bz2(
    archive: &Path,
    dest: &Path,
    wanted: &Wanted<'_>,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<()> {
    let mut tar = tar::Archive::new(BzDecoder::new(BufReader::new(File::open(archive)?)));
    let mut missing: Vec<(String, &str)> =
        wanted.files.iter().map(|file| (format!("{}{}", wanted.prefix, file.name), file.name)).collect();
    for entry in tar.entries()? {
        if missing.is_empty() {
            break;
        }
        if cancelled() {
            return Err(interrupted());
        }
        let mut entry = entry?;
        // Un collegamento con il nome giusto non e' il file.
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let Some(at) = missing.iter().position(|(path, _)| *entry.path_bytes() == *path.as_bytes()) else { continue };
        let (_, name) = missing.swap_remove(at);
        write_file(&mut entry, &dest.join(name), wanted.max_file_bytes, cancelled)?;
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::InvalidData, "archivio incompleto"))
    }
}

fn write_file(source: &mut impl Read, path: &Path, max: u64, cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    let mut out = File::create_new(path)?;
    let mut chunk = vec![0u8; COPY_CHUNK_BYTES];
    let mut written = 0u64;
    loop {
        if cancelled() {
            return Err(interrupted());
        }
        let read = match source.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        written += read as u64;
        if written > max {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "file dell'archivio troppo grande"));
        }
        out.write_all(&chunk[..read])?;
    }
    out.sync_all()
}

fn interrupted() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "annullato")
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
    use crate::packages::testing::{tar_bz2_of, zip_of, TempDir};

    type Extract = fn(&Path, &Path, &Wanted<'_>, &dyn Fn() -> bool) -> io::Result<()>;
    type Pack = fn(&[(&str, &[u8])]) -> Vec<u8>;

    const FORMATS: [(&str, Pack, Extract); 2] = [("zip", zip_of, extract_zip), ("tar", tar_bz2_of, extract_tar_bz2)];
    const FILES: [PackedFile<'static>; 2] =
        [PackedFile { name: "motore.exe", sha256: "" }, PackedFile { name: "motore.dll", sha256: "" }];
    const WANTED: Wanted<'static> = Wanted { prefix: "Release/", files: &FILES, max_file_bytes: 16 };

    /// Estrae `content` in `<cartella>/out`.
    fn run(name: &str, content: &[u8], extract: Extract, cancelled: bool) -> (TempDir, io::Result<()>) {
        let dir = TempDir::new(name);
        let archive = dir.path().join("archivio");
        std::fs::write(&archive, content).unwrap();
        let dest = dir.path().join("out");
        std::fs::create_dir(&dest).unwrap();
        let result = extract(&archive, &dest, &WANTED, &|| cancelled);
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
        for (format, pack, extract) in FORMATS {
            let archive = pack(&[
                ("../evil.dll", b"fuori"),
                ("Release/../../evil.dll", b"fuori"),
                ("C:/evil.dll", b"fuori"),
                ("Release/motore.exe", b"exe"),
                ("Release/altro.exe", b"non serve"),
                ("Release/motore.dll", b"dll"),
            ]);
            let (dir, result) = run(&format!("slip-{format}"), &archive, extract, false);
            result.unwrap();
            assert_eq!(names_in(&dir.path().join("out")), ["motore.dll", "motore.exe"], "{format}");
            assert_eq!(names_in(dir.path()), ["archivio", "out"], "{format}");
            assert_eq!(std::fs::read(dir.path().join("out/motore.exe")).unwrap(), b"exe");
        }
    }

    #[test]
    fn an_incomplete_or_damaged_archive_is_an_error() {
        for (format, pack, extract) in FORMATS {
            let missing = run(&format!("missing-{format}"), &pack(&[("Release/motore.exe", b"exe")]), extract, false).1;
            assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::InvalidData, "{format}");
            assert!(run(&format!("damaged-{format}"), b"non e' un archivio", extract, false).1.is_err(), "{format}");
        }
    }

    #[test]
    fn a_file_that_expands_too_much_stops_the_extraction() {
        for (format, pack, extract) in FORMATS {
            let archive = pack(&[("Release/motore.exe", &[7; 17]), ("Release/motore.dll", b"dll")]);
            let result = run(&format!("large-{format}"), &archive, extract, false).1;
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData, "{format}");
        }
    }

    #[test]
    fn the_extraction_can_be_cancelled() {
        for (format, pack, extract) in FORMATS {
            let archive = pack(&[("Release/motore.exe", b"exe"), ("Release/motore.dll", b"dll")]);
            let result = run(&format!("cancel-{format}"), &archive, extract, true).1;
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted, "{format}");
        }
    }
}
