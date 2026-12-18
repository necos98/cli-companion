//! Comandi Tauri del collegamento con Telegram. Portachiavi, disco e rete girano in
//! `crate::blocking`. Il token entra da `telegram_connect` e non torna mai indietro.

use super::settings::TelegramAlerts;
use super::status::TelegramStatus;
use super::TelegramService;
use std::sync::Arc;
use tauri::{AppHandle, Manager};

const NOT_READY: &str = "Il collegamento con Telegram non è disponibile: riavvia l'app.";

/// Esegue `f` sul servizio, fuori dal main thread.
async fn with_service(
    app: AppHandle,
    f: impl FnOnce(&TelegramService) -> Result<TelegramStatus, String> + Send + 'static,
) -> Result<TelegramStatus, String> {
    let service = app.try_state::<Arc<TelegramService>>().ok_or(NOT_READY)?.inner().clone();
    crate::blocking(move || f(&service)).await
}

#[tauri::command]
pub async fn telegram_status(app: AppHandle) -> Result<TelegramStatus, String> {
    with_service(app, |service| Ok(service.status())).await
}

#[tauri::command]
pub async fn telegram_connect(app: AppHandle, token: String) -> Result<TelegramStatus, String> {
    with_service(app, move |service| service.connect(&token)).await
}

#[tauri::command]
pub async fn telegram_disconnect(app: AppHandle) -> Result<TelegramStatus, String> {
    with_service(app, TelegramService::disconnect).await
}

#[tauri::command]
pub async fn telegram_pairing_start(app: AppHandle) -> Result<TelegramStatus, String> {
    with_service(app, TelegramService::start_pairing).await
}

#[tauri::command]
pub async fn telegram_pairing_cancel(app: AppHandle) -> Result<TelegramStatus, String> {
    with_service(app, |service| Ok(service.cancel_pairing())).await
}

#[tauri::command]
pub async fn telegram_pairing_confirm(app: AppHandle, user_id: i64) -> Result<TelegramStatus, String> {
    with_service(app, move |service| service.confirm_pairing(user_id)).await
}

#[tauri::command]
pub async fn telegram_alerts_set(app: AppHandle, alerts: TelegramAlerts) -> Result<TelegramStatus, String> {
    with_service(app, move |service| service.set_alerts(alerts)).await
}

/// Accende o spegne le decisioni sui permessi da Telegram.
#[tauri::command]
pub async fn telegram_remote_permissions_set(app: AppHandle, enabled: bool) -> Result<TelegramStatus, String> {
    with_service(app, move |service| service.set_remote_permissions(enabled)).await
}

/// Accende o spegne la chat con le sessioni aperte da Telegram.
#[tauri::command]
pub async fn telegram_remote_chat_set(app: AppHandle, enabled: bool) -> Result<TelegramStatus, String> {
    with_service(app, move |service| service.set_remote_chat(enabled)).await
}

#[tauri::command]
pub async fn telegram_send_test(app: AppHandle) -> Result<TelegramStatus, String> {
    with_service(app, TelegramService::send_test).await
}
