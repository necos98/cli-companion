//! Comandi Tauri della conversazione a voce. L'audio del microfono arriva come corpo raw e
//! quello della voce torna come corpo raw: nessuno dei due tocca il disco.

use super::catalog::OFFICIAL;
use super::engine::protocol::{Message, VoiceEvent, AUDIO_MAX_BYTES};
use super::files::VoiceFiles;
use super::session::{watch_lock, Session};
use super::settings::{VoiceSettings, VoiceStore};
use super::shortcut::{self, ShortcutProblem, SHORTCUT_LABEL};
use super::speech::{self, VoiceOption};
use crate::net;
use crate::packages::{InstallError, InstallProgress, JobSlot, Verified};
use crate::platform::screen_locked;
use crate::store::data_dir;
use serde::{Deserialize, Serialize};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::ipc::{Channel, InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};
use ts_rs::TS;

const INSTALL_BUSY: &str = "Un'installazione della voce è già in corso.";
const NOT_INSTALLED: &str = "I componenti della voce non sono installati.";
const CANCELLED: &str = "Conversazione a voce annullata.";
const NO_SESSION: &str = "Non c'è una conversazione a voce.";
const UNSUPPORTED: &str =
    "La conversazione a voce funziona solo su Windows a 64 bit: i componenti non ci sono per questo sistema.";

/// I lavori in corso, la conversazione e i file gia' verificati.
#[derive(Default)]
pub struct VoiceState {
    /// Installazione, rimozione e pulizia: si escludono a vicenda.
    files: JobSlot,
    /// Una conversazione che sta partendo.
    opening: JobSlot,
    session: Mutex<Option<Arc<Session>>>,
    verified: Verified,
    shortcut: ShortcutProblem,
}

impl VoiceState {
    fn session(&self) -> MutexGuard<'_, Option<Arc<Session>>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self) {
        self.opening.cancel();
        let session = self.session().take();
        if let Some(session) = session {
            session.close();
        }
    }

    fn send(&self, message: Message) -> Result<(), String> {
        let session = self.session().clone();
        session.ok_or(NO_SESSION)?.send(message)
    }
}

/// Un componente da scaricare, per il consenso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VoiceComponent {
    pub title: String,
    pub source: String,
    pub licence: String,
    /// Dimensione da scaricare.
    pub bytes: u64,
    pub installed: bool,
}

/// Tutto cio' che serve al pannello, alla richiesta di consenso e alle Impostazioni.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VoiceStatus {
    /// Perche' qui la conversazione a voce non funziona; `None` se funziona.
    pub unavailable_reason: Option<String>,
    pub settings: VoiceSettings,
    pub components: Vec<VoiceComponent>,
    /// Le voci che possono parlare, le italiane per prime.
    pub voices: Vec<VoiceOption>,
    /// La voce che parla davvero; `None` se manca una voce italiana.
    pub speaking_voice: Option<String>,
    pub shortcut: String,
    /// Perche' la scorciatoia globale, accesa, non funziona.
    pub shortcut_problem: Option<String>,
    pub disk_bytes: u64,
}

/// Un segnale per chi ascolta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VoiceSignal {
    /// L'utente ha rilasciato il tasto.
    Release,
    /// L'audio che segue non continua quello di prima: si risponde con l'evento `reset`.
    Reset,
}

fn unavailable_reason() -> Option<String> {
    (!cfg!(all(windows, target_arch = "x86_64"))).then(|| UNSUPPORTED.to_string())
}

fn files(app: &AppHandle) -> Result<VoiceFiles<'static>, String> {
    Ok(VoiceFiles::new(&data_dir(app)?, &OFFICIAL))
}

fn status(app: &AppHandle) -> Result<VoiceStatus, String> {
    let files = files(app)?;
    let settings = app.state::<VoiceStore>().get();
    let voices = speech::voices().unwrap_or_else(|e| {
        log::warn!("voci di Windows non lette: {e}");
        Vec::new()
    });
    let component = |package| VoiceComponent::of(package, &files);
    Ok(VoiceStatus {
        unavailable_reason: unavailable_reason(),
        components: OFFICIAL.iter().map(component).collect(),
        speaking_voice: speech::pick(&voices, settings.voice.as_deref()).ok().map(|voice| voice.id.clone()),
        voices,
        settings,
        shortcut: SHORTCUT_LABEL.to_string(),
        shortcut_problem: app.state::<VoiceState>().shortcut.get(),
        disk_bytes: files.disk_bytes(),
    })
}

