//! Salvataggio di un file dall'editor della tab File (`files_write`).
//!
//! - Il percorso si risolve con `Root::locate`: deve restare dentro la radice reale (un
//!   link che esce, o un link rotto al posto del file, e' un errore). Un file nuovo si
//!   crea solo se richiesto, in una cartella esistente dentro la radice.
//! - Il salvataggio sostituisce il file solo se ha ancora l'impronta letta all'apertura
//!   (`expected_hash`): altrimenti un agente lo ha cambiato e la risposta e' un conflitto
//!   con lo stato attuale. Il controllo si ripete subito prima di scrivere (`WriteMode`).
//! - Fine riga e BOM sono quelli del file (l'editor manda testo con `\n`); il tetto e'
//!   quello della lettura (`MAX_READ_BYTES`): un file che non si apre non si salva.
//! - Si salvano solo file di testo UTF-8: un binario o un testo letto con byte
//!   sostituiti (`lossy`) verrebbe alterato.

use super::content::{classify, MAX_READ_BYTES};
use super::dto::{FilesContent, FilesWriteOutcome};
use super::fs::{FileSystem, RawBody, RawFile, WriteDone, WriteMode};
use super::root::{Located, Root};
use super::text::{encode, eol_for_save, is_content_hash};
use super::viewable::is_openable_file;
use crate::automation::join_path;
use crate::platform::TargetKind;
use crate::validate::{clip, WINDOWS_IGNORED_TAIL};

/// Nomi riservati di Windows: un file `nul.txt` scriverebbe nel dispositivo.
const WINDOWS_RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2",
    "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];
/// Caratteri che Windows non ammette nei nomi (`:` e `\` li rifiuta gia' `path`).
const WINDOWS_FORBIDDEN: [char; 6] = ['<', '>', '"', '|', '?', '*'];

/// Cosa salvare.
#[derive(Debug, Clone, Copy)]
pub struct WriteRequest<'a> {
    /// Il testo dell'editor (con `\n`; un `\r\n` si normalizza).
    pub text: &'a str,
    /// Impronta del file all'apertura (`FilesContent::hash`); `None` per un file nuovo.
    pub expected_hash: Option<&'a str>,
    /// Crea il file se non esiste; senza, un file che manca e' un errore.
    pub create: bool,
}

/// Salva `rel` (gia' validato con `path::rel_path`) sotto la radice.
pub fn write_file(
    fs: &dyn FileSystem,
    root: &Root,
    rel: &[&str],
    req: WriteRequest,
) -> Result<FilesWriteOutcome, String> {
    if req.expected_hash.is_some_and(|h| !is_content_hash(h)) {
        return Err("impronta del file non valida".to_string());
    }
    // L'editor non puo' mandare piu' di quanto il file possa contenere: un `\n` diventa al piu' due byte.
    if req.text.len() as u64 > MAX_READ_BYTES {
        return Err(too_large());
    }
    let (name, parent) = rel.split_last().ok_or("percorso vuoto")?;
    let dir = root.locate(fs, parent)?;
    if !fs.is_dir(&dir.path)? {
        return Err(format!("non e' una cartella: {}", clip(&parent.join("/"))));
    }
    match root.locate(fs, rel) {
        Ok(file) => replace(fs, rel, &file, req),
        Err(e) => {
            let target = join_path(root.kind, &dir.path, name);
            // Qualcosa c'e' ma non si risolve dentro la radice: un link che esce o rotto.
            if fs.exists(&target)? {
                return Err(e);
            }
            let mut real = dir.rel;
            real.push(name.to_string());
            create(fs, root.kind, rel, Located { path: target, rel: real }, req)
        }
    }
}

