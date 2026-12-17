//! I progetti in memoria, gestiti da Tauri. Caricamento pigro: un progetto si
//! legge dal disco la prima volta che serve e poi resta in memoria (con il suo
//! `JsonFile`) fino alla chiusura dell'app. Leggere non crea mai il file: nasce
//! dal primo salvataggio, quindi con il Progetto spento non si scrive nulla.
//!
//! Tre livelli di lock, mai tenuti insieme durante una scrittura su disco da chi
//! legge: l'elenco dei progetti (solo per trovare o caricare la voce), il
//! salvataggio di una voce (serializza le modifiche, tenuto durante l'I/O) e il
//! dato (breve: copia e pubblicazione). Una modifica si applica a una copia, si
//! salva e solo poi si pubblica: se fallisce nulla cambia.

use super::files::{self, project_file};
use super::model::Project;
use crate::store::JsonFile;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Prefisso degli id delle proposte generati da `ProjectState::next_id`.
pub const PROPOSAL_ID_PREFIX: &str = "pp";

struct Entry {
    file: JsonFile<Project>,
    /// Serializza le modifiche (tenuto durante il salvataggio). Vero dopo
    /// `forget`: chi aveva gia' la voce non riscrive il file cancellato.
    forgotten: Mutex<bool>,
    project: Mutex<Project>,
}

#[derive(Default)]
pub struct ProjectState {
    entries: Mutex<HashMap<String, Arc<Entry>>>,
    sequence: AtomicU64,
}

/// Esito di una modifica: il valore di `f` e il progetto pubblicato.
pub struct Updated<R> {
    pub value: R,
    pub project: Project,
    /// Falso se `f` non ha cambiato nulla (niente salvataggio ne' evento).
    pub changed: bool,
}

impl ProjectState {
    /// Nuovo id `<prefisso>-<millisecondi>-<n>`: il contatore garantisce
    /// l'unicita' nello stesso millisecondo, i millisecondi tra un avvio e l'altro.
    pub fn next_id(&self, prefix: &str, now: i64) -> String {
        let n = self.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        format!("{prefix}-{now}-{n}")
    }

    /// Copia del progetto di `ws_id` (vuoto se non c'e' ancora un file).
    pub fn get(&self, dir: &Path, ws_id: &str) -> Result<Project, String> {
        let entry = self.entry(dir, ws_id)?;
        let project = lock(&entry.project).clone();
        Ok(project)
    }

    /// Applica `f` a una copia del progetto e, se l'ha cambiata, la salva e solo
    /// poi la pubblica. Se `f` o il salvataggio falliscono nulla cambia.
    pub fn update<R, E: From<String>>(
        &self,
        dir: &Path,
        ws_id: &str,
        f: impl FnOnce(&mut Project) -> Result<R, E>,
    ) -> Result<Updated<R>, E> {
        let entry = self.entry(dir, ws_id)?;
        let forgotten = lock(&entry.forgotten);
        if *forgotten {
            return Err(E::from(format!("progetto {ws_id}: workspace rimosso")));
        }
        let current = lock(&entry.project).clone();
        let mut next = current.clone();
        let value = f(&mut next)?;
        let changed = next != current;
        if changed {
            next.updated_at = next.updated_at.max(current.updated_at.saturating_add(1));
            entry.file.save(dir, &next)?;
            *lock(&entry.project) = next.clone();
        }
        Ok(Updated { value, project: next, changed })
    }

    /// Dimentica il progetto e cancella il suo file (il workspace e' stato rimosso).
    pub fn forget(&self, dir: &Path, ws_id: &str) {
        let removed = lock(&self.entries).remove(ws_id);
        match removed {
            Some(entry) => {
                // Aspetta una modifica in corso, poi impedisce le successive.
                *lock(&entry.forgotten) = true;
                files::delete(dir, &entry.file);
            }
            None => match project_file(ws_id) {
                Ok(file) => files::delete(dir, &file),
                Err(e) => log::warn!("progetto non eliminato: {e}"),
            },
        }
    }

    /// La voce di `ws_id`, letta dal disco la prima volta. La lettura avviene
    /// sotto il lock dell'elenco: e' una sola per progetto e per esecuzione.
    fn entry(&self, dir: &Path, ws_id: &str) -> Result<Arc<Entry>, String> {
        let mut entries = lock(&self.entries);
        if let Some(entry) = entries.get(ws_id) {
            return Ok(entry.clone());
        }
        let file = project_file(ws_id)?;
        let project = file.load(dir).value;
        let entry = Arc::new(Entry { file, forgotten: Mutex::new(false), project: Mutex::new(project) });
        entries.insert(ws_id.to_string(), entry.clone());
        Ok(entry)
    }
}

/// Un panico isolato non deve fermare il progetto: lo stato resta consistente
/// perche' cambia solo dopo un salvataggio riuscito.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
