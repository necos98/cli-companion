//! Comandi Tauri della chat. Validano l'input, risolvono l'agente tramite il
//! contratto `ChatBridge` e passano il lavoro (che puo' bloccare) all'hub.

use super::controls::{controls_for, controls_of, ChatControls};
use super::hub::{ChatHub, ChatOutput};
use super::model::{ChatEvent, ChatFeatures, PermissionDecision};
use super::outgoing::{OutgoingAttachment, OutgoingMessage};
use super::permissions::{PermissionPrompt, PERMISSION_WAIT};
use super::terminal::TabTerminal;
use crate::agents::{registry, ChatContext, Effort, HookEvents, PermissionMode, PermissionVerdict};
use crate::attachments::listing::{describe_with_path, AttachmentPaths};
use crate::attachments::storage::Claimed;
use crate::ipc::NotifyPayload;
use crate::platform::{Target, TargetKind};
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

/// Invia un messaggio dell'utente alla sessione del tab, con gli allegati
/// caricati nello staging (`attachments`, id): si spostano nella cartella della
/// sessione (l'id del tab) e tornano nello staging se l'invio fallisce.
#[tauri::command]
pub async fn chat_send(
    app: AppHandle,
    tab_id: String,
    text: String,
    attachments: Option<Vec<String>>,
    wait_for_ready: Option<bool>,
) -> Result<(), String> {
    validate_tab(&tab_id)?;
    let ids = attachments.unwrap_or_default();
    crate::attachments::validate_ids(&ids)?;
    crate::blocking(move || {
        let hub = app.state::<ChatHub>();
        if wait_for_ready.unwrap_or_default() {
            hub.wait_to_send(&tab_id)?;
        }
        if ids.is_empty() {
            return hub.send(&tab_id, &text);
        }
        let env = workspace_kind(&app, &tab_id)?;
        let root = crate::attachments::app::root(&app)?;
        let claimed = Claimed::take(&root, &tab_id, &ids)?;
        let message = outgoing(&text, &claimed, AttachmentPaths { root: &root, env }, &tab_id);
        log_attachments(&tab_id, &message);
        match hub.send_message(&tab_id, message) {
            Ok(()) => Ok(()),
            Err(e) => {
                claimed.release();
                Err(e)
            }
        }
    })
    .await
}

/// L'ambiente dell'agente del tab: decide la forma dei percorsi degli allegati.
fn workspace_kind(app: &AppHandle, tab_id: &str) -> Result<TargetKind, String> {
    let workspace_id = crate::pty::workspace_of_tab(app, tab_id).ok_or("Il terminale di questo tab non e' attivo")?;
    Ok(app.state::<WorkspaceStore>().find(&workspace_id).ok_or("workspace non trovato")?.kind)
}

/// Il messaggio con gli allegati spostati nella sessione `session`.
fn outgoing(text: &str, claimed: &Claimed, paths: AttachmentPaths<'_>, session: &str) -> OutgoingMessage {
    let attachments = claimed
        .attachments()
        .iter()
        .map(|a| OutgoingAttachment {
            name: a.name.clone(),
            mime: a.mime.clone(),
            host_path: crate::attachments::layout::stored_file(paths.root, session, a).unwrap_or_default(),
            line: describe_with_path(paths, session, a),
        })
        .collect();
    OutgoingMessage { text: text.to_string(), attachments }
}

/// Riga di log degli allegati consegnati (nome, tipo e file sull'host).
fn log_attachments(tab_id: &str, message: &OutgoingMessage) {
    let list: Vec<String> =
        message.attachments.iter().map(|a| format!("{} ({}) {}", a.name, a.mime, a.host_path.display())).collect();
    log::info!("chat: {} allegati nel messaggio del tab {tab_id}: {}", list.len(), list.join(", "));
}

/// L'ambiente in cui gira l'agente del tab (Windows se il tab non si trova: i
/// controlli restano quelli dell'agente sul computer).
fn target_of_tab(app: &AppHandle, tab_id: &str) -> Target {
    crate::pty::workspace_of_tab(app, tab_id)
        .and_then(|workspace_id| app.state::<WorkspaceStore>().find(&workspace_id))
        .and_then(|workspace| workspace.target().ok())
        .unwrap_or(Target::Windows)
}

