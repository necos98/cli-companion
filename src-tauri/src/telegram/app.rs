//! Il collegamento dentro l'app vera: avvio, uscita, eventi verso l'interfaccia e
//! osservazione delle board. Le dipendenze vanno solo da qui verso `automation`, che
//! conosce soltanto il suo `ActivityObserver`.

use super::overview::WorkspaceOverview;
use super::port::AppPort;
use super::settings::Settings;
use super::status::TelegramStatus;
use super::transport::CurlTransport;
use super::TelegramService;
use crate::automation::{self, ActivityObserver, AutomationState, TauriHost};
use crate::board::BoardView;
use crate::secrets::OsKeyring;
use crate::store::data_dir;
use crate::workspaces::{Workspace, WorkspaceStore};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

const STATUS_EVENT: &str = "telegram-status";

struct TauriApp(AppHandle);

impl AppPort for TauriApp {
    fn overview(&self) -> Vec<WorkspaceOverview> {
        let workspaces = self.0.state::<WorkspaceStore>().all().into_iter().filter(|ws| !ws.archived);
        workspaces.filter_map(|ws| self.workspace_overview(ws)).collect()
    }

    fn publish(&self, status: &TelegramStatus) {
        if let Err(e) = self.0.emit(STATUS_EVENT, status) {
            log::error!("telegram: evento {STATUS_EVENT} non inviato: {e}");
        }
    }
}

impl TauriApp {
    /// `None` se il workspace e' stato tolto nel frattempo.
    fn workspace_overview(&self, ws: Workspace) -> Option<WorkspaceOverview> {
        let view = self.0.state::<AutomationState>().view(&TauriHost(self.0.clone()), &ws.id).ok()?;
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
