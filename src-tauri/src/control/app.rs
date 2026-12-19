//! `AppControl` sull'app vera.

use super::port::{AppControl, RemoteSession, WorkspaceBoard};
use crate::automation::{self, AnswerError, AutomationState, QuestionRef, TauriHost};
use crate::chat::{open_unattended, AfarError, ChatHub, OpenSession, TurnWatch};
use crate::workspaces::{Workspace, WorkspaceStore};
use tauri::{AppHandle, Manager};

/// L'app vera. Chi ha bisogno di altro le aggiunge il proprio trait.
pub struct TauriControl(pub AppHandle);

impl TauriControl {
    pub fn active_workspaces(&self) -> impl Iterator<Item = Workspace> {
        self.0.state::<WorkspaceStore>().all().into_iter().filter(|ws| !ws.archived)
    }

    /// Le code dei workspace archiviati, nell'ordine dell'elenco. Non fa parte di `AppControl`: chi comanda code e
    /// sessioni non li vede.
    pub fn archived_boards(&self) -> Vec<WorkspaceBoard> {
        let all = self.0.state::<WorkspaceStore>().all();
        all.iter().filter(|ws| ws.archived).filter_map(|ws| self.workspace_board(ws)).collect()
    }

    /// `None` se il workspace e' stato tolto nel frattempo.
    pub fn workspace_board(&self, ws: &Workspace) -> Option<WorkspaceBoard> {
        let view = self.0.state::<AutomationState>().view(&TauriHost(self.0.clone()), &ws.id).ok()?;
        Some(WorkspaceBoard { name: ws.name.clone(), group: ws.group.clone(), view })
    }

    /// `None` se il terminale non e' piu' vivo o il workspace e' archiviato.
    fn remote_session(&self, session: OpenSession) -> Option<RemoteSession> {
        let workspace_id = crate::pty::workspace_of_tab(&self.0, &session.tab_id)?;
        let ws = self.0.state::<WorkspaceStore>().find(&workspace_id).filter(|ws| !ws.archived)?;
        let at_rest = self.0.state::<ChatHub>().is_at_rest(&session.tab_id);
        Some(RemoteSession { session, workspace_id, workspace: ws.name, at_rest })
    }
}

impl AppControl for TauriControl {
    fn boards(&self) -> Vec<WorkspaceBoard> {
        self.active_workspaces().filter_map(|ws| self.workspace_board(&ws)).collect()
    }

    fn board(&self, workspace_id: &str) -> Option<WorkspaceBoard> {
        let ws = self.0.state::<WorkspaceStore>().find(workspace_id).filter(|ws| !ws.archived)?;
        self.workspace_board(&ws)
    }

    fn set_paused(&self, workspace_id: &str, paused: bool) -> Result<(), String> {
        automation::set_queue_paused(&self.0, workspace_id, paused)
    }

    fn decide_proposal(&self, workspace_id: &str, id: &str, accept: bool, standby: bool) -> Result<(), String> {
        automation::decide_proposal(&self.0, workspace_id, id, accept, standby)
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
        hub.wait_to_send(tab_id)?;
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
}
