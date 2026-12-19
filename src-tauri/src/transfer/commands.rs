//! Comandi Tauri. Le finestre per scegliere i file si aprono da qui: l'interfaccia non passa mai un
//! percorso da leggere o da scrivere.

use super::apply::{apply, Destination};
use super::bundle::{self, Platform, MAX_FILE_BYTES};
use super::config::Stores;
use super::export::{self, ExportPreview, Extras};
use super::merge::{adapt_to_host, merge, Incoming, LocalExtras};
use super::pending::{self, PendingView};
use super::places::{Host, Place};
use super::plan::{checked_mappings, plan, ImportRequest, PlannedWorkspace};
use super::preview::{import_preview, import_summary, ImportPreview, ImportSummary};
use super::session::TransferState;
use super::{parallel, suspects};
use crate::automation::{AutomationState, TauriHost};
use crate::board::repo_key;
use crate::bots::BotSettingsStore;
use crate::dictation::DictationStore;
use crate::git::{clone_workspace, workspace_folder_state, workspace_sources, FolderState, LinkOperations};
use crate::launch_settings::LaunchSettingsStore;
use crate::notify_sounds::NotifySoundsStore;
use crate::platform::TargetKind;
use crate::store::{data_dir, write_atomic};
use crate::telegram::TelegramService;
use crate::voice::VoiceStore;
use crate::workspaces::{
    unsaved_workspace, ProjectDiscovery, WorkspaceDefaultsStore, WorkspaceStore, WORKSPACE_ID_PREFIX,
};
use crate::{agents, headroom, notify_sounds, schedule, user_skills};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};
use ts_rs::TS;

const CHANGED: &str = "i workspace sono cambiati nel frattempo: riprova";

/// Gli store dell'app in esecuzione.
fn stores(app: &AppHandle) -> Stores<'_> {
    Stores {
        workspaces: app.state::<WorkspaceStore>().inner().json(),
        pending: &app.state::<TransferState>().inner().pending,
        workspace_defaults: app.state::<WorkspaceDefaultsStore>().inner(),
        launch_settings: app.state::<LaunchSettingsStore>().inner(),
        bots: app.state::<BotSettingsStore>().inner(),
        integrations: agents::integrations_json(),
        notify_sounds: app.state::<NotifySoundsStore>().inner(),
        dictation: app.state::<DictationStore>().inner(),
        voice: app.state::<VoiceStore>().inner(),
        headroom: headroom::json_store(),
        search_folders: app.state::<ProjectDiscovery>().inner().json(),
    }
}

fn telegram(app: &AppHandle) -> Arc<TelegramService> {
    app.state::<Arc<TelegramService>>().inner().clone()
}

fn dialog(app: &AppHandle) -> FileDialogBuilder<tauri::Wry> {
    let dialog = app.dialog().file().add_filter("Configurazione di cli-companion", &["json"]);
    match app.get_webview_window(crate::MAIN_WINDOW) {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    }
}

/// Legge la configurazione e i repository, e prepara il file da salvare.
#[tauri::command]
pub async fn transfer_export_prepare(app: AppHandle) -> Result<ExportPreview, String> {
    crate::blocking(move || {
        let dir = data_dir(&app)?;
        let host = TauriHost(app.clone());
        let mut notices = Vec::new();
        let extras = Extras {
            telegram_alerts: telegram(&app).status().alerts,
            sounds: notify_sounds::custom_sounds(&dir, &app.state::<NotifySoundsStore>()),
            skills: export::read_skills(&dir, &mut notices),
        };
        let current = stores(&app).read(&schedule::load_schedule(&dir));
        let config = export::collect(current, extras, |list| parallel::map(list, |ws| workspace_sources(&host, ws)));
        let state = app.state::<TransferState>();
        let id = state.next_id();
        let (preview, export) = export::prepare(id.clone(), &config, chrono::Local::now(), notices)?;
        state.keep_export(id, export);
        Ok(preview)
    })
    .await
}

/// Salva l'export mostrato, dove sceglie l'utente; `None` se ci ripensa.
#[tauri::command]
pub async fn transfer_export_save(app: AppHandle, id: String) -> Result<Option<String>, String> {
    crate::blocking(move || {
        let state = app.state::<TransferState>();
        let export = state.export(&id)?;
        let Some(chosen) = dialog(&app).set_file_name(&export.file_name).blocking_save_file() else {
            return Ok(None);
        };
        let path = chosen.into_path().map_err(|e| e.to_string())?;
        write_atomic(&path, &export.text).map_err(|e| format!("export non salvato: {e}"))?;
        state.forget_export();
        Ok(Some(path.display().to_string()))
    })
    .await
}

