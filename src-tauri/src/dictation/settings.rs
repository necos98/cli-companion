//! Impostazioni della dettatura: modello e lingua, in `dictation.json` (busta
//! versionata di `store`).

use super::catalog::DictationModel;
use crate::store::{adopt_envelope, data_dir, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use tauri::Manager;
use ts_rs::TS;

/// Lingua parlata.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DictationLanguage {
    #[default]
    Italian,
    English,
    /// La riconosce il motore.
    Auto,
}

impl DictationLanguage {
    /// Il valore dell'opzione `--language` del motore.
    pub fn engine_code(self) -> &'static str {
        match self {
            Self::Italian => "it",
            Self::English => "en",
            Self::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DictationSettings {
    #[serde(default)]
    pub model: DictationModel,
    #[serde(default)]
    pub language: DictationLanguage,
}

static SETTINGS_FILE: JsonFile<DictationSettings> = JsonFile::new("dictation.json", &[adopt_envelope]);

/// Il formato su disco, per `transfer`.
pub(crate) fn file() -> &'static JsonFile<DictationSettings> {
    &SETTINGS_FILE
}

pub type DictationStore = JsonStore<DictationSettings>;

pub fn new_store() -> DictationStore {
    JsonStore::new(&SETTINGS_FILE)
}

pub fn load_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<DictationStore>().load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, impostazioni della dettatura non caricate: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::testing::TempDir;

    #[test]
    fn the_defaults_are_italian_and_the_base_model() {
        let settings: DictationSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, DictationSettings { model: DictationModel::Base, language: DictationLanguage::Italian });
        assert_eq!(new_store().get(), settings);
    }

    #[test]
    fn the_choices_survive_a_reload() {
        let dir = TempDir::new("settings");
        let chosen = DictationSettings { model: DictationModel::Small, language: DictationLanguage::Auto };
        new_store()
            .update(dir.path(), |s| {
                *s = chosen;
                Ok(())
            })
            .unwrap();
        let reloaded = new_store();
        reloaded.load(dir.path());
        assert_eq!(reloaded.get(), chosen);
    }

    #[test]
    fn each_language_has_its_engine_code() {
        let codes = [DictationLanguage::Italian, DictationLanguage::English, DictationLanguage::Auto]
            .map(DictationLanguage::engine_code);
        assert_eq!(codes, ["it", "en", "auto"]);
    }
}
