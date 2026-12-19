//! Cio' che il collegamento chiede al resto dell'app. L'app vera e' `TauriControl`
//! (`app`), i test usano un finto.

use super::overview::WorkspaceOverview;
use super::status::TelegramStatus;
use crate::board::{TaskAction, TaskRef};
use crate::chat::RemoteDecision;
use crate::control::AppControl;

/// Da dove viene una richiesta di permesso, come lo legge l'utente.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    pub workspace: String,
    pub agent: String,
}

/// Oltre a comandare code e sessioni (`AppControl`), cio' che serve solo al collegamento.
pub trait AppPort: AppControl {
    /// I workspace non archiviati con la loro coda, nell'ordine della sidebar.
    fn overview(&self) -> Vec<WorkspaceOverview>;
    /// Lo stato del collegamento e' cambiato: l'interfaccia va aggiornata.
    fn publish(&self, status: &TelegramStatus);

    /// Esegue `job` su un altro thread: puo' bloccare.
    fn run(&self, job: Box<dyn FnOnce() + Send>);

    // Le decisioni: le stesse funzioni dell'interfaccia, con le stesse validazioni.
    fn act_on_task(&self, task: &TaskRef, action: TaskAction) -> Result<(), String>;
    fn decide_settings(&self, workspace_id: &str, id: &str, accept: bool) -> Result<(), String>;

    /// Workspace e agente del tab.
    fn origin(&self, tab_id: &str, agent_id: &str) -> Origin;
    /// Risponde al permesso trattenuto `id`. `false`: era gia' deciso, rilasciato o scaduto.
    fn decide_permission(&self, tab_id: &str, id: &str, decision: RemoteDecision) -> bool;
    /// Da Telegram non si decidono piu' permessi: quelli che aspettavano solo qui passano al terminale.
    fn release_permissions(&self);
}