/// Apre un export scelto dall'utente e lo controlla; `None` se ci ripensa. Non cambia nulla.
#[tauri::command]
pub async fn transfer_import_open(app: AppHandle) -> Result<Option<ImportPreview>, String> {
    crate::blocking(move || {
        let Some(chosen) = dialog(&app).blocking_pick_file() else { return Ok(None) };
        let path = chosen.into_path().map_err(|e| e.to_string())?;
        let bytes = read_limited(&path).map_err(|e| format!("file non letto: {e}"))?;
        let bundle::Opened { origin, mut config, mut notices } = bundle::read(&bytes)?;
        let host = Host::current();
        adapt_to_host(&mut config, origin.platform == Platform::Windows, &host, &mut notices);
        let found = suspects::find(&config).into_iter();
        notices.extend(found.map(|s| format!("{}: {}", s.place, s.reason)));
        let state = app.state::<TransferState>();
        let id = state.next_id();
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let local = app.state::<WorkspaceStore>().all();
        let preview = import_preview(id.clone(), file_name, &origin, &config, &local, notices);
        state.keep_import(id, config);
        Ok(Some(preview))
    })
    .await
}

/// Un byte oltre il massimo basta a `bundle::read` per rifiutare il file.
fn read_limited(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// L'esito di ogni workspace con le scelte fatte finora. Non cambia nulla.
#[tauri::command]
pub async fn transfer_import_plan(
    app: AppHandle,
    id: String,
    request: ImportRequest,
) -> Result<Vec<PlannedWorkspace>, String> {
    crate::blocking(move || {
        let config = app.state::<TransferState>().import(&id)?;
        let local = app.state::<WorkspaceStore>().all();
        plan(&config, &request, &local, &Host::current(), &workspace_folder_state)
    })
    .await
}

/// Applica l'import: tutto, o niente. Non esegue comandi e non avvia task.
#[tauri::command]
pub async fn transfer_import_apply(
    app: AppHandle,
    id: String,
    request: ImportRequest,
) -> Result<ImportSummary, String> {
    crate::blocking(move || {
        let state = app.state::<TransferState>();
        let config = state.import(&id)?;
        let (merged, backup, paused) = change_everything(&app, &config, &request)?;
        state.forget_import();
        agents::announce_integrations(&app);
        crate::voice::settings_replaced(&app);
        crate::automation::skills::restore_in_background(TauriHost(app.clone()));
        let workspaces = app.state::<WorkspaceStore>();
        let names = paused.into_iter().map(|id| workspaces.find(&id).map_or(id, |ws| ws.name)).collect();
        Ok(import_summary(&merged, &config, names, backup.display().to_string()))
    })
    .await
}

type Applied = (super::merge::Merged, PathBuf, Vec<String>);

fn change_everything(
    app: &AppHandle,
    config: &super::config::Config,
    request: &ImportRequest,
) -> Result<Applied, String> {
    let dir = data_dir(app)?;
    let host = Host::current();
    let mappings = checked_mappings(&request.mappings)?;
    let stores = stores(app);
    // La lettura delle cartelle puo' essere lenta: prima di fermare lo scheduler.
    let planned_on = stores.workspaces.get();
    let plan = plan(config, request, &planned_on, &host, &workspace_folder_state)?;
    let telegram = telegram(app);
    let installed = user_skills::list(&user_skills::store_dir(&dir)).map_err(|_| "le skill non si leggono")?;
    let local = LocalExtras {
        skills: installed.into_iter().map(|skill| skill.name).collect(),
        telegram_alerts: telegram.status().alerts,
    };
    let incoming = Incoming { config, plan: &plan, mappings: &mappings, replace: request.replace, host: &host };
    let destination = Destination {
        dir: &dir,
        stores: &stores,
        set_telegram_alerts: &|alerts| telegram.set_alerts(alerts).map(|_| ()),
    };
    let change = |schedule: &schedule::Schedule| {
        let current = stores.read(schedule);
        if current.workspaces != planned_on {
            return Err(CHANGED.to_string());
        }
        let mut new_id = || app.state::<WorkspaceStore>().next_id(WORKSPACE_ID_PREFIX);
        let merged = merge(&current, &local, &incoming, &mut new_id)?;
        let backup = apply(&destination, &current, &merged, chrono::Utc::now())?;
        let schedule = merged.next.schedule.clone();
        Ok(((merged, backup), Some(schedule)))
    };
    let automation = app.state::<AutomationState>();
    let ((merged, backup), paused) = automation.change_configuration(&TauriHost(app.clone()), change)?;
    Ok((merged, backup, paused))
}

/// I workspace importati che aspettano la loro cartella.
#[tauri::command]
pub fn transfer_pending_list(app: AppHandle) -> Vec<PendingView> {
    app.state::<TransferState>().pending.read(|list| list.iter().map(|p| p.view()).collect())
}

/// Sceglie la cartella di un workspace in attesa, che cosi' entra nell'elenco. In una cartella vuota si
/// puo' ancora clonare: in quel caso cambia solo la destinazione, e la risposta e' `false`.
#[tauri::command]
pub async fn transfer_pending_locate(
    app: AppHandle,
    id: String,
    kind: String,
    path: String,
    distro: Option<String>,
) -> Result<bool, String> {
    crate::blocking(move || {
        let dir = data_dir(&app)?;
        let store = &app.state::<TransferState>().inner().pending;
        // Mentre lo si clona la destinazione non cambia.
        let operations = app.state::<LinkOperations>();
        let _running = operations.begin(clone_key(&id))?;
        let chosen = unsaved_workspace(TargetKind::parse(&kind)?, path, distro)?;
        let place = Place::of(&chosen).checked()?;
        let can_clone = !pending::find(store, &id)?.repositories.is_empty();
        let is_empty = workspace_folder_state(&chosen)? == FolderState::Empty;
        pending::relocate(store, &dir, &id, place)?;
        if can_clone && is_empty {
            return Ok(false);
        }
        complete(&app, &dir, &id)?;
        Ok(true)
    })
    .await
}

fn complete(app: &AppHandle, dir: &Path, id: &str) -> Result<(), String> {
    let pending = &app.state::<TransferState>().inner().pending;
    pending::complete(pending, app.state::<WorkspaceStore>().inner().json(), dir, id)?;
    app.state::<AutomationState>().reconcile(&TauriHost(app.clone()));
    Ok(())
}

/// Quale repository si sta clonando.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferCloneProgress")]
pub struct CloneProgress {
    /// Da 1.
    pub current: usize,
    pub total: usize,
}

/// La chiave del clone fra le operazioni Git in corso.
fn clone_key(id: &str) -> (String, String) {
    (id.to_string(), repo_key(None))
}

/// Clona i repository di un workspace in attesa, che cosi' entra nell'elenco.
#[tauri::command]
pub async fn transfer_pending_clone(
    app: AppHandle,
    id: String,
    on_progress: Channel<CloneProgress>,
) -> Result<(), String> {
    crate::blocking(move || {
        let dir = data_dir(&app)?;
        let pending = pending::find(&app.state::<TransferState>().pending, &id)?;
        if let Some(refusal) = Host::current().refusal(&Place::of(&pending.workspace)) {
            return Err(format!("{refusal}: scegli prima un'altra cartella"));
        }
        if pending.repositories.is_empty() {
            return Err("il progetto non ha un repository da clonare: scegli la sua cartella".to_string());
        }
        let operations = app.state::<LinkOperations>();
        let running = operations.begin(clone_key(&id))?;
        let total = pending.repositories.len();
        let progress = |index: usize| {
            if let Err(e) = on_progress.send(CloneProgress { current: index + 1, total }) {
                log::debug!("avanzamento del clone non inviato: {e}");
            }
        };
        clone_workspace(&pending.workspace, &pending.repositories, running.cancel.clone(), &progress)?;
        // Un import fatto nel frattempo puo' averlo spostato: la cartella clonata non sarebbe la sua.
        if pending::find(&app.state::<TransferState>().pending, &id)? != pending {
            return Err(CHANGED.to_string());
        }
        complete(&app, &dir, &id)
    })
    .await
}

#[tauri::command]
pub fn transfer_pending_clone_cancel(app: AppHandle, id: String) {
    app.state::<LinkOperations>().cancel(&clone_key(&id));
}

/// Toglie un workspace da quelli in attesa; nessuna cartella viene toccata.
#[tauri::command]
pub async fn transfer_pending_remove(app: AppHandle, id: String) -> Result<(), String> {
    crate::blocking(move || {
        let operations = app.state::<LinkOperations>();
        let _running = operations.begin(clone_key(&id))?;
        pending::remove(&app.state::<TransferState>().pending, &data_dir(&app)?, &id)
    })
    .await
}
