//! Le domande dell'agente viste dall'app: l'hook che le porta e i comandi con cui il
//! frontend risponde. La logica e' nell'hub (`hub::asking`).

use super::commands::validate_tab;
use super::hub::ChatHub;
use super::limits::MAX_ID_BYTES;
use super::question::{QuestionReply, QuestionRequest};
use crate::ipc::{NotifyPayload, QUESTION_REPLY_TIMEOUT};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Attesa massima di una risposta dalla card: sotto l'attesa del client `--notify`,
/// cosi' allo scadere e' l'app a rilasciare la domanda e la card lo dice.
pub const QUESTION_WAIT: Duration = QUESTION_REPLY_TIMEOUT.saturating_sub(RELEASE_MARGIN);
const RELEASE_MARGIN: Duration = Duration::from_secs(10);

fn validate_card(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_ID_BYTES {
        return Err("id della domanda non valido".to_string());
    }
    Ok(())
}

/// Una domanda ammessa di un tab: la chat in vista la mostra come card e si aspetta la
/// risposta dell'utente (vedi `ChatHub::ask_question`). `None` = la chiede il terminale,
/// come quando l'integrazione non ha saputo leggerla (`request` assente). Blocca: la
/// chiama il thread della connessione dell'hook.
pub fn on_question_request(
    app: &AppHandle,
    payload: &NotifyPayload,
    request: Option<&QuestionRequest>,
    abandoned: &dyn Fn() -> bool,
) -> Option<QuestionReply> {
    let tab_id = payload.tab_id.as_deref()?;
    let hub = app.state::<ChatHub>();
    // Vale anche se non si risponde da qui: fra poco l'agente apre il suo dialogo.
    hub.settle_writes(tab_id);
    let reply = hub.ask_question(tab_id, &payload.agent, request?, QUESTION_WAIT, abandoned)?;
    // Un hook che non aspetta piu' non consegna la risposta: il dialogo resta nel terminale.
    if !abandoned() {
        hub.dialog_answered(tab_id, payload.call.as_ref());
    }
    Some(reply)
}

/// Risponde a una domanda della chat.
#[tauri::command]
pub async fn chat_reply_question(
    app: AppHandle,
    tab_id: String,
    question_id: String,
    reply: QuestionReply,
) -> Result<(), String> {
    validate_tab(&tab_id)?;
    validate_card(&question_id)?;
    crate::blocking(move || app.state::<ChatHub>().reply_question(&tab_id, &question_id, reply)).await
}

/// Lascia una domanda della chat al dialogo dell'agente nel terminale.
#[tauri::command]
pub async fn chat_question_to_terminal(app: AppHandle, tab_id: String, question_id: String) -> Result<(), String> {
    validate_tab(&tab_id)?;
    validate_card(&question_id)?;
    crate::blocking(move || app.state::<ChatHub>().question_to_terminal(&tab_id, &question_id)).await
}
