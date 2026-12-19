//! Comandi Tauri della dettatura. L'audio arriva come corpo raw della richiesta; tutto il
//! lavoro (disco, rete, processi) e' in `crate::blocking`.

use super::audio;
use super::catalog::{DictationModel, ENGINE_SOURCE, ENGINE_VERSION, MODELS_SOURCE, OFFICIAL};
use super::engine;
use super::install::Installer;
use super::layout::Layout;
use super::settings::{DictationSettings, DictationStore};
use super::verify::{check, Check};
use crate::net;
use crate::packages::{InstallError, InstallProgress, JobSlot, Verified};
use crate::store::data_dir;
use serde::Serialize;
use std::io;
use tauri::ipc::{Channel, InvokeBody, Request};
use tauri::{AppHandle, Manager};
use ts_rs::TS;

const INSTALL_BUSY: &str = "Un'installazione della dettatura è già in corso.";
const NOT_INSTALLED: &str = "La dettatura non è installata: premi di nuovo il microfono per installarla.";

/// I lavori in corso e i file gia' verificati.
#[derive(Debug, Default)]
pub struct DictationState {
    transcription: JobSlot,
    /// Installazione, rimozione e pulizia: si escludono a vicenda.
    files: JobSlot,
    verified: Verified,
}

/// Un modello, per la scelta e per lo spazio occupato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DictationModelStatus {
    pub model: DictationModel,
    pub installed: bool,
    /// Dimensione del file, da scaricare o gia' su disco.
    pub bytes: u64,
}

/// Tutto cio' che serve al composer, alla richiesta di consenso e alle Impostazioni.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DictationStatus {
    /// Perche' qui la dettatura non funziona; `None` se funziona.
    pub unavailable_reason: Option<String>,
    pub settings: DictationSettings,
    pub engine_installed: bool,
    /// Dimensione del motore da scaricare.
    pub engine_bytes: u64,
    pub engine_version: String,
    pub engine_source: String,
    pub models_source: String,
    pub models: Vec<DictationModelStatus>,
    /// Spazio occupato da motore e modelli.
    pub disk_bytes: u64,
}

fn layout(app: &AppHandle) -> Result<Layout, String> {
    Ok(Layout::new(&data_dir(app)?))
}

fn status(app: &AppHandle) -> Result<DictationStatus, String> {
    let layout = layout(app)?;
    Ok(DictationStatus {
        unavailable_reason: engine::unavailable_reason(),
        settings: app.state::<DictationStore>().get(),
        engine_installed: layout.has_engine(&OFFICIAL),
        engine_bytes: OFFICIAL.engine_archive.bytes,
        engine_version: ENGINE_VERSION.to_string(),
        engine_source: ENGINE_SOURCE.to_string(),
        models_source: MODELS_SOURCE.to_string(),
        models: DictationModel::ALL
            .map(|model| DictationModelStatus {
                model,
                installed: layout.has_model(model),
                bytes: OFFICIAL.model(model).bytes,
            })
            .to_vec(),
        disk_bytes: layout.disk_bytes(),
    })
}

#[tauri::command]
pub async fn dictation_status(app: AppHandle) -> Result<DictationStatus, String> {
    crate::blocking(move || status(&app)).await
}

#[tauri::command]
pub async fn dictation_settings_set(app: AppHandle, settings: DictationSettings) -> Result<DictationStatus, String> {
    crate::blocking(move || {
        app.state::<DictationStore>().update(&data_dir(&app)?, |s| {
            *s = settings;
            Ok(())
        })?;
        status(&app)
    })
    .await
}

/// Scarica e installa il modello (e il motore, se manca). Chi chiama ha gia' il consenso
/// dell'utente. Restituisce `None` se l'utente ha annullato.
#[tauri::command]
pub async fn dictation_install(
    app: AppHandle,
    model: DictationModel,
    on_progress: Channel<InstallProgress>,
) -> Result<Option<DictationStatus>, String> {
    crate::blocking(move || {
        if let Some(reason) = engine::unavailable_reason() {
            return Err(reason);
        }
        let state = app.state::<DictationState>();
        let job = state.files.try_start().ok_or(INSTALL_BUSY)?;
        let installer = Installer {
            layout: &layout(&app)?,
            catalog: &OFFICIAL,
            fetch: &|asset, dir, name, on_bytes, cancelled| {
                net::download(asset.url, dir, name, asset.bytes, on_bytes, cancelled)
            },
            on_progress: &|progress| {
                if let Err(e) = on_progress.send(progress) {
                    log::debug!("avanzamento dell'installazione non consegnato: {e}");
                }
            },
            cancelled: &|| job.is_cancelled(),
        };
        match installer.run(model) {
            Ok(()) => status(&app).map(Some),
            Err(InstallError::Cancelled) => Ok(None),
            Err(InstallError::Failed(message)) => Err(message),
        }
    })
    .await
}

/// Annulla l'installazione in corso: i file parziali si eliminano.
#[tauri::command]
pub async fn dictation_install_cancel(app: AppHandle) -> Result<(), String> {
    app.state::<DictationState>().files.cancel();
    Ok(())
}