/// fase 4a: chat. I controlli del composer (modello, ragionamento, modalita')
/// per l'agente `agent_id`: cosa offre (letto dall'agente nell'ambiente del tab
/// `tab_id`, in memoria per un'ora) e cosa cambia a sessione aperta.
#[tauri::command]
pub async fn chat_controls(
    app: AppHandle,
    agent_id: String,
    tab_id: Option<String>,
    workspace_id: Option<String>,
) -> Result<ChatControls, String> {
    if let Some(tab_id) = &tab_id {
        validate_tab(tab_id)?;
    }
    crate::blocking(move || {
        let integration = registry::find(&agent_id)?;
        let target = match workspace_id {
            Some(id) => app.state::<WorkspaceStore>().find(&id).ok_or("Workspace non trovato.")?.target()?,
            None => tab_id.as_deref().map_or(Target::Windows, |tab_id| target_of_tab(&app, tab_id)),
        };
        Ok(controls_for(integration, &target))
    })
    .await
}

#[derive(serde::Deserialize)]
pub struct ChatLaunchSettings {
    pub model: Option<String>,
    pub effort: Option<Effort>,
}

#[derive(serde::Serialize)]
pub struct ChatLaunchCommand {
    command: String,
    restore_command: String,
}

fn interactive_command(
    agent_id: &str,
    settings: &ChatLaunchSettings,
) -> Result<crate::agents::InteractiveLaunch, String> {
    let caps = registry::find(agent_id)?.capabilities();
    if let Some(model) = &settings.model {
        if !caps.models.is_some_and(|catalog| catalog.is_valid(model)) {
            return Err("Modello non valido.".into());
        }
    }
    if let Some(level) = settings.effort {
        if !caps.effort.is_some_and(|levels| levels.levels().contains(&level)) {
            return Err("Livello di ragionamento non supportato.".into());
        }
    }
    caps.interactive_launch
        .and_then(|launcher| {
            launcher.launch(&crate::agents::InteractiveRequest {
                model: settings.model.as_deref(),
                effort: settings.effort,
                skill: None,
                instructions_file: None,
            })
        })
        .ok_or_else(|| "Impossibile avviare la chat con le impostazioni selezionate.".into())
}

#[tauri::command]
pub fn chat_interactive_command(
    app: AppHandle,
    agent_id: String,
    tab_id: String,
    settings: ChatLaunchSettings,
) -> Result<ChatLaunchCommand, String> {
    validate_tab(&tab_id)?;
    let launch = interactive_command(&agent_id, &settings)?;
    if !launch.env.is_empty() {
        crate::pty::stage_env(&app, &tab_id, launch.env);
    }
    Ok(ChatLaunchCommand { command: launch.command, restore_command: launch.restore_command })
}

#[cfg(test)]
#[test]
fn draft_settings_reach_the_interactive_command() {
    let mut settings = ChatLaunchSettings { model: Some("gpt-6.2-sol".into()), effort: Some(Effort::Ultra) };
    let launch = interactive_command("codex", &settings).unwrap();
    assert!(launch.command.contains("--model gpt-6.2-sol"));
    assert!(launch.command.contains("model_reasoning_effort=ultra"));
    assert!(launch.command.contains("--dangerously-bypass-approvals-and-sandbox"));
    assert_eq!(launch.command, launch.restore_command);
    settings.model = Some("invalid ; echo".into());
    assert!(interactive_command("codex", &settings).is_err());
    settings.model = None;
    settings.effort = Some(Effort::Off);
    assert!(interactive_command("codex", &settings).is_err());
}

/// fase 4a: chat. Cambia il modello della sessione aperta del tab.
#[tauri::command]
pub async fn chat_set_model(app: AppHandle, tab_id: String, model: String) -> Result<(), String> {
    validate_tab(&tab_id)?;
    crate::blocking(move || {
        let hub = app.state::<ChatHub>();
        let agent_id = hub.agent_of(&tab_id).ok_or("Nessuna chat aperta per questo tab")?;
        let integration = registry::find(&agent_id)?;
        let catalog = integration.capabilities().models.ok_or("L'agente non dichiara i suoi modelli")?;
        if !catalog.is_valid(&model) {
            return Err(format!("Modello non valido: {model}"));
        }
        if controls_of(integration).model.live {
            hub.set_model(&tab_id, &model)
        } else {
            Err("L'agente non cambia modello a sessione aperta".to_string())
        }
    })
    .await
}

