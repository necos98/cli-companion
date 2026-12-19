//! Il collegamento dentro l'app vera: avvio, uscita, eventi verso l'interfaccia e
//! osservazione delle board. Le dipendenze vanno solo da qui verso `automation`, che
//! conosce soltanto il suo `ActivityObserver`.

use super::overview::WorkspaceOverview;
use super::port::{AppPort, Origin};
use super::settings::Settings;
use super::status::TelegramStatus;
use super::transport::CurlTransport;
use super::TelegramService;
use crate::agents::registry;
use crate::automation::{self, ActivityObserver, AutomationState, TauriHost};
use crate::board::{BoardView, TaskAction, TaskRef};
use crate::chat::{ChatHub, HeldOutcome, HeldPermission, RemoteApprover, RemoteDecision};
use crate::control::TauriControl;
use crate::secrets::OsKeyring;
use crate::store::data_dir;
use crate::workspaces::{Workspace, WorkspaceStore};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

const STATUS_EVENT: &str = "telegram-status";

impl AppPort for TauriControl {
    fn overview(&self) -> Vec<WorkspaceOverview> {
        self.active_workspaces().filter_map(|ws| workspace_overview(self, ws)).collect()
    }

    fn publish(&self, status: &TelegramStatus) {
        if let Err(e) = self.0.emit(STATUS_EVENT, status) {
            log::error!("telegram: evento {STATUS_EVENT} non inviato: {e}");
        }
    }

    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        tauri::async_runtime::spawn_blocking(job);
    }

    fn act_on_task(&self, task: &TaskRef, action: TaskAction) -> Result<(), String> {
        automation::act_on_task(&self.0, &task.workspace_id, &task.task_id, action)
    }

    fn decide_settings(&self, workspace_id: &str, id: &str, accept: bool) -> Result<(), String> {
        automation::decide_settings_proposal(&self.0, workspace_id, id, accept)
    }

    fn origin(&self, tab_id: &str, agent_id: &str) -> Origin {
        let ws = crate::pty::workspace_of_tab(&self.0, tab_id);
        let ws = ws.and_then(|id| self.0.state::<WorkspaceStore>().find(&id));
        let agent = registry::find(agent_id).map_or(agent_id, |agent| agent.display_name());
        Origin { workspace: ws.map(|ws| ws.name).unwrap_or_default(), agent: agent.to_string() }
    }

    fn decide_permission(&self, tab_id: &str, id: &str, decision: RemoteDecision) -> bool {
        let applied = self.0.state::<ChatHub>().decide_remotely(tab_id, id, decision);
        if applied {
            automation::announce_reply(&self.0, tab_id);
        }
        applied
    }

    fn release_permissions(&self) {
        self.0.state::<ChatHub>().remote_approver_left();
    }
}

/// Chi decide i permessi da Telegram, visto dalla chat.
struct Approver(Arc<TelegramService>);

impl RemoteApprover for Approver {
    fn available(&self) -> bool {
        self.0.permissions_available()
    }

    fn held(&self, request: &HeldPermission) {
        self.0.permission_held(request);
    }

    fn settled(&self, id: &str, outcome: HeldOutcome) {
        self.0.permission_settled(id, outcome);
    }
}

/// `None` se il workspace e' stato tolto nel frattempo.
fn workspace_overview(app: &TauriControl, ws: Workspace) -> Option<WorkspaceOverview> {
    let view = app.workspace_board(&ws)?.view;
    let proposals = if ws.project_enabled { project_proposals(&app.0, &ws.id) } else { 0 };
    Some(WorkspaceOverview::new(ws.name, &view, proposals))
}

fn project_proposals(app: &AppHandle, ws_id: &str) -> usize {
    match crate::project::commands::load(app, ws_id) {
        Ok(project) => project.proposals.len(),
        Err(e) => {
            log::warn!("telegram: proposte del Progetto {ws_id} non lette: {e}");
            0
        }
    }
}

/// Passa al collegamento cio' che succede nelle code.
struct Observer {
    app: AppHandle,
    service: Arc<TelegramService>,
}

impl Observer {
    fn workspace_name(&self, ws_id: &str) -> String {
        self.app.state::<WorkspaceStore>().find(ws_id).map(|ws| ws.name).unwrap_or_default()
    }
}

impl ActivityObserver for Observer {
    fn board_changed(&self, view: &BoardView) {
        self.service.board_changed(&self.workspace_name(&view.workspace_id), view);
    }

    fn project_proposed(&self, ws_id: &str, reason: &str) {
        self.service.project_proposed(&self.workspace_name(ws_id), reason);
    }
}

/// Prepara il collegamento e, se un bot e' configurato, lo accende in background. Da
/// chiamare con le board caricate e prima che l'automazione parta: cio' che le board
/// contengono adesso non e' una novita'.
pub fn init(app: &tauri::App) {
    let handle = app.handle();
    let dir = match data_dir(handle) {
        Ok(dir) => dir,
        Err(e) => {
            log::error!("telegram: cartella dati non disponibile: {e}");
            return;
        }
    };
    let service = Arc::new(TelegramService::new(
        Settings::load(dir),
        Box::new(automation::now_millis),
        Box::new(TauriControl(handle.clone())),
        Box::new(OsKeyring),
        Box::new(|| Arc::new(CurlTransport::default())),
    ));
    let host = TauriHost(handle.clone());
    for ws in handle.state::<WorkspaceStore>().all() {
        if let Ok(view) = handle.state::<AutomationState>().view(&host, &ws.id) {
            service.seed_board(&view);
        }
    }
    app.manage(service.clone());
    handle.state::<ChatHub>().set_remote_approver(Arc::new(Approver(service.clone())));
    automation::set_observer(handle, Box::new(Observer { app: handle.clone(), service: service.clone() }));
    if service.is_configured() {
        tauri::async_runtime::spawn_blocking(move || service.start_saved());
    }
}

/// Ferma il collegamento all'uscita dell'app: nessun `curl` resta vivo.
pub fn close(app: &AppHandle) {
    if let Some(service) = app.try_state::<Arc<TelegramService>>() {
        service.close();
    }
}
