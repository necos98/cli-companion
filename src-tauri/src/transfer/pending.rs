//! I workspace importati che aspettano la loro cartella: restano qui, fuori dall'elenco, finche' non
//! la si clona o la si sceglie. Cosi' non si perdono e non ci sono workspace rotti.

use super::data_files::PENDING_FILE;
use super::places::Place;
use super::session::TransferState;
use crate::git::RepoSource;
use crate::store::{adopt_envelope, data_dir, JsonFile, JsonStore};
use crate::workspaces::{unify_group_names, Workspace};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::Manager;
use ts_rs::TS;

const NOT_FOUND: &str = "il workspace da completare non c'è più";

static FILE: JsonFile<Vec<PendingWorkspace>> = JsonFile::new(PENDING_FILE, &[adopt_envelope]);

pub(super) type PendingStore = JsonStore<Vec<PendingWorkspace>>;

pub(super) fn new_store() -> PendingStore {
    JsonStore::new(&FILE)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct PendingWorkspace {
    /// Con la cartella che dovrebbe avere qui.
    pub workspace: Workspace,
    pub repositories: Vec<RepoSource>,
    pub manual: Vec<String>,
}

/// Un workspace da completare, per l'interfaccia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferPending")]
pub struct PendingView {
    pub id: String,
    pub name: String,
    pub archived: bool,
    pub place: Place,
    pub repositories: Vec<RepoSource>,
    pub manual: Vec<String>,
}

impl PendingWorkspace {
    pub(super) fn view(&self) -> PendingView {
        PendingView {
            id: self.workspace.id.clone(),
            name: self.workspace.name.clone(),
            archived: self.workspace.archived,
            place: Place::of(&self.workspace),
            repositories: self.repositories.clone(),
            manual: self.manual.clone(),
        }
    }
}

pub fn load_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<TransferState>().pending.load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, workspace da completare non caricati: {e}"),
    }
}

pub(super) fn find(store: &PendingStore, id: &str) -> Result<PendingWorkspace, String> {
    store.read(|list| list.iter().find(|p| p.workspace.id == id).cloned()).ok_or_else(|| NOT_FOUND.to_string())
}

/// Cambia la cartella che il workspace dovra' avere.
pub(super) fn relocate(store: &PendingStore, dir: &Path, id: &str, place: Place) -> Result<(), String> {
    store.update(dir, |list| {
        let pending = list.iter_mut().find(|p| p.workspace.id == id).ok_or_else(|| NOT_FOUND.to_string())?;
        place.apply_to(&mut pending.workspace);
        Ok(())
    })?;
    Ok(())
}

pub(super) fn remove(store: &PendingStore, dir: &Path, id: &str) -> Result<(), String> {
    store.update(dir, |list| {
        list.retain(|p| p.workspace.id != id);
        Ok(())
    })?;
    Ok(())
}

/// Il workspace ha la sua cartella: entra nell'elenco. Prima si aggiunge, poi si toglie da qui: se ci si
/// ferma in mezzo non si perde, e riprovando non si duplica.
pub(super) fn complete(
    store: &PendingStore,
    workspaces: &JsonStore<Vec<Workspace>>,
    dir: &Path,
    id: &str,
) -> Result<(), String> {
    let ws = find(store, id)?.workspace;
    let key = Place::of(&ws).key();
    workspaces.update(dir, |list| {
        if list.iter().any(|w| w.id == ws.id) {
            return Ok(());
        }
        if let Some(other) = list.iter().find(|w| Place::of(w).key() == key) {
            return Err(format!("la cartella è già del workspace “{}”", other.name));
        }
        list.push(ws);
        unify_group_names(list);
        Ok(())
    })?;
    remove(store, dir, id)
}