/// fase 4a: chat. Cambia il ragionamento della sessione aperta del tab.
#[tauri::command]
pub async fn chat_set_effort(app: AppHandle, tab_id: String, effort: Effort) -> Result<(), String> {
    validate_tab(&tab_id)?;
    crate::blocking(move || {
        let hub = app.state::<ChatHub>();
        let agent_id = hub.agent_of(&tab_id).ok_or("Nessuna chat aperta per questo tab")?;
        let controls = controls_of(registry::find(&agent_id)?);
        if !controls.effort_levels.iter().any(|level| level.id == effort.as_str()) {
            return Err(format!("Livello di ragionamento non supportato: {}", effort.as_str()));
        }
        if controls.effort.live {
            hub.set_effort(&tab_id, effort)
        } else {
            Err("L'agente non cambia ragionamento a sessione aperta".to_string())
        }
    })
    .await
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

/// Il terminale `owner` di un tab e' finito: l'agente ferma cio' che ha avviato per lui e,
/// se il tab non e' stato riaperto nel frattempo (`reopened`), si chiude la sua chat e si
/// dimentica cio' che si sapeva del tab. Un tab riaperto ha gia' una chat e un lancio suoi.
pub fn close_tab(app: &AppHandle, tab_id: &str, owner: u32, reopened: bool) {
    if !reopened {
        app.state::<ChatHub>().forget_tab(tab_id);
    }
    super::launch::release_launch(app, tab_id, owner);
}

/// Un hook ammesso di un tab: ne ricorda il transcript e, se e' un frame della
/// chat, lo consegna alla sessione aperta. Non blocca: la logica e' nell'hub.
pub fn on_hook(app: &AppHandle, payload: &NotifyPayload) {
    let Some(tab_id) = payload.tab_id.as_deref() else { return };
    let hub = app.state::<ChatHub>();
    if let Some(path) = payload.transcript_path.as_deref() {
        hub.remember_transcript(tab_id, &payload.agent, path);
        hub.transcript(tab_id, &payload.agent, path);
    }
    if let Some(frame) = &payload.chat {
        hub.frame(tab_id, &payload.agent, frame);
    }
}

/// L'hook dell'agente sa applicare la decisione presa nell'app? Solo allora la
/// richiesta si trattiene come card: se l'hook non puo' riceverla, l'agente
/// chiede nel suo terminale e un'eventuale card viene dalla sorgente della chat
/// (due card per la stessa richiesta, di cui una inutile, confonderebbero).
pub(super) fn hook_applies_decisions(hooks: Option<&dyn HookEvents>) -> bool {
    hooks.is_some_and(|hooks| hooks.permission_output(&PermissionVerdict::Allow).is_some())
}

/// La finestra principale e' passata in primo piano, o non lo e' piu'.
pub fn window_focused(app: &AppHandle, focused: bool) {
    app.state::<ChatHub>().set_foreground(focused);
}

/// Una richiesta di permesso ammessa di un tab: la chat in vista la mostra come
/// card, o la riceve chi decide da lontano, e si aspetta la risposta dell'utente
/// (vedi `ChatHub::ask_permission`).
/// Senza il nome del tool non si chiede nulla: l'utente non saprebbe cosa
/// consente. Blocca: la chiama il thread della connessione dell'hook.
pub fn on_permission_request(
    app: &AppHandle,
    payload: &NotifyPayload,
    abandoned: &dyn Fn() -> bool,
) -> Option<PermissionVerdict> {
    let tab_id = payload.tab_id.as_deref()?;
    let hooks = registry::find(&payload.agent).ok().and_then(|integration| integration.capabilities().hook_events);
    if !hook_applies_decisions(hooks) {
        return None;
    }
    let tool = payload.tool_name.clone()?;
    let prompt = PermissionPrompt {
        tool,
        summary: payload.tool_summary.clone().unwrap_or_default(),
        complete: payload.tool_summary_complete,
    };
    app.state::<ChatHub>().ask_permission(tab_id, &payload.agent, &prompt, PERMISSION_WAIT, abandoned)
}

/// Chiude tutte le chat (uscita dall'app).
pub fn close_all(app: &AppHandle) {
    app.state::<ChatHub>().close_all();
    super::launch::release_all_launches(app);
}

/// fase 4a: chat. Cambia la modalita' di permesso della sessione aperta del tab
/// (`"plan"` | `"default"` | `"accept-edits"` | `"bypass"`).
#[tauri::command]
pub async fn chat_set_mode(app: AppHandle, tab_id: String, mode: String) -> Result<(), String> {
    validate_tab(&tab_id)?;
    let mode = PermissionMode::parse(&mode).ok_or_else(|| format!("Modalità non valida: {mode}"))?;
    crate::blocking(move || {
        let hub = app.state::<ChatHub>();
        let agent_id = hub.agent_of(&tab_id).ok_or("Nessuna chat aperta per questo tab")?;
        if controls_of(registry::find(&agent_id)?).mode.live {
            hub.set_mode(&tab_id, mode)
        } else {
            Err("L'agente non cambia modalità a sessione aperta".to_string())
        }
    })
    .await
}
