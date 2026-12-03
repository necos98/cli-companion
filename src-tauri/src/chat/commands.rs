//! Comandi Tauri della chat. Validano l'input, risolvono l'agente tramite il
//! contratto `ChatBridge` e passano il lavoro (che puo' bloccare) all'hub.

use super::hub::{ChatHub, ChatOutput};
use super::model::{ChatEvent, ChatFeatures, PermissionDecision};
use super::permissions::{PermissionPrompt, PERMISSION_WAIT};
use super::terminal::TabTerminal;
use crate::agents::{registry, ChatContext, PermissionVerdict};
use crate::ipc::NotifyPayload;
use crate::workspaces::WorkspaceStore;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

fn validate_tab(tab_id: &str) -> Result<(), String> {
    if crate::ipc::is_valid_tab_id(tab_id) {
        Ok(())
    } else {
        Err("id tab non valido".to_string())
    }
}

/// Un invio sul canale che fallisce vuol dire che il frontend non ascolta piu':
/// non e' un errore della chat.
fn channel_output(on_event: Channel<ChatEvent>) -> ChatOutput {
    Arc::new(move |event| {
        if let Err(e) = on_event.send(event) {
            log::debug!("chat: evento non consegnato al frontend: {e}");
        }
    })
}

fn open(app: &AppHandle, tab_id: &str, agent_id: &str, on_event: Channel<ChatEvent>) -> Result<ChatFeatures, String> {
    let integration = registry::find(agent_id)?;
    let bridge = integration
        .capabilities()
        .chat_bridge
        .ok_or_else(|| format!("L'agente {} non supporta la vista Chat", integration.display_name()))?;
    let workspace_id = crate::pty::workspace_of_tab(app, tab_id).ok_or("Il terminale di questo tab non e' attivo")?;
    let target = app.state::<WorkspaceStore>().find(&workspace_id).ok_or("workspace non trovato")?.target()?;
    let hub = app.state::<ChatHub>();
    let ctx = ChatContext {
        tab_id: tab_id.to_string(),
        target,
        transcript_path: hub.transcript_hint(tab_id, agent_id),
        terminal: Arc::new(TabTerminal { app: app.clone(), tab_id: tab_id.to_string() }),
    };
    hub.open(bridge, agent_id, ctx, channel_output(on_event))
}

/// Apre (o riaggancia) la chat di un tab. Il primo evento sul canale e' uno `Snapshot`.
#[tauri::command]
pub async fn chat_open(
    app: AppHandle,
    tab_id: String,
    agent_id: String,
    on_event: Channel<ChatEvent>,
) -> Result<ChatFeatures, String> {
    validate_tab(&tab_id)?;
    crate::blocking(move || open(&app, &tab_id, &agent_id, on_event)).await
}

/// Invia un messaggio dell'utente alla sessione del tab.
#[tauri::command]
pub async fn chat_send(app: AppHandle, tab_id: String, text: String) -> Result<(), String> {
    validate_tab(&tab_id)?;
    crate::blocking(move || app.state::<ChatHub>().send(&tab_id, &text)).await
}

/// Interrompe il turno in corso.
#[tauri::command]
pub async fn chat_interrupt(app: AppHandle, tab_id: String) -> Result<(), String> {
    validate_tab(&tab_id)?;
    crate::blocking(move || app.state::<ChatHub>().interrupt(&tab_id)).await
}

/// Risponde a una richiesta di permesso della chat.
#[tauri::command]
pub async fn chat_reply_permission(
    app: AppHandle,
    tab_id: String,
    permission_id: String,
    decision: PermissionDecision,
) -> Result<(), String> {
    validate_tab(&tab_id)?;
    crate::blocking(move || app.state::<ChatHub>().reply_permission(&tab_id, &permission_id, decision)).await
}

/// Il tab mostra la chat (`visible`) o il terminale. Con il terminale le
/// richieste di permesso in attesa nella chat tornano al dialogo dell'agente.
#[tauri::command]
pub async fn chat_set_view(app: AppHandle, tab_id: String, visible: bool) -> Result<(), String> {
    validate_tab(&tab_id)?;
    crate::blocking(move || {
        app.state::<ChatHub>().set_chat_visible(&tab_id, visible);
        Ok(())
    })
    .await
}

/// Chiude la chat del tab (idempotente).
#[tauri::command]
pub async fn chat_close(app: AppHandle, tab_id: String) -> Result<(), String> {
    validate_tab(&tab_id)?;
    crate::blocking(move || {
        app.state::<ChatHub>().close(&tab_id);
        Ok(())
    })
    .await
}

/// Il terminale di un tab e' finito: chiude la sua chat e dimentica cio' che si sapeva del tab.
pub fn close_tab(app: &AppHandle, tab_id: &str) {
    app.state::<ChatHub>().forget_tab(tab_id);
}

/// Un hook ammesso di un tab: ne ricorda il transcript e, se e' un frame della
/// chat, lo consegna alla sessione aperta. Non blocca: la logica e' nell'hub.
pub fn on_hook(app: &AppHandle, payload: &NotifyPayload) {
    let Some(tab_id) = payload.tab_id.as_deref() else { return };
    let hub = app.state::<ChatHub>();
    if let Some(path) = payload.transcript_path.as_deref() {
        hub.remember_transcript(tab_id, &payload.agent, path);
    }
    if let Some(frame) = &payload.chat {
        hub.frame(tab_id, &payload.agent, frame);
    }
}

/// Una richiesta di permesso ammessa di un tab: la chat in vista la mostra come
/// card e aspetta la risposta dell'utente (vedi `ChatHub::ask_permission`).
/// Senza il nome del tool non si chiede nulla: l'utente non saprebbe cosa
/// consente. Blocca: la chiama il thread della connessione dell'hook.
pub fn on_permission_request(
    app: &AppHandle,
    payload: &NotifyPayload,
    abandoned: &dyn Fn() -> bool,
) -> Option<PermissionVerdict> {
    let tab_id = payload.tab_id.as_deref()?;
    let tool = payload.tool_name.clone()?;
    let prompt = PermissionPrompt { tool, summary: payload.tool_summary.clone().unwrap_or_default() };
    app.state::<ChatHub>().ask_permission(tab_id, &payload.agent, &prompt, PERMISSION_WAIT, abandoned)
}

/// Chiude tutte le chat (uscita dall'app).
pub fn close_all(app: &AppHandle) {
    app.state::<ChatHub>().close_all();
}
