//! Scrivere a una sessione aperta: solo se puo' ricevere un testo. Con un dialogo aperto
//! o un turno in corso il testo finirebbe dove non deve, quindi non si scrive.

use super::port::{AppControl, RemoteSession};
use crate::chat::{AfarError, TurnWatch};

/// Perche' un messaggio non e' partito.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSent {
    Working,
    /// Un permesso o una domanda aspettano nel terminale, o in una card.
    Dialog,
    /// Il worker della sessione aspetta la risposta a una sua domanda.
    WorkerQuestion,
    /// La chat non c'e', non e' pronta o ha rifiutato.
    Refused,
}

/// La sessione puo' ricevere un testo adesso?
pub fn readiness<C: AppControl + ?Sized>(app: &C, session: &RemoteSession) -> Result<(), NotSent> {
    if worker_is_asking(app, session) {
        return Err(NotSent::WorkerQuestion);
    }
    if session.session.awaits_terminal {
        return Err(NotSent::Dialog);
    }
    if session.is_working() {
        return Err(NotSent::Working);
    }
    Ok(())
}

pub fn deliver<C: AppControl + ?Sized>(app: &C, session: &RemoteSession, text: &str) -> Result<TurnWatch, NotSent> {
    readiness(app, session)?;
    app.send_to_session(&session.session, text).map_err(|error| match error {
        AfarError::Dialog => NotSent::Dialog,
        AfarError::Busy => NotSent::Working,
        AfarError::Unavailable(reason) => {
            log::warn!("messaggio non consegnato alla sessione {}: {reason}", session.session.tab_id);
            NotSent::Refused
        }
    })
}

/// Il worker della sessione aspetta la risposta a una domanda: quella passa solo dalla
/// domanda, non da un messaggio.
fn worker_is_asking<C: AppControl + ?Sized>(app: &C, session: &RemoteSession) -> bool {
    let Some(board) = app.board(&session.workspace_id) else { return false };
    let tab_id = Some(session.session.tab_id.as_str());
    board.view.tasks.iter().any(|task| task.question.is_some() && task.task.session() == tab_id)
}