/// Sostituisce un file esistente, se e' ancora quello aperto.
fn replace(fs: &dyn FileSystem, rel: &[&str], file: &Located, req: WriteRequest) -> Result<FilesWriteOutcome, String> {
    let openable = is_openable_file(rel, file);
    let current = classify(fs.read(&file.path, MAX_READ_BYTES)?, openable);
    if current.too_large {
        return Err(too_large());
    }
    let Some(hash) = current.hash.clone().filter(|h| req.expected_hash == Some(h.as_str())) else {
        return Ok(FilesWriteOutcome::Conflict { current: Some(current) });
    };
    let text = match &current.text {
        Some(t) if !current.lossy => t,
        Some(_) => return Err("il file non e' UTF-8 valido: salvarlo lo altererebbe".to_string()),
        None => return Err("il file e' binario: non si salva dall'editor".to_string()),
    };
    let bytes = encode(req.text, eol_for_save(Some(text.as_bytes())), current.bom);
    check_size(&bytes)?;
    match fs.write(&file.path, &bytes, WriteMode::Replace { expected_hash: &hash })? {
        WriteDone::Written => Ok(saved(bytes, openable)),
        WriteDone::Changed => conflict_now(fs, &file.path, openable),
    }
}

/// Crea un file che non c'e', se richiesto: senza BOM, con fine riga LF.
fn create(
    fs: &dyn FileSystem,
    kind: TargetKind,
    rel: &[&str],
    file: Located,
    req: WriteRequest,
) -> Result<FilesWriteOutcome, String> {
    // Aperto e poi cancellato da un agente: non si ricrea senza chiedere.
    if req.expected_hash.is_some() {
        return Ok(FilesWriteOutcome::Conflict { current: None });
    }
    if !req.create {
        return Err(format!("il file non esiste: {}", clip(&rel.join("/"))));
    }
    check_new_name(kind, rel.last().copied().unwrap_or_default())?;
    let openable = is_openable_file(rel, &file);
    let bytes = encode(req.text, eol_for_save(None), false);
    check_size(&bytes)?;
    match fs.write(&file.path, &bytes, WriteMode::Create)? {
        WriteDone::Written => Ok(saved(bytes, openable)),
        WriteDone::Changed => conflict_now(fs, &file.path, openable),
    }
}

/// Un nome che Windows accetterebbe come un altro file (`a.txt.` e' `a.txt`) o come un
/// dispositivo (`nul`, `com1.log`) non si crea. Solo per i workspace sul disco di Windows.
fn check_new_name(kind: TargetKind, name: &str) -> Result<(), String> {
    if kind != TargetKind::Windows || !cfg!(windows) {
        return Ok(());
    }
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
    let bad = name.ends_with(WINDOWS_IGNORED_TAIL)
        || name.contains(WINDOWS_FORBIDDEN)
        || WINDOWS_RESERVED.contains(&stem.as_str());
    if bad {
        Err(format!("nome di file non valido su Windows: {}", clip(name)))
    } else {
        Ok(())
    }
}

fn check_size(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_READ_BYTES {
        Err(too_large())
    } else {
        Ok(())
    }
}

fn too_large() -> String {
    format!("il file supera il limite dell'editor ({} KiB)", MAX_READ_BYTES / 1024)
}

/// Lo stato del file appena scritto.
fn saved(bytes: Vec<u8>, openable: bool) -> FilesWriteOutcome {
    let file = RawFile { size: bytes.len() as u64, body: RawBody::Bytes(bytes) };
    FilesWriteOutcome::Saved { file: classify(file, openable) }
}

/// Il file e' cambiato fra il primo controllo e la scrittura: lo stato attuale, se c'e'.
fn conflict_now(fs: &dyn FileSystem, path: &str, openable: bool) -> Result<FilesWriteOutcome, String> {
    let current: Option<FilesContent> = match fs.exists(path)? {
        true => Some(classify(fs.read(path, MAX_READ_BYTES)?, openable)),
        false => None,
    };
    Ok(FilesWriteOutcome::Conflict { current })
}

#[cfg(test)]
mod tests;
