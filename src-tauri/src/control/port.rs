//! Cio' che chi comanda da fuori chiede all'app. L'app vera e' `TauriControl`, i test
//! usano un finto.

use crate::automation::{AnswerError, QuestionRef};
use crate::board::BoardView;
use crate::chat::{AfarError, OpenSession, SessionActivity, TurnWatch};

/// La coda di un workspace col suo nome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBoard {
    pub name: String,
    /// Il gruppo della sidebar.
    pub group: Option<String>,
    pub view: BoardView,
}

/// Una sessione aperta a cui si puo' scrivere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSession {
    pub session: OpenSession,
    pub workspace_id: String,
    /// Il nome del workspace.
    pub workspace: String,
    /// La conversazione dice che l'ultimo turno e' finito.
    pub at_rest: bool,
}

impl RemoteSession {
    /// Lo stato da mostrare. La conversazione sa prima dell'app che un turno e' finito, o
    /// interrotto; di un worker decide il suo task.
    pub fn activity(&self) -> SessionActivity {
        match self.session.activity {
            SessionActivity::Run if self.at_rest && !self.session.worker => SessionActivity::Idle,
            activity => activity,
        }
    }

    pub fn is_working(&self) -> bool {
        self.activity() == SessionActivity::Run
    }
}

pub trait AppControl: Send + Sync {
    /// Le code dei workspace non archiviati, nell'ordine della sidebar.
    fn boards(&self) -> Vec<WorkspaceBoard>;
    /// La coda del workspace com'e' adesso; `None` se non c'e' piu' o e' archiviato.
    fn board(&self, workspace_id: &str) -> Option<WorkspaceBoard>;

    fn set_paused(&self, workspace_id: &str, paused: bool) -> Result<(), String>;
    fn decide_proposal(&self, workspace_id: &str, id: &str, accept: bool, standby: bool) -> Result<(), String>;
    fn answer(&self, question: &QuestionRef, text: &str) -> Result<(), AnswerError>;

    /// Le sessioni aperte con la chat dei workspace non archiviati, nell'ordine della sidebar.
    fn sessions(&self) -> Vec<RemoteSession>;
    /// Scrive all'agente come dalla chat dell'app. Restituisce l'attesa della risposta.
    fn send_to_session(&self, session: &OpenSession, text: &str) -> Result<TurnWatch, AfarError>;
    /// Interrompe il turno. `Ok(false)`: l'agente non lo permette.
    fn interrupt_session(&self, session: &OpenSession) -> Result<bool, String>;
}
