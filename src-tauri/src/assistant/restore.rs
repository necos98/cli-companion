//! Riportare fra gli attivi un workspace archiviato. La coda torna a poter lavorare, quindi l'utente legge cosa fara' e
//! conferma. E' la sola azione che riguarda gli archiviati: archiviare e rimuovere restano nelle Impostazioni.

use super::decisions::{request, Description, Refusal};
use super::port::AssistantPort;
use super::ui::AssistantUiAction;
use crate::board::{BoardView, TaskStatus};
use crate::control::fingerprint;

/// Per l'utente: non c'e' niente da ripristinare.
pub const ALREADY_ACTIVE: &str = "Il workspace è già attivo.";

pub fn describe(app: &dyn AssistantPort, workspace_id: &str) -> Result<Description, Refusal> {
    let archived = app.archived_boards().into_iter().find(|board| board.view.workspace_id == workspace_id);
    let Some(board) = archived else {
        return Err(match app.board(workspace_id) {
            Some(_) => Refusal::new(ALREADY_ACTIVE, "the workspace is already active"),
            None => Refusal::gone("Il workspace non c'è più."),
        });
    };
    let queued = queued(&board.view);
    let seen = fingerprint(&(&board.name, board.view.paused, &queued));
    let content = queue_forecast(board.view.paused, queued.len());
    Ok(Description { request: request("Ripristinare il workspace", board.name, None, Some(content)), seen })
}

/// Lo fa l'interfaccia, come dalle Impostazioni: cosi' l'elenco dei workspace si aggiorna insieme al salvataggio.
pub fn perform(app: &dyn AssistantPort, workspace_id: &str) -> Result<&'static str, Refusal> {
    let restore = AssistantUiAction::RestoreWorkspace { workspace_id: workspace_id.to_string() };
    app.ask_ui(restore).map_err(Refusal::by_interface)?;
    Ok("Workspace ripristinato.")
}

/// Gli id dei task in coda.
fn queued(view: &BoardView) -> Vec<&str> {
    view.tasks.iter().filter(|t| t.task.status() == TaskStatus::Queued).map(|t| t.task.id.as_str()).collect()
}

/// Cosa fara' la coda, in una frase che la voce dice per intero: il numero dei task e non i titoli, che possono
/// contenere percorsi. "Possono": fasce orarie e altri limiti decidono quando.
fn queue_forecast(paused: bool, queued: usize) -> String {
    match (paused, queued) {
        (true, _) => "La coda è in pausa e non riparte da sola.".to_string(),
        (false, 0) => "Nessun task in coda.".to_string(),
        (false, 1) => "Un task in coda può ripartire.".to_string(),
        (false, more) => format!("{more} task in coda possono ripartire."),
    }
}
