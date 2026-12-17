//! Comandi Tauri dei suoni di notifica. I byte arrivano come corpo raw della
//! richiesta (il suono scelto nell'header `SOUND_KIND_HEADER`) e tornano come
//! `Response` binaria; l'I/O e' in `crate::blocking`.

use super::{CompletionNotifications, NotifySoundKind, NotifySounds, NotifySoundsStore};
use crate::store::data_dir;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};

/// Header con il suono di `notify_sound_set`.
pub const SOUND_KIND_HEADER: &str = "x-notify-sound-kind";

/// I suoni personalizzati utilizzabili (file presente e valido).
#[tauri::command]
pub async fn notify_sounds_get(app: AppHandle) -> Result<NotifySounds, String> {
    crate::blocking(move || Ok(super::effective(&data_dir(&app)?, &app.state::<NotifySoundsStore>()))).await
}

#[tauri::command]
pub async fn completion_notifications_set(
    app: AppHandle,
    settings: CompletionNotifications,
) -> Result<CompletionNotifications, String> {
    crate::blocking(move || {
        let store = app.state::<NotifySoundsStore>();
        store.update(&data_dir(&app)?, |sounds| {
            sounds.completion_notifications = settings;
            Ok(())
        })?;
        Ok(settings)
    })
    .await
}

/// Salva un suono personalizzato: un WAV PCM di al massimo 8 secondi.
#[tauri::command]
pub async fn notify_sound_set(app: AppHandle, request: Request<'_>) -> Result<NotifySounds, String> {
    let raw_kind = request.headers().get(SOUND_KIND_HEADER).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let kind = NotifySoundKind::parse(raw_kind)?;
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("contenuto del suono mancante".to_string());
    };
    if bytes.len() > super::wav::MAX_BYTES {
        return Err(super::wav::too_large());
    }
    let bytes = bytes.clone();
    crate::blocking(move || super::save(&data_dir(&app)?, &app.state::<NotifySoundsStore>(), kind, &bytes)).await
}

/// Torna al suono predefinito e cancella il file personalizzato.
#[tauri::command]
pub async fn notify_sound_reset(app: AppHandle, kind: NotifySoundKind) -> Result<NotifySounds, String> {
    crate::blocking(move || super::reset(&data_dir(&app)?, &app.state::<NotifySoundsStore>(), kind)).await
}

/// I byte del suono personalizzato, per decodificarlo e suonarlo.
#[tauri::command]
pub async fn notify_sound_read(app: AppHandle, kind: NotifySoundKind) -> Result<Response, String> {
    crate::blocking(move || {
        let bytes = super::read(&data_dir(&app)?, &app.state::<NotifySoundsStore>(), kind)?;
        Ok(Response::new(bytes))
    })
    .await
}
