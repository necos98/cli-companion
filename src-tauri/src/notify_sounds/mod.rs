//! Suoni di notifica personalizzati dell'app (impostazione globale).
//! Ciascun suono si può sostituire con un WAV PCM di al massimo 8 secondi.
//!
//! - I file stanno in `<data_dir>/sounds` (scrittura
//!   atomica con `store::write_atomic_bytes`).
//! - Quale suono e' personalizzato, e quanto dura, sta in `notify_sounds.json`
//!   (busta versionata di `store`).
//! - Un file mancante o non valido vale come predefinito: il frontend suona la
//!   sequenza sintetizzata (`src/lib/notifySound.ts`).
//!
//! La validazione dei byte e' in `wav` (pura); qui le operazioni su una cartella
//! dati qualsiasi (testabili con una cartella temporanea), in `commands` i
//! comandi Tauri.

pub mod commands;
pub mod completions;
mod wav;

use crate::store::{adopt_envelope, data_dir, write_atomic_bytes, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::Manager;
use ts_rs::TS;

/// Sottocartella della cartella dati con i file dei suoni.
pub(crate) const SOUNDS_DIR: &str = "sounds";

/// Quale suono dell'app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NotifySoundKind {
    /// Fine lavoro.
    Ding,
    /// Serve una risposta.
    Attention,
    /// Completamento di un gruppo, obiettivo o milestone.
    Completion,
}

impl NotifySoundKind {
    pub(crate) const ALL: [Self; 3] = [Self::Ding, Self::Attention, Self::Completion];

    /// Nome del file nella cartella dei suoni.
    fn file_name(self) -> &'static str {
        match self {
            Self::Ding => "ding.wav",
            Self::Attention => "attention.wav",
            Self::Completion => "completion.wav",
        }
    }

    /// Il valore come arriva dal frontend (header di `notify_sound_set`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "ding" => Ok(Self::Ding),
            "attention" => Ok(Self::Attention),
            "completion" => Ok(Self::Completion),
            _ => Err("suono di notifica sconosciuto".to_string()),
        }
    }
}

/// Un suono personalizzato salvato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CustomSound {
    /// Durata in millisecondi, letta dall'intestazione del WAV.
    pub duration_ms: u32,
}

/// I suoni dell'app: `None` = quello predefinito (sintetizzato).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NotifySounds {
    #[serde(default)]
    pub ding: Option<CustomSound>,
    #[serde(default)]
    pub attention: Option<CustomSound>,
    #[serde(default)]
    pub completion: Option<CustomSound>,
    #[serde(default)]
    pub completion_notifications: CompletionNotifications,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct CompletionNotifications {
    pub group: bool,
    pub goal: bool,
    pub milestone: bool,
    pub sound: bool,
}

impl Default for CompletionNotifications {
    fn default() -> Self {
        Self { group: true, goal: false, milestone: true, sound: true }
    }
}

impl NotifySounds {
    fn slot(&mut self, kind: NotifySoundKind) -> &mut Option<CustomSound> {
        match kind {
            NotifySoundKind::Ding => &mut self.ding,
            NotifySoundKind::Attention => &mut self.attention,
            NotifySoundKind::Completion => &mut self.completion,
        }
    }

    fn get(&self, kind: NotifySoundKind) -> Option<CustomSound> {
        match kind {
            NotifySoundKind::Ding => self.ding,
            NotifySoundKind::Attention => self.attention,
            NotifySoundKind::Completion => self.completion,
        }
    }
}

static SETTINGS_FILE: JsonFile<NotifySounds> = JsonFile::new("notify_sounds.json", &[adopt_envelope]);

/// Il formato su disco, per `transfer`.
pub(crate) fn file() -> &'static JsonFile<NotifySounds> {
    &SETTINGS_FILE
}

pub type NotifySoundsStore = JsonStore<NotifySounds>;

pub fn new_store() -> NotifySoundsStore {
    JsonStore::new(&SETTINGS_FILE)
}

pub fn load_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<NotifySoundsStore>().load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, suoni di notifica non caricati: {e}"),
    }
}

fn sound_path(dir: &Path, kind: NotifySoundKind) -> PathBuf {
    dir.join(SOUNDS_DIR).join(kind.file_name())
}

