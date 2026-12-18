//! La copia della configurazione fatta prima di un import, e il ritorno a quella copia. Un segno su
//! disco dice che l'import e' a meta': se l'app si chiude, il ripristino avviene al prossimo avvio,
//! prima che qualcuno legga i file.

use super::data_files::included_names;
use crate::store::{data_dir, write_atomic_bytes};
use chrono::{DateTime, Utc};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

pub(super) const BACKUPS_DIR: &str = "config-backups";
/// Contiene il nome della copia da ripristinare.
pub(super) const MARKER: &str = "in-progress";
/// UTC, ordinabile: e' il nome della cartella.
const STAMP_FORMAT: &str = "%Y%m%d-%H%M%S%3f";
const BACKUPS_KEPT: usize = 5;

pub(super) struct Backup {
    dir: PathBuf,
    folder: PathBuf,
}

impl Backup {
    /// Copia la configurazione di `dir`. Da qui a `finish` l'import risulta a meta'.
    pub(super) fn create(dir: &Path, now: DateTime<Utc>) -> Result<Self, String> {
        let fail = |e: io::Error| format!("copia di sicurezza non riuscita, non ho cambiato nulla: {e}");
        let root = dir.join(BACKUPS_DIR);
        fs::create_dir_all(&root).map_err(fail)?;
        if root.join(MARKER).exists() {
            return Err("un import precedente non è stato annullato del tutto: riavvia l'app e riprova".to_string());
        }
        let stamp = free_stamp(&root, now);
        let backup = Self { dir: dir.to_path_buf(), folder: root.join(&stamp) };
        fs::create_dir(&backup.folder).map_err(fail)?;
        let copied = included_names()
            .try_for_each(|name| copy(&backup.dir.join(name), &backup.folder.join(name)))
            .and_then(|()| write_atomic_bytes(&root.join(MARKER), stamp.as_bytes()));
        if let Err(e) = copied {
            if let Err(e) = fs::remove_dir_all(&backup.folder) {
                log::warn!("copia di sicurezza incompleta non eliminata: {e}");
            }
            return Err(fail(e));
        }
        Ok(backup)
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Riporta la configurazione alla copia; cio' che allora non c'era si toglie. Si puo' ripetere.
    pub(super) fn restore(&self) -> io::Result<()> {
        for name in included_names() {
            let (saved, current) = (self.folder.join(name), self.dir.join(name));
            if current.is_dir() {
                fs::remove_dir_all(&current)?;
            }
            if saved.is_file() {
                write_atomic_bytes(&current, &fs::read(&saved)?)?;
            } else if saved.is_dir() {
                copy(&saved, &current)?;
            } else {
                ignore_missing(fs::remove_file(&current))?;
            }
        }
        Ok(())
    }

    /// L'import e' concluso (applicato o annullato): la copia resta, il segno si toglie.
    pub(super) fn finish(&self) -> Result<(), String> {
        let root = self.dir.join(BACKUPS_DIR);
        ignore_missing(fs::remove_file(root.join(MARKER))).map_err(|e| format!("import non concluso: {e}"))?;
        prune(&root);
        Ok(())
    }
}

/// Annulla un import interrotto dalla chiusura dell'app. Da chiamare prima di caricare i file.
pub fn recover_at_startup(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => match recover(&dir) {
            Ok(false) => {}
            Ok(true) => log::warn!("import interrotto: ripristinata la configurazione di prima"),
            Err(e) => log::error!("import interrotto, configurazione di prima non ripristinata: {e}"),
        },
        Err(e) => log::error!("cartella dati non disponibile, import interrotti non controllati: {e}"),
    }
}

/// `true` se c'era un import a meta' ed e' stato annullato.
pub(super) fn recover(dir: &Path) -> Result<bool, String> {
    let root = dir.join(BACKUPS_DIR);
    let stamp = match fs::read_to_string(root.join(MARKER)) {
        Ok(stamp) => stamp,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    let folder = root.join(&stamp);
    if !is_stamp(&stamp) || !folder.is_dir() {
        return Err(format!("la copia non c'è in {}", root.display()));
    }
    let backup = Backup { dir: dir.to_path_buf(), folder };
    backup.restore().map_err(|e| e.to_string())?;
    backup.finish()?;
    Ok(true)
}

fn is_stamp(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_digit() || c == '-')
}

fn free_stamp(root: &Path, mut now: DateTime<Utc>) -> String {
    loop {
        let stamp = now.format(STAMP_FORMAT).to_string();
        if !root.join(&stamp).exists() {
            return stamp;
        }
        now += chrono::Duration::milliseconds(1);
    }
}

/// Copia un file o una cartella; cio' che manca non e' un errore. I collegamenti non si seguono.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let kind = match fs::symlink_metadata(from) {
        Ok(meta) => meta.file_type(),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if kind.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        fs::copy(from, to)?;
    }
    Ok(())
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    result.or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

fn prune(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else { return };
    let mut stamps: Vec<String> =
        entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|name| is_stamp(name)).collect();
    stamps.sort();
    for old in &stamps[..stamps.len().saturating_sub(BACKUPS_KEPT)] {
        if let Err(e) = fs::remove_dir_all(root.join(old)) {
            log::warn!("vecchia copia della configurazione non eliminata: {e}");
        }
    }
}
