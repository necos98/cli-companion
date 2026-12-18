//! Le decisioni dell'utente prese fuori dall'interfaccia (Telegram), e la risposta a un
//! worker, che l'interfaccia condivide. Passano dalle
//! stesse funzioni dei comandi Tauri (`commands`), con le stesse validazioni.
//! Bloccanti: possono lanciare git.

use super::answer::{answer_question, AnswerError, QuestionRef};
use super::*;
use crate::board::{Acceptance, TaskAction};
use tauri::Emitter;

/// L'utente ha risposto a un agente senza passare dalla finestra: il suo tab lavora.
const USER_REPLIED_EVENT: &str = "user-replied";

/// Mette in pausa o riprende la coda del workspace.
pub fn set_queue_paused(app: &AppHandle, ws_id: &str, paused: bool) -> Result<(), String> {
    boards::board_set(&app.state::<AutomationState>(), &TauriHost(app.clone()), ws_id, None, Some(paused)).map(drop)
}

pub fn act_on_task(app: &AppHandle, ws_id: &str, task_id: &str, action: TaskAction) -> Result<(), String> {
    boards::task_action(&app.state::<AutomationState>(), &TauriHost(app.clone()), ws_id, task_id, action).map(drop)
}

/// Accetta (tutti i task, anche in stand-by) o scarta una proposta di task.
pub fn decide_proposal(
    app: &AppHandle,
    ws_id: &str,
    proposal_id: &str,
    accept: bool,
    standby: bool,
) -> Result<(), String> {
    let how = Acceptance { task_ids: None, standby };
    let (st, host) = (app.state::<AutomationState>(), TauriHost(app.clone()));
    boards::proposal_decide_selected(&st, &host, ws_id, proposal_id, accept, how).map(drop)
}

pub fn decide_settings_proposal(app: &AppHandle, ws_id: &str, proposal_id: &str, accept: bool) -> Result<(), String> {
    let (st, host) = (app.state::<AutomationState>(), TauriHost(app.clone()));
    settings::settings_proposal_decide(&st, &host, ws_id, proposal_id, accept).map(drop)
}

/// Risponde alla domanda di un worker nel suo terminale (vedi `answer`).
pub fn answer_worker(app: &AppHandle, question: &QuestionRef, text: &str) -> Result<(), AnswerError> {
    let session = answer_question(&app.state::<AutomationState>(), &TauriHost(app.clone()), question, text)?;
    announce_reply(app, &session);
    Ok(())
}

/// Dice all'interfaccia che l'agente del tab ha avuto la risposta che aspettava.
pub fn announce_reply(app: &AppHandle, tab_id: &str) {
    if let Err(e) = app.emit(USER_REPLIED_EVENT, TabEvent { tab_id: tab_id.to_string() }) {
        log::error!("automazione: evento {USER_REPLIED_EVENT} non inviato: {e}");
    }
}