/// I suoni personalizzati utilizzabili: quelli dichiarati il cui file c'e' ed
/// e' valido. Un file mancante o rovinato vale come predefinito (con un avviso
/// nel log), senza toccare le impostazioni. Bloccante.
pub fn effective(dir: &Path, store: &NotifySoundsStore) -> NotifySounds {
    let mut sounds = store.get();
    for kind in NotifySoundKind::ALL {
        if sounds.get(kind).is_some() {
            if let Err(e) = read(dir, store, kind) {
                log::warn!("suono di notifica {kind:?} non utilizzabile, si usa il predefinito: {e}");
                *sounds.slot(kind) = None;
            }
        }
    }
    sounds
}

/// Valida `bytes` e li salva come suono `kind`; un file non valido non tocca
/// il suono precedente. Il file si scrive dentro `update`, che serializza le
/// modifiche (senza bloccare i lettori): file e impostazioni restano allineati.
/// Bloccante.
pub fn save(
    dir: &Path,
    store: &NotifySoundsStore,
    kind: NotifySoundKind,
    bytes: &[u8],
) -> Result<NotifySounds, String> {
    let info = wav::validate(bytes)?;
    let path = sound_path(dir, kind);
    store.update(dir, |s| {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cartella dei suoni: {e}"))?;
        }
        write_atomic_bytes(&path, bytes).map_err(|e| format!("salvataggio del suono: {e}"))?;
        *s.slot(kind) = Some(CustomSound { duration_ms: info.duration_ms });
        Ok(())
    })?;
    Ok(effective(dir, store))
}

/// Torna al suono predefinito e cancella il file (gia' assente va bene); se la
/// cancellazione fallisce il suono resta quello personalizzato. Bloccante.
pub fn reset(dir: &Path, store: &NotifySoundsStore, kind: NotifySoundKind) -> Result<NotifySounds, String> {
    store.update(dir, |s| {
        match std::fs::remove_file(sound_path(dir, kind)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cancellazione del suono: {e}")),
        }
        *s.slot(kind) = None;
        Ok(())
    })?;
    Ok(effective(dir, store))
}

/// I suoni personalizzati con i loro byte: quelli utilizzabili (vedi `effective`). Bloccante.
pub(crate) fn custom_sounds(dir: &Path, store: &NotifySoundsStore) -> Vec<(NotifySoundKind, Vec<u8>)> {
    let sounds = effective(dir, store);
    let usable = NotifySoundKind::ALL.into_iter().filter(|kind| sounds.get(*kind).is_some());
    usable.filter_map(|kind| read(dir, store, kind).ok().map(|bytes| (kind, bytes))).collect()
}

/// Le impostazioni `sounds` con i soli suoni di `custom`, che devono essere validi: le durate si rileggono
/// dai byte. Per un import: i file li scrive `write_custom`.
pub(crate) fn with_custom(
    mut sounds: NotifySounds,
    custom: &[(NotifySoundKind, Vec<u8>)],
) -> Result<NotifySounds, String> {
    for kind in NotifySoundKind::ALL {
        *sounds.slot(kind) = None;
    }
    for (kind, bytes) in custom {
        let info = wav::validate(bytes)?;
        *sounds.slot(*kind) = Some(CustomSound { duration_ms: info.duration_ms });
    }
    Ok(sounds)
}

/// Scrive i file dei suoni personalizzati (gia' controllati da `with_custom`) e toglie gli altri. Bloccante.
pub(crate) fn write_custom(dir: &Path, custom: &[(NotifySoundKind, Vec<u8>)]) -> Result<(), String> {
    let folder = dir.join(SOUNDS_DIR);
    std::fs::create_dir_all(&folder).map_err(|e| format!("cartella dei suoni: {e}"))?;
    for kind in NotifySoundKind::ALL {
        let path = sound_path(dir, kind);
        let written = match custom.iter().find(|(k, _)| *k == kind) {
            Some((_, bytes)) => write_atomic_bytes(&path, bytes),
            None => std::fs::remove_file(&path).or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            }),
        };
        written.map_err(|e| format!("salvataggio del suono: {e}"))?;
    }
    Ok(())
}

/// I byte del suono personalizzato `kind`, ricontrollati: errore se e' quello
/// predefinito o se il file manca o non e' valido. Bloccante.
pub fn read(dir: &Path, store: &NotifySoundsStore, kind: NotifySoundKind) -> Result<Vec<u8>, String> {
    if store.get().get(kind).is_none() {
        return Err("il suono non è personalizzato".to_string());
    }
    let path = sound_path(dir, kind);
    let len = std::fs::metadata(&path).map_err(|e| format!("lettura del suono: {e}"))?.len();
    if len > wav::MAX_BYTES as u64 {
        return Err("il file del suono è troppo grande".to_string());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("lettura del suono: {e}"))?;
    wav::validate(&bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests;