impl VoiceComponent {
    fn of(package: &super::catalog::Package<'_>, files: &VoiceFiles<'_>) -> Self {
        Self {
            title: package.title.to_string(),
            source: package.source.to_string(),
            licence: package.licence.to_string(),
            bytes: package.asset.bytes,
            installed: files.has(package),
        }
    }
}

#[tauri::command]
pub async fn voice_status(app: AppHandle) -> Result<VoiceStatus, String> {
    crate::blocking(move || status(&app)).await
}

/// Salva le scelte. Quelle sull'ascolto valgono dalla prossima conversazione.
#[tauri::command]
pub async fn voice_settings_set(app: AppHandle, settings: VoiceSettings) -> Result<VoiceStatus, String> {
    crate::blocking(move || {
        let settings = settings.normalized();
        let global = settings.global_shortcut;
        app.state::<VoiceStore>().update(&data_dir(&app)?, |saved| {
            *saved = settings;
            Ok(())
        })?;
        app.state::<VoiceState>().shortcut.apply(&app, global);
        status(&app)
    })
    .await
}

/// Scarica e installa i componenti che mancano. Chi chiama ha gia' il consenso dell'utente.
/// Restituisce `None` se l'utente ha annullato.
#[tauri::command]
pub async fn voice_install(
    app: AppHandle,
    on_progress: Channel<InstallProgress>,
) -> Result<Option<VoiceStatus>, String> {
    crate::blocking(move || {
        if let Some(reason) = unavailable_reason() {
            return Err(reason);
        }
        let state = app.state::<VoiceState>();
        let job = state.files.try_start().ok_or(INSTALL_BUSY)?;
        let installed = files(&app)?.install(
            &|asset, dir, name, on_bytes, cancelled| {
                net::download(asset.url, dir, name, asset.bytes, on_bytes, cancelled)
            },
            &|progress| {
                if let Err(e) = on_progress.send(progress) {
                    log::debug!("avanzamento dell'installazione non consegnato: {e}");
                }
            },
            &|| job.is_cancelled(),
        );
        match installed {
            Ok(()) => status(&app).map(Some),
            Err(InstallError::Cancelled) => Ok(None),
            Err(InstallError::Failed(message)) => Err(message),
        }
    })
    .await
}

/// Annulla l'installazione in corso: i file parziali si eliminano.
#[tauri::command]
pub async fn voice_install_cancel(app: AppHandle) -> Result<(), String> {
    app.state::<VoiceState>().files.cancel();
    Ok(())
}

/// Libera lo spazio di tutti i componenti.
#[tauri::command]
pub async fn voice_remove(app: AppHandle) -> Result<VoiceStatus, String> {
    crate::blocking(move || {
        let state = app.state::<VoiceState>();
        let _job = state.files.try_start().ok_or(INSTALL_BUSY)?;
        if state.session().is_some() || state.opening.is_busy() {
            return Err("Una conversazione a voce è in corso: chiudila e riprova.".to_string());
        }
        files(&app)?.remove().map_err(|e| format!("Rimozione non riuscita: {e}."))?;
        status(&app)
    })
    .await
}