/// Libera lo spazio di un modello (e del motore, se era l'ultimo).
#[tauri::command]
pub async fn dictation_remove(app: AppHandle, model: DictationModel) -> Result<DictationStatus, String> {
    crate::blocking(move || {
        let state = app.state::<DictationState>();
        let _job = state.files.try_start().ok_or(INSTALL_BUSY)?;
        if state.transcription.is_busy() {
            return Err("Una trascrizione è in corso: riprova quando è finita.".to_string());
        }
        layout(&app)?.remove_model(model).map_err(|e| format!("Rimozione non riuscita: {e}."))?;
        status(&app)
    })
    .await
}

/// Trascrive la registrazione (WAV a 16 kHz nel corpo della richiesta) con il modello e la
/// lingua delle impostazioni. Testo vuoto se non ci sono parole. Una nuova richiesta
/// annulla quella rimasta in corso.
#[tauri::command]
pub async fn dictation_transcribe(app: AppHandle, request: Request<'_>) -> Result<String, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("registrazione mancante".to_string());
    };
    let duration = audio::validate(bytes)?;
    let wav = bytes.clone();
    crate::blocking(move || {
        if let Some(reason) = engine::unavailable_reason() {
            return Err(reason);
        }
        let state = app.state::<DictationState>();
        let settings = app.state::<DictationStore>().get();
        let layout = layout(&app)?;
        let job = state.transcription.replace();
        let cancelled = || job.is_cancelled();
        let checked = check(&state.verified, &layout, &OFFICIAL, settings.model, &cancelled);
        ensure_intact(&layout, settings.model, checked)?;
        engine::transcribe(&layout, settings, wav, duration, &cancelled)
    })
    .await
}

/// I file da usare sono quelli fissati nel codice. Quelli alterati o rovinati si eliminano,
/// cosi' la prossima installazione li riscarica.
fn ensure_intact(layout: &Layout, model: DictationModel, check: io::Result<Check>) -> Result<(), String> {
    let removed = match check {
        Ok(Check::Valid) => return Ok(()),
        Ok(Check::EngineTampered) => layout.remove_engine(),
        Ok(Check::ModelTampered) => layout.remove_model(model),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(NOT_INSTALLED.to_string()),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err("Trascrizione annullata.".to_string()),
        Err(e) => return Err(format!("Controllo dei file della dettatura non riuscito: {e}.")),
    };
    log::warn!("file della dettatura con un'impronta inattesa ({model:?}): eliminati");
    removed.map_err(|e| format!("I file della dettatura sono alterati e non si possono eliminare: {e}."))?;
    Err("I file della dettatura erano alterati e sono stati eliminati: premi di nuovo il microfono per reinstallarli."
        .to_string())
}

/// Annulla la trascrizione in corso.
#[tauri::command]
pub async fn dictation_transcribe_cancel(app: AppHandle) -> Result<(), String> {
    app.state::<DictationState>().transcription.cancel();
    Ok(())
}

/// All'avvio: elimina i resti di un'installazione interrotta (app chiusa o in crash).
pub fn clean_up_in_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<DictationState>();
        // Un'installazione gia' partita usa quelle cartelle: ci pensera' il prossimo avvio.
        let Some(_job) = state.files.try_start() else { return };
        let cleaned = layout(&app).and_then(|l| l.clean_up().map_err(|e| e.to_string()));
        if let Err(e) = cleaned {
            log::warn!("pulizia dei file della dettatura non riuscita: {e}");
        }
    });
}

/// All'uscita: ferma download e trascrizione. I processi sono comunque legati alla vita dell'app.
pub fn stop_on_exit(app: &AppHandle) {
    let state = app.state::<DictationState>();
    state.files.cancel();
    state.transcription.cancel();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::testing::FakeCatalog;
    use crate::packages::testing::TempDir;

    #[test]
    fn altered_files_are_removed_and_never_used() {
        let dir = TempDir::new("intact");
        let fake = FakeCatalog::new();
        let layout = fake.installed(dir.path());
        ensure_intact(&layout, DictationModel::Base, Ok(Check::Valid)).unwrap();
        assert!(layout.has_engine(&fake.catalog()));

        let err = ensure_intact(&layout, DictationModel::Base, Ok(Check::EngineTampered)).unwrap_err();
        assert!(err.contains("alterati"), "{err}");
        assert!(!layout.has_engine(&fake.catalog()) && layout.has_model(DictationModel::Base));

        ensure_intact(&layout, DictationModel::Base, Ok(Check::ModelTampered)).unwrap_err();
        assert!(!layout.has_model(DictationModel::Base));
    }

    #[test]
    fn missing_files_ask_for_the_installation() {
        let layout = Layout::new(std::path::Path::new("assente"));
        let missing = Err(io::Error::from(io::ErrorKind::NotFound));
        assert_eq!(ensure_intact(&layout, DictationModel::Base, missing).unwrap_err(), NOT_INSTALLED);
    }
}
