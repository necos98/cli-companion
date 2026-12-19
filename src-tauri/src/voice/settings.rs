//! Impostazioni della conversazione a voce, in `voice.json` (busta versionata di `store`).

use super::engine::turns::Closing;
use crate::store::{adopt_envelope, data_dir, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use tauri::Manager;
use ts_rs::TS;

/// Silenzio che chiude una frase: sotto si tagliano le pause, sopra la risposta tarda.
const PAUSE_MS: RangeInclusive<u16> = 500..=1000;
const PAUSE_DEFAULT_MS: u16 = 700;
/// Velocita' della voce, in percentuale.
const RATE: RangeInclusive<u16> = 70..=200;
const RATE_DEFAULT: u16 = 100;
/// Un id e' una chiave del registro di Windows: i veri sono sui 100 caratteri.
const VOICE_ID_MAX: usize = 300;

/// Come si parla con l'assistente.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VoiceMode {
    /// A turni, senza premere nulla.
    #[default]
    Dialogue,
    /// Tenendo premuto per parlare.
    Hold,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct VoiceSettings {
    pub mode: VoiceMode,
    /// Silenzio che chiude una frase, in millisecondi.
    pub pause_ms: u16,
    /// Id della voce che legge; `None`: la prima italiana.
    pub voice: Option<String>,
    /// Velocita' della voce, in percentuale.
    pub rate: u16,
    /// Parlando sopra la risposta la si interrompe.
    pub interrupt: bool,
    /// La scorciatoia vale anche con l'app in secondo piano.
    pub global_shortcut: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            mode: VoiceMode::Dialogue,
            pause_ms: PAUSE_DEFAULT_MS,
            voice: None,
            rate: RATE_DEFAULT,
            interrupt: true,
            global_shortcut: false,
        }
    }
}

impl VoiceSettings {
    /// Le stesse scelte, entro i limiti.
    pub fn normalized(mut self) -> Self {
        self.pause_ms = self.pause_ms.clamp(*PAUSE_MS.start(), *PAUSE_MS.end());
        self.rate = self.rate.clamp(*RATE.start(), *RATE.end());
        self.voice = self.voice.filter(|id| !id.is_empty() && id.len() <= VOICE_ID_MAX);
        self
    }

    /// Come chiude un turno chi ascolta.
    pub fn closing(&self) -> Closing {
        match self.mode {
            VoiceMode::Dialogue => Closing::AfterSilence(usize::from(self.pause_ms)),
            VoiceMode::Hold => Closing::OnRelease,
        }
    }
}

static SETTINGS_FILE: JsonFile<VoiceSettings> = JsonFile::new("voice.json", &[adopt_envelope]);

/// Il formato su disco, per `transfer`.
pub(crate) fn file() -> &'static JsonFile<VoiceSettings> {
    &SETTINGS_FILE
}

pub type VoiceStore = JsonStore<VoiceSettings>;

pub fn new_store() -> VoiceStore {
    JsonStore::new(&SETTINGS_FILE)
}

pub fn load_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<VoiceStore>().load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, impostazioni della voce non caricate: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::testing::TempDir;

    #[test]
    fn the_defaults_follow_the_analysis_and_the_global_shortcut_is_off() {
        let settings: VoiceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, VoiceSettings::default());
        assert_eq!((settings.mode, settings.pause_ms, settings.voice.clone()), (VoiceMode::Dialogue, 700, None));
        assert!(settings.interrupt && !settings.global_shortcut);
        assert_eq!(settings.clone().normalized(), settings);
    }

    #[test]
    fn values_out_of_range_are_brought_back() {
        let wild = |pause_ms, rate, voice: &str| {
            VoiceSettings { pause_ms, rate, voice: Some(voice.into()), ..VoiceSettings::default() }.normalized()
        };
        let low = wild(0, 0, "");
        assert_eq!((low.pause_ms, low.rate, low.voice), (500, 70, None));
        let high = wild(u16::MAX, u16::MAX, &"x".repeat(VOICE_ID_MAX + 1));
        assert_eq!((high.pause_ms, high.rate, high.voice), (1000, 200, None));
        assert_eq!(wild(600, 120, "Elsa").voice.as_deref(), Some("Elsa"));
    }

    #[test]
    fn the_mode_decides_how_a_turn_closes() {
        let settings = VoiceSettings::default();
        assert_eq!(settings.closing(), Closing::AfterSilence(700));
        assert_eq!(VoiceSettings { mode: VoiceMode::Hold, ..settings }.closing(), Closing::OnRelease);
    }

    #[test]
    fn the_choices_survive_a_reload() {
        let dir = TempDir::new("voice-settings");
        let chosen = VoiceSettings { mode: VoiceMode::Hold, rate: 130, ..VoiceSettings::default() };
        new_store()
            .update(dir.path(), |s| {
                *s = chosen.clone();
                Ok(())
            })
            .unwrap();
        let reloaded = new_store();
        reloaded.load(dir.path());
        assert_eq!(reloaded.get(), chosen);
    }
}