/// Apre una conversazione: cio' che si sente arriva su `on_event`, a cominciare da `ready`.
/// Una nuova chiude quella rimasta aperta.
#[tauri::command]
pub async fn voice_start(app: AppHandle, on_event: Channel<VoiceEvent>) -> Result<(), String> {
    crate::blocking(move || {
        if let Some(reason) = unavailable_reason() {
            return Err(reason);
        }
        let state = app.state::<VoiceState>();
        state.close();
        let job = state.opening.replace();
        let files = files(&app)?;
        match files.check(&state.verified, &|| job.is_cancelled()) {
            Ok(true) => {}
            Ok(false) => return Err("I componenti della voce erano alterati e sono stati eliminati.".to_string()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(NOT_INSTALLED.to_string()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(CANCELLED.to_string()),
            Err(e) => return Err(format!("Controllo dei componenti della voce non riuscito: {e}.")),
        }
        let exe = std::env::current_exe().map_err(|e| format!("Eseguibile dell'app non trovato: {e}."))?;
        let publish = move |event| {
            if let Err(e) = on_event.send(event) {
                log::debug!("evento della voce non consegnato: {e}");
            }
        };
        // Con il posto occupato `close` aspetta: un annullamento non si perde fra controllo e avvio.
        let mut current = state.session();
        if job.is_cancelled() {
            return Err(CANCELLED.to_string());
        }
        let closing = app.state::<VoiceStore>().get().closing();
        let session = Session::start(&exe.to_string_lossy(), files.root(), closing, Box::new(publish))?;
        watch_lock(&session, screen_locked);
        *current = Some(session);
        Ok(())
    })
    .await
}

/// Chiude la conversazione e libera la memoria; senza conversazioni non fa nulla.
#[tauri::command]
pub async fn voice_stop(app: AppHandle) -> Result<(), String> {
    crate::blocking(move || {
        app.state::<VoiceState>().close();
        Ok(())
    })
    .await
}

/// Un pezzo di cio' che sente il microfono: campioni a 16 bit, 16 kHz, un canale. Sincrono:
/// i pezzi devono restare in ordine, e metterli in coda e' immediato.
#[tauri::command]
pub fn voice_audio(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("audio mancante".to_string());
    };
    if bytes.len() > AUDIO_MAX_BYTES || bytes.len() % 2 != 0 {
        return Err("audio non valido".to_string());
    }
    app.state::<VoiceState>().send(Message::Audio(bytes.clone()))
}

#[tauri::command]
pub fn voice_signal(app: AppHandle, signal: VoiceSignal) -> Result<(), String> {
    app.state::<VoiceState>().send(match signal {
        VoiceSignal::Release => Message::Release,
        VoiceSignal::Reset => Message::Reset,
    })
}

/// Una frase letta dalla voce scelta, come WAV.
#[tauri::command]
pub async fn voice_speak(app: AppHandle, text: String) -> Result<Response, String> {
    crate::blocking(move || {
        let settings = app.state::<VoiceStore>().get();
        let voices = speech::voices()?;
        let voice = speech::pick(&voices, settings.voice.as_deref())?;
        speech::speak(&text, voice, settings.rate).map(Response::new)
    })
    .await
}

/// All'avvio: la scorciatoia globale, se accesa, e i resti di un'installazione interrotta.
pub fn init(app: &AppHandle) {
    let enabled = app.state::<VoiceStore>().get().global_shortcut;
    match shortcut::install(app) {
        Ok(()) => app.state::<VoiceState>().shortcut.apply(app, enabled),
        Err(e) => log::warn!("scorciatoie globali non disponibili: {e}"),
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<VoiceState>();
        // Un'installazione gia' partita usa quelle cartelle: ci pensera' il prossimo avvio.
        let Some(_job) = state.files.try_start() else { return };
        let cleaned = files(&app).and_then(|files| files.clean_up().map_err(|e| e.to_string()));
        if let Err(e) = cleaned {
            log::warn!("pulizia dei componenti della voce non riuscita: {e}");
        }
    });
}

/// Le impostazioni sono state sostituite da un import.
pub fn settings_replaced(app: &AppHandle) {
    let enabled = app.state::<VoiceStore>().get().global_shortcut;
    app.state::<VoiceState>().shortcut.apply(app, enabled);
}

/// L'interfaccia si e' chiusa o ricaricata: non c'e' piu' chi spegne l'ascolto.
pub fn close(app: &AppHandle) {
    app.state::<VoiceState>().close();
}

/// All'uscita: ferma anche un download. I processi sono comunque legati alla vita dell'app.
pub fn stop_on_exit(app: &AppHandle) {
    app.state::<VoiceState>().files.cancel();
    close(app);
}
