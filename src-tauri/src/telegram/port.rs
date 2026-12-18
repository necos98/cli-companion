//! Cio' che il collegamento chiede al resto dell'app. L'app vera e' `app::TauriApp`,
//! i test usano un finto.

use super::overview::WorkspaceOverview;
use super::status::TelegramStatus;
use crate::automation::{AnswerError, QuestionRef};
use crate::board::{BoardView, TaskAction, TaskRef};
use crate::chat::RemoteDecision;

/// La coda di un workspace col suo nome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBoard {
    pub name: String,
    pub view: BoardView,
}

/// Da dove viene una richiesta di permesso, come lo legge l'utente.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    pub workspace: String,
    pub agent: String,
}

pub trait AppPort: Send + Sync {
    /// I workspace non archiviati con la loro coda, nell'ordine della sidebar.
    fn overview(&self) -> Vec<WorkspaceOverview>;
    /// Lo stato del collegamento e' cambiato: l'interfaccia va aggiornata.
    fn publish(&self, status: &TelegramStatus);

    /// Le code dei workspace non archiviati, nell'ordine della sidebar.
    fn boards(&self) -> Vec<WorkspaceBoard>;
    /// La coda del workspace com'e' adesso; `None` se non c'e' piu' o e' archiviato.
    fn board(&self, workspace_id: &str) -> Option<WorkspaceBoard>;
    /// Esegue `job` su un altro thread: puo' bloccare.
    fn run(&self, job: Box<dyn FnOnce() + Send>);

    // Le decisioni: le stesse funzioni dell'interfaccia, con le stesse validazioni.
    fn set_paused(&self, workspace_id: &str, paused: bool) -> Result<(), String>;
    fn act_on_task(&self, task: &TaskRef, action: TaskAction) -> Result<(), String>;
    fn decide_proposal(&self, workspace_id: &str, id: &str, accept: bool, standby: bool) -> Result<(), String>;
    fn decide_settings(&self, workspace_id: &str, id: &str, accept: bool) -> Result<(), String>;
    fn answer(&self, question: &QuestionRef, text: &str) -> Result<(), AnswerError>;

    /// Workspace e agente del tab.
    fn origin(&self, tab_id: &str, agent_id: &str) -> Origin;
    /// Risponde al permesso trattenuto `id`. `false`: era gia' deciso, rilasciato o scaduto.
    fn decide_permission(&self, tab_id: &str, id: &str, decision: RemoteDecision) -> bool;
    /// Da Telegram non si decidono piu' permessi: quelli che aspettavano solo qui passano al terminale.
    fn release_permissions(&self);
}
