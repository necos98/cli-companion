//! `assistant.json`: se l'utente ha acconsentito all'uso.

use crate::store::{adopt_envelope, data_dir, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use tauri::Manager;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantSettings {
    /// Le domande e i contenuti letti vanno al servizio dell'agente: senza un si' non parte nulla.
    #[serde(default)]
    pub enabled: bool,
}

static SETTINGS_FILE: JsonFile<AssistantSettings> = JsonFile::new("assistant.json", &[adopt_envelope]);

pub type AssistantStore = JsonStore<AssistantSettings>;

pub fn new_store() -> AssistantStore {
    JsonStore::new(&SETTINGS_FILE)
}

pub fn load_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<AssistantStore>().load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, impostazioni dell'assistente non caricate: {e}"),
    }
}
