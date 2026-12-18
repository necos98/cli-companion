//! Predefiniti dei nuovi workspace (preferenza dell'app): tetto dei permessi dei
//! worker e consegna, copiati nel workspace quando lo si aggiunge o, per quelli
//! gia' presenti, quando l'utente chiede di applicarli a tutti. In entrambi i casi
//! e' una copia: nessun collegamento resta tra i due.
//! Persistenza in `workspace_defaults.json` tramite `store`; un file assente o
//! illeggibile vale i valori di fabbrica.
//!
//! Non c'entra con l'avvio predefinito dei terminali (`Workspace.default_launch`,
//! che eredita da `launch_settings.json` e che `bots::launch_refs` azzera quando
//! un Bot sparisce): quello resta un riferimento vivo, questi sono una copia.

use super::commands::reconcile_automation;
use super::delivery::Delivery;
use super::model::Workspace;
use super::store::WorkspaceStore;
use super::validate::parse_worker_permission;
use super::worker_settings::{permission_format, DEFAULT_WORKER_PERMISSION};
use crate::agents::PermissionMode;
use crate::platform::TargetKind;
use crate::store::{adopt_envelope, data_dir, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::{AppHandle, Manager, State};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorkspaceDefaults {
    #[serde(with = "permission_format")]
    #[ts(as = "PermissionMode")]
    pub worker_permission: PermissionMode,
    pub delivery: Delivery,
}

impl Default for WorkspaceDefaults {
    fn default() -> Self {
        Self { worker_permission: DEFAULT_WORKER_PERMISSION, delivery: Delivery::default() }
    }
}

impl WorkspaceDefaults {
    /// Un workspace appena aggiunto, con la sua copia dei predefiniti. La
    /// consegna si normalizza anche qui: il file puo' essere stato scritto a mano.
    pub(super) fn new_workspace(&self, id: String, name: String, kind: TargetKind, path: String) -> Workspace {
        let mut ws = Workspace::new(id, name, kind, path);
        self.copy_to(&mut ws);
        ws
    }

    /// Copia i predefiniti in `ws`; il resto delle sue impostazioni non cambia.
    fn copy_to(&self, ws: &mut Workspace) {
        ws.worker.permission = self.worker_permission;
        ws.delivery = self.delivery.normalized();
    }
}

static DEFAULTS_FILE: JsonFile<WorkspaceDefaults> = JsonFile::new("workspace_defaults.json", &[adopt_envelope]);

/// Il formato su disco, per `transfer`.
pub(crate) fn defaults_file() -> &'static JsonFile<WorkspaceDefaults> {
    &DEFAULTS_FILE
}

pub type WorkspaceDefaultsStore = JsonStore<WorkspaceDefaults>;

pub fn new_defaults_store() -> WorkspaceDefaultsStore {
    JsonStore::new(&DEFAULTS_FILE)
}

pub fn load_defaults_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<WorkspaceDefaultsStore>().load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, predefiniti dei workspace non caricati: {e}"),
    }
}

#[tauri::command]
pub fn get_workspace_defaults(state: State<WorkspaceDefaultsStore>) -> WorkspaceDefaults {
    state.get()
}

#[tauri::command]
pub async fn set_default_worker_permission(app: AppHandle, mode: String) -> Result<WorkspaceDefaults, String> {
    crate::blocking(move || {
        let mode = parse_worker_permission(&mode)?;
        update(&app, |d| d.worker_permission = mode)
    })
    .await
}

#[tauri::command]
pub async fn set_default_delivery(app: AppHandle, delivery: Delivery) -> Result<WorkspaceDefaults, String> {
    crate::blocking(move || update(&app, |d| d.delivery = delivery.normalized())).await
}

/// Copia i predefiniti salvati in tutti i workspace, archiviati compresi. Ritorna
/// l'elenco aggiornato. Come `set_delivery`, vale per i task che partono da ora.
#[tauri::command]
pub async fn apply_workspace_defaults(app: AppHandle) -> Result<Vec<Workspace>, String> {
    crate::blocking(move || {
        let dir = data_dir(&app)?;
        let defaults = app.state::<WorkspaceDefaultsStore>().get();
        let list = apply_to_all(&app.state::<WorkspaceStore>(), &dir, &defaults)?;
        reconcile_automation(&app);
        Ok(list)
    })
    .await
}

/// Un salvataggio solo: cambiano tutti i workspace o nessuno.
fn apply_to_all(store: &WorkspaceStore, dir: &Path, defaults: &WorkspaceDefaults) -> Result<Vec<Workspace>, String> {
    store.update(dir, |list| {
        list.iter_mut().for_each(|ws| defaults.copy_to(ws));
        Ok(list.clone())
    })
}

/// Applica `f`, salva e solo poi aggiorna la memoria.
fn update(app: &AppHandle, f: impl FnOnce(&mut WorkspaceDefaults)) -> Result<WorkspaceDefaults, String> {
    let dir = data_dir(app)?;
    app.state::<WorkspaceDefaultsStore>().update(&dir, |d| {
        f(d);
        Ok(())
    })
}

#[cfg(test)]
mod tests;
