//! L'app finta di chi comanda da fuori: le decisioni si annotano soltanto, le sessioni
//! passano dall'hub vero della chat con un agente finto.

use super::port::{AppControl, RemoteSession, WorkspaceBoard};
use crate::agents::testing::FakeIntegration;
use crate::agents::{ChatContext, TerminalInput};
use crate::automation::{AnswerError, QuestionRef};
use crate::board::{
    AgentGate, Board, BoardView, FailCause, FailReason, Finished, Run, RunPhase, Task, TaskReport, TaskSpec, TaskState,
    WorkerActivity,
};
use crate::chat::{AfarError, ChatHub, OpenSession, TurnWatch};
use crate::platform::Target;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Il workspace delle sessioni finte.
pub const SESSIONS_WORKSPACE: &str = "ws-1";

#[derive(Default)]
pub struct FakeControl {
    pub boards: Mutex<Vec<WorkspaceBoard>>,
    /// Le decisioni ricevute, in ordine.
    pub decisions: Mutex<Vec<String>>,
    /// Il rifiuto delle prossime decisioni.
    pub refusal: Mutex<Option<String>>,
    /// L'esito delle prossime risposte a un worker.
    pub answer_error: Mutex<Option<AnswerError>>,
    pub hub: ChatHub,
    /// L'agente di tutte le sessioni.
    pub agent: FakeAgent,
    /// Le sessioni aperte, tutte nel workspace `ws-1`.
    pub sessions: Mutex<Vec<OpenSession>>,
    /// I tab il cui agente ha ricevuto un messaggio: l'interfaccia li mostra al lavoro.
    pub replied: Mutex<Vec<String>>,
}

pub struct FakeAgent(pub FakeIntegration);

impl Default for FakeAgent {
    fn default() -> Self {
        Self(FakeIntegration::full("fake"))
    }
}

struct NoTerminal;

impl TerminalInput for NoTerminal {
    fn write(&self, _: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn write_after(&self, _: Duration, _: Vec<u8>) {}
}

pub fn chat_context(tab_id: &str) -> ChatContext {
    let terminal = Arc::new(NoTerminal);
    ChatContext { tab_id: tab_id.to_string(), target: Target::Windows, transcript_path: None, terminal }
}

impl FakeControl {
    /// Mette questa board al posto di quella con lo stesso workspace.
    pub fn show(&self, name: &str, view: BoardView) {
        let mut boards = self.boards.lock().unwrap();
        boards.retain(|board| board.view.workspace_id != view.workspace_id);
        boards.push(WorkspaceBoard { name: name.into(), group: None, view });
    }

    /// Le decisioni ricevute finora; poi l'elenco riparte vuoto.
    pub fn decided(&self) -> Vec<String> {
        std::mem::take(&mut *self.decisions.lock().unwrap())
    }

    pub fn decide(&self, what: String) -> Result<(), String> {
        self.decisions.lock().unwrap().push(what);
        self.refusal.lock().unwrap().clone().map_or(Ok(()), Err)
    }
}

/// Un finto costruito sopra `FakeControl`: ne prende tutto `AppControl`.
pub trait ControlledFake: Send + Sync {
    fn control(&self) -> &FakeControl;
}

impl<T: ControlledFake> AppControl for T {
    fn boards(&self) -> Vec<WorkspaceBoard> {
        self.control().boards.lock().unwrap().clone()
    }

    fn board(&self, workspace_id: &str) -> Option<WorkspaceBoard> {
        self.boards().into_iter().find(|board| board.view.workspace_id == workspace_id)
    }

    fn set_paused(&self, workspace_id: &str, paused: bool) -> Result<(), String> {
        self.control().decide(format!("pause {workspace_id} {paused}"))
    }

    fn decide_proposal(&self, workspace_id: &str, id: &str, accept: bool, standby: bool) -> Result<(), String> {
        self.control().decide(format!("proposal {workspace_id}/{id} accept={accept} standby={standby}"))
    }

    fn answer(&self, question: &QuestionRef, text: &str) -> Result<(), AnswerError> {
        if let Some(error) = self.control().answer_error.lock().unwrap().clone() {
            return Err(error);
        }
        let QuestionRef { workspace_id, task_id, question_id } = question;
        let decision = format!("answer {workspace_id}/{task_id}/{question_id}: {text}");
        self.control().decisions.lock().unwrap().push(decision);
        Ok(())
    }

    fn sessions(&self) -> Vec<RemoteSession> {
        let sessions = self.control().sessions.lock().unwrap().clone();
        let remote = |session: OpenSession| {
            let at_rest = self.control().hub.is_at_rest(&session.tab_id);
            let workspace_id = SESSIONS_WORKSPACE.to_string();
            RemoteSession { session, workspace_id, workspace: "Alfa".into(), at_rest }
        };
        sessions.into_iter().map(remote).collect()
    }

    fn send_to_session(&self, session: &OpenSession, text: &str) -> Result<TurnWatch, AfarError> {
        let (app, tab) = (self.control(), &session.tab_id);
        app.hub.open_unattended(&app.agent.0, &session.agent_id, chat_context(tab)).map_err(AfarError::Unavailable)?;
        app.hub.wait_to_send(tab)?;
        let watch = app.hub.send_from_afar(tab, text)?;
        app.replied.lock().unwrap().push(tab.clone());
        Ok(watch)
    }

    fn interrupt_session(&self, session: &OpenSession) -> Result<bool, String> {
        let app = self.control();
        app.hub.open_unattended(&app.agent.0, &session.agent_id, chat_context(&session.tab_id))?;
        if !app.hub.can_interrupt(&session.tab_id) {
            return Ok(false);
        }
        app.hub.interrupt(&session.tab_id).map(|()| true)
    }
}

/// Aggiunge alla board un task "Titolo <id>" in questo stato.
pub fn put_task(board: &mut Board, id: &str, state: TaskState) {
    let mut task = board.tasks.iter().position(|t| t.id == id).map(|at| board.tasks.remove(at)).unwrap_or_else(|| {
        let spec = TaskSpec { id: id.into(), title: format!("Titolo {id}"), ..TaskSpec::default() };
        Task::from_spec(spec, 0)
    });
    task.set_state(state);
    board.tasks.push(task);
}

pub fn finished(at: i64, report: Option<TaskReport>) -> Finished {
    Finished { started_at: Some(0), finished_at: at, report }
}

pub fn failed(at: i64, reason: FailReason) -> TaskState {
    TaskState::Failed { finished: finished(at, None), cause: FailCause::Other, reason: Some(reason) }
}

pub fn live(worker: WorkerActivity) -> TaskState {
    let phase = RunPhase::Live { session: "tab-1".into(), worker };
    TaskState::Running(Run { started_at: 0, previous_attempt: None, phase })
}

pub fn board_view(board: &Board) -> BoardView {
    board.view_with(None, false, &AgentGate::default())
}
