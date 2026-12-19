//! Comandi Tauri dell'assistente. Le conferme entrano solo da qui: nessuno strumento del
//! modello arriva ad `assistant_confirm`.

use super::events::{AssistantOrigin, AssistantView};
use super::service::AssistantService;
use super::ui::{AssistantUiReply, UiCalls};
use std::sync::Arc;
use tauri::{AppHandle, Manager};

const NOT_READY: &str = "L'assistente non è disponibile: riavvia l'app.";

/// Esegue `f` sul servizio, fuori dal main thread.
async fn with_service<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&AssistantService) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let service = app.try_state::<Arc<AssistantService>>().ok_or(NOT_READY)?.inner().clone();
    crate::blocking(move || f(&service)).await
}

#[tauri::command]
pub async fn assistant_view(app: AppHandle) -> Result<AssistantView, String> {
    with_service(app, |service| Ok(service.view())).await
}

/// L'utente ha aperto il pannello: prepara la sessione.
#[tauri::command]
pub async fn assistant_warm(app: AppHandle) -> Result<(), String> {
    with_service(app, |service| {
        service.warm();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn assistant_enable(app: AppHandle, enabled: bool) -> Result<(), String> {
    with_service(app, move |service| service.enable(enabled)).await
}

#[tauri::command]
pub async fn assistant_ask(app: AppHandle, text: String, origin: AssistantOrigin) -> Result<(), String> {
    with_service(app, move |service| service.ask(&text, origin)).await
}

#[tauri::command]
pub async fn assistant_retry(app: AppHandle) -> Result<(), String> {
    with_service(app, AssistantService::retry).await
}

#[tauri::command]
pub async fn assistant_interrupt(app: AppHandle) -> Result<(), String> {
    with_service(app, |service| {
        service.interrupt();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn assistant_renew(app: AppHandle) -> Result<(), String> {
    with_service(app, |service| {
        service.renew();
        Ok(())
    })
    .await
}

/// Apre la richiesta di accettare una proposta appena arrivata, perche' la voce la legga. Non la
/// esegue. Se la proposta e' gia' stata decisa non apre nulla. Restituisce la conversazione com'e' ora.
#[tauri::command]
pub async fn assistant_announce_proposal(
    app: AppHandle,
    workspace_id: String,
    id: String,
) -> Result<AssistantView, String> {
    with_service(app, move |service| service.announce_proposal(&workspace_id, &id)).await
}

#[tauri::command]
pub async fn assistant_confirm(app: AppHandle, id: String) -> Result<(), String> {
    with_service(app, move |service| service.confirm(&id)).await
}

#[tauri::command]
pub async fn assistant_cancel(app: AppHandle, id: String) -> Result<(), String> {
    with_service(app, move |service| service.cancel(&id)).await
}

/// La risposta dell'interfaccia a `assistant-ui-request`.
#[tauri::command]
pub fn assistant_ui_reply(app: AppHandle, id: String, reply: AssistantUiReply) {
    app.state::<UiCalls>().reply(&id, reply);
}
