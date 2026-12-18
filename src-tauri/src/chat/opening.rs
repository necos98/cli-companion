//! L'apertura della chat di un tab: dall'agente e dal workspace al contesto che il suo
//! adattatore riceve.

use super::hub::{ChatHub, ChatOutput};
use super::model::ChatFeatures;
use super::terminal::TabTerminal;
use crate::agents::{registry, ChatBridge, ChatContext};
use crate::workspaces::WorkspaceStore;
use std::sync::Arc;
use tauri::{AppHandle, Manager};

/// Cosa serve per aprire la chat del tab. Richiede un terminale vivo.
fn context(app: &AppHandle, tab_id: &str, agent_id: &str) -> Result<(&'static dyn ChatBridge, ChatContext), String> {
    let integration = registry::find(agent_id)?;
    let bridge = integration
        .capabilities()
        .chat_bridge
        .ok_or_else(|| format!("L'agente {} non supporta la vista Chat", integration.display_name()))?;
    let workspace_id = crate::pty::workspace_of_tab(app, tab_id).ok_or("Il terminale di questo tab non e' attivo")?;
    let target = app.state::<WorkspaceStore>().find(&workspace_id).ok_or("workspace non trovato")?.target()?;
    let hub = app.state::<ChatHub>();
    // Il core ha scartato il lancio con la chat di questo terminale: il motivo e' il suo, non dell'agente.
    if let Some(reason) = hub.launches.refusal(tab_id) {
        return Err(reason);
    }
    let ctx = ChatContext {
        tab_id: tab_id.to_string(),
        target,
        transcript_path: hub.transcript_hint(tab_id, agent_id),
        terminal: Arc::new(TabTerminal { app: app.clone(), tab_id: tab_id.to_string() }),
    };
    Ok((bridge, ctx))
}

/// Apre la chat, o riaggancia quella aperta, con `output` come destinatario.
pub(super) fn open(app: &AppHandle, tab_id: &str, agent_id: &str, output: ChatOutput) -> Result<ChatFeatures, String> {
    let (bridge, ctx) = context(app, tab_id, agent_id)?;
    app.state::<ChatHub>().open(bridge, agent_id, ctx, output)
}

/// Apre la chat del tab se non lo e' gia', senza destinatario: serve a chi la guida da
/// lontano quando nessuno l'ha ancora mostrata. Bloccante.
pub fn open_unattended(app: &AppHandle, tab_id: &str, agent_id: &str) -> Result<(), String> {
    let (bridge, ctx) = context(app, tab_id, agent_id)?;
    app.state::<ChatHub>().open_unattended(bridge, agent_id, ctx)
}
