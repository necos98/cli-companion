//! Il collegamento dentro l'app vera: avvio, uscita, eventi verso l'interfaccia e
//! osservazione delle board. Le dipendenze vanno solo da qui verso `automation`, che
//! conosce soltanto il suo `ActivityObserver`.

use super::overview::WorkspaceOverview;
use super::port::{AppPort, Origin, RemoteSession, WorkspaceBoard};
use super::settings::Settings;
use super::status::TelegramStatus;
use super::transport::CurlTransport;
use super::TelegramService;
use crate::agents::registry;
use crate::automation::{self, ActivityObserver, AnswerError, AutomationState, QuestionRef, TauriHost};
use crate::board::{BoardView, TaskAction, TaskRef};
use crate::chat::{
    open_unattended, AfarError, ChatHub, HeldOutcome, HeldPermission, OpenSession, RemoteApprover, RemoteDecision,
    TurnWatch,
};
use crate::secrets::OsKeyring;
use crate::store::data_dir;
use crate::workspaces::{Workspace, WorkspaceStore};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

const STATUS_EVENT: &str = "telegram-status";

struct TauriApp(AppHandle);

impl AppPort for TauriApp {
    fn overview(&self) -> Vec<WorkspaceOverview> {
        self.active_workspaces().filter_map(|ws| self.workspace_overview(ws)).collect()
    }

    fn publish(&self, status: &TelegramStatus) {
        if let Err(e) = self.0.emit(STATUS_EVENT, status) {
            log::error!("telegram: evento {STATUS_EVENT} non inviato: {e}");
        }
    }

    fn boards(&self) -> Vec<WorkspaceBoard> {
        self.active_workspaces().filter_map(|ws| self.workspace_board(&ws)).collect()
    }

    fn board(&self, workspace_id: &str) -> Option<WorkspaceBoard> {
        let ws = self.0.state::<WorkspaceStore>().find(workspace_id).filter(|ws| !ws.archived)?;
        self.workspace_board(&ws)
    }

    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        tauri::async_runtime::spawn_blocking(job);
    }

    fn set_paused(&self, workspace_id: &str, paused: bool) -> Result<(), String> {
        automation::set_queue_paused(&self.0, workspace_id, paused)
    }

    fn act_on_task(&self, task: &TaskRef, action: TaskAction) -> Result<(), String> {
        automation::act_on_task(&self.0, &task.workspace_id, &task.task_id, action)
    }

    fn decide_proposal(&self, workspace_id: &str, id: &str, accept: bool, standby: bool) -> Result<(), String> {
        automation::decide_proposal(&self.0, workspace_id, id, accept, standby)
    }

    fn decide_settings(&self, workspace_id: &str, id: &str, accept: bool) -> Result<(), String> {
        automation::decide_settings_proposal(&self.0, workspace_id, id, accept)
    }

    fn answer(&self, question: &QuestionRef, text: &str) -> Result<(), AnswerError> {
        automation::answer_worker(&self.0, question, text)
    }

    fn sessions(&self) -> Vec<RemoteSession> {
        self.0.state::<ChatHub>().sessions.list().into_iter().filter_map(|s| self.remote_session(s)).collect()
    }

    fn send_to_session(&self, session: &OpenSession, text: &str) -> Result<TurnWatch, AfarError> {
        let tab_id = &session.tab_id;
        open_unattended(&self.0, tab_id, &session.agent_id).map_err(AfarError::Unavailable)?;
        let hub = self.0.state::<ChatHub>();
        hub.wait_to_send(tab_id).map_err(AfarError::Unavailable)?;
        let watch = hub.send_from_afar(tab_id, text)?;
        automation::announce_reply(&self.0, tab_id);
        Ok(watch)
    }

    fn interrupt_session(&self, session: &OpenSession) -> Result<bool, String> {
        open_unattended(&self.0, &session.tab_id, &session.agent_id)?;
        let hub = self.0.state::<ChatHub>();
        if !hub.can_interrupt(&session.tab_id) {
            return Ok(false);
        }
        hub.interrupt(&session.tab_id).map(|()| true)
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

impl TauriApp {
    fn active_workspaces(&self) -> impl Iterator<Item = Workspace> {
        self.0.state::<WorkspaceStore>().all().into_iter().filter(|ws| !ws.archived)
    }

    /// `None` se il terminale non e' piu' vivo o il workspace e' archiviato.
    fn remote_session(&self, session: OpenSession) -> Option<RemoteSession> {
        let workspace_id = crate::pty::workspace_of_tab(&self.0, &session.tab_id)?;
        let ws = self.0.state::<WorkspaceStore>().find(&workspace_id).filter(|ws| !ws.archived)?;
        let at_rest = self.0.state::<ChatHub>().is_at_rest(&session.tab_id);
        Some(RemoteSession { session, workspace_id, workspace: ws.name, at_rest })
    }

    /// `None` se il workspace e' stato tolto nel frattempo.
    fn workspace_board(&self, ws: &Workspace) -> Option<WorkspaceBoard> {
        let view = self.0.state::<AutomationState>().view(&TauriHost(self.0.clone()), &ws.id).ok()?;
        Some(WorkspaceBoard { name: ws.name.clone(), view })
    }

    /// `None` se il workspace e' stato tolto nel frattempo.
    fn workspace_overview(&self, ws: Workspace) -> Option<WorkspaceOverview> {
        let view = self.workspace_board(&ws)?.view;
        let proposals = if ws.project_enabled { self.project_proposals(&ws.id) } else { 0 };
        Some(WorkspaceOverview::new(ws.name, &view, proposals))
    }

    fn project_proposals(&self, ws_id: &str) -> usize {
        match crate::project::commands::load(&self.0, ws_id) {
            Ok(project) => project.proposals.len(),
            Err(e) => {
                log::warn!("telegram: proposte del Progetto {ws_id} non lette: {e}");
                0
            }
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
        Box::new(TauriApp(handle.clone())),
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
