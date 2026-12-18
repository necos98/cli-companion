//! Comandi Tauri della ricerca dei progetti nuovi. Si legge una cartella per comando: una
//! lenta non trattiene i risultati delle altre.

use super::disk::{read_folder, DiskListing};
use super::folders::{SavedFolders, SearchFolders, SEARCH_FOLDERS_FILE};
use super::new_projects::{new_projects, FolderScan};
use super::shared_read::SharedReads;
use crate::platform::folder_key;
use crate::store::{data_dir, JsonStore};
use crate::workspaces::store::WorkspaceStore;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

/// Oltre questo tempo una cartella di ricerca "non risponde".
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Le cartelle di ricerca salvate e le letture in corso.
pub struct ProjectDiscovery {
    saved: JsonStore<SavedFolders>,
    reads: SharedReads<DiskListing>,
}

impl Default for ProjectDiscovery {
    fn default() -> Self {
        Self { saved: JsonStore::new(&SEARCH_FOLDERS_FILE), reads: SharedReads::default() }
    }
}

impl ProjectDiscovery {
    /// Le cartelle scelte com'e' salvato il loro elenco, per `transfer`.
    pub(crate) fn json(&self) -> &JsonStore<SavedFolders> {
        &self.saved
    }
}

pub fn load_search_folders_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<ProjectDiscovery>().saved.load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, cartelle di ricerca non caricate: {e}"),
    }
}

#[tauri::command]
pub fn get_search_folders(discovery: State<ProjectDiscovery>, workspaces: State<WorkspaceStore>) -> SearchFolders {
    discovery.saved.get().effective(&workspaces.all())
}

#[tauri::command]
pub async fn add_search_folder(app: AppHandle, path: String) -> Result<SearchFolders, String> {
    crate::blocking(move || {
        let workspaces = app.state::<WorkspaceStore>().all();
        let dir = data_dir(&app)?;
        let saved = app.state::<ProjectDiscovery>().saved.update(&dir, |saved| saved.add(&path, &workspaces))?;
        Ok(saved.effective(&workspaces))
    })
    .await
}

#[tauri::command]
pub async fn remove_search_folder(app: AppHandle, path: String) -> Result<SearchFolders, String> {
    crate::blocking(move || {
        let dir = data_dir(&app)?;
        let saved = app.state::<ProjectDiscovery>().saved.update(&dir, |saved| {
            saved.remove(&path);
            Ok(())
        })?;
        Ok(saved.effective(&app.state::<WorkspaceStore>().all()))
    })
    .await
}

/// I progetti non ancora collegati in `path`, che deve essere una cartella di ricerca. Una
/// cartella irraggiungibile o lenta non e' un errore del comando: lo dice `FolderScan::error`.
#[tauri::command]
pub async fn scan_search_folder(app: AppHandle, path: String) -> Result<FolderScan, String> {
    crate::blocking(move || {
        let discovery = app.state::<ProjectDiscovery>();
        let store = app.state::<WorkspaceStore>();
        let folders = discovery.saved.get().effective(&store.all());
        let folder = folders.find(&path).ok_or_else(|| format!("non è una cartella di ricerca: {path}"))?;
        let root = PathBuf::from(folder);
        let outcome = discovery.reads.read(&folder_key(folder), READ_TIMEOUT, move || read_folder(&root));
        // I workspace si rileggono a lettura finita: nel frattempo se ne puo' aggiungere uno.
        Ok(outcome.map_or_else(FolderScan::failed, |listing| new_projects(listing, &store.all())))
    })
    .await
}
