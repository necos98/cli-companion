//! Cosa si fa con una sessione aperta: sceglierla, scriverle, interromperla. Prima si
//! rilegge com'e' adesso; se non puo' ricevere un testo non si scrive, e lo si dice.

use super::log::{ActionKind, ActionOutcome};
use super::perform::Performed;
use super::session_texts::{self as texts, NotSent, SessionLabel};
use super::sessions::{Sent, SessionStep};
use crate::chat::{AfarError, TurnWatch};
use crate::telegram::port::{AppPort, RemoteSession};

fn find(app: &dyn AppPort, tab_id: &str) -> Option<RemoteSession> {
    app.sessions().into_iter().find(|entry| entry.session.tab_id == tab_id)
}

fn gone(tab_id: &str, text: Option<&str>) -> Performed {
    let step = SessionStep::Gone { tab_id: tab_id.to_string() };
    Performed { session: Some(step), ..Performed::reply(texts::gone(text)) }
}

pub fn choose(app: &dyn AppPort, tab_id: &str) -> Performed {
    let Some(session) = find(app, tab_id) else {
        return Performed { session: Some(SessionStep::ChoiceFailed), ..Performed::reply(texts::gone(None)) };
    };
    let step = SessionStep::Chosen { tab_id: tab_id.to_string(), label: (&session).into() };
    Performed { session: Some(step), ..Performed::reply(texts::chosen(&session)) }
}

pub fn write(app: &dyn AppPort, tab_id: &str, text: &str) -> Performed {
    let kind = ActionKind::WriteToSession;
    let Some(session) = find(app, tab_id) else {
        return Performed { record: Some((kind, ActionOutcome::Outdated)), ..gone(tab_id, Some(text)) };
    };
    let label = SessionLabel::from(&session);
    match deliver(app, &session, text) {
        Ok(watch) => {
            let done = Performed::recorded(kind, ActionOutcome::Done, texts::sent(&label));
            let step = SessionStep::Sent(Sent { tab_id: tab_id.to_string(), label, watch });
            Performed { session: Some(step), ..done }
        }
        Err(why) => Performed::recorded(kind, ActionOutcome::Refused, texts::not_sent(&label, why, text)),
    }
}

fn deliver(app: &dyn AppPort, session: &RemoteSession, text: &str) -> Result<TurnWatch, NotSent> {
    if worker_is_asking(app, session) {
        return Err(NotSent::WorkerQuestion);
    }
    if session.session.awaits_terminal {
        return Err(NotSent::Dialog);
    }
    if session.is_working() {
        return Err(NotSent::Working);
    }
    app.send_to_session(&session.session, text).map_err(|error| match error {
        AfarError::Dialog => NotSent::Dialog,
        AfarError::Busy => NotSent::Working,
        AfarError::Unavailable(reason) => {
            log::warn!("telegram: messaggio non consegnato alla sessione {}: {reason}", session.session.tab_id);
            NotSent::Refused
        }
    })
}

/// Il worker della sessione aspetta la risposta a una domanda: quella passa solo dai
/// pulsanti della domanda.
fn worker_is_asking(app: &dyn AppPort, session: &RemoteSession) -> bool {
    let Some(board) = app.board(&session.workspace_id) else { return false };
    let tab_id = Some(session.session.tab_id.as_str());
    board.view.tasks.iter().any(|task| task.question.is_some() && task.task.session() == tab_id)
}

pub fn interrupt(app: &dyn AppPort, tab_id: &str) -> Performed {
    let kind = ActionKind::InterruptSession;
    let Some(session) = find(app, tab_id) else { return gone(tab_id, None) };
    let label = SessionLabel::from(&session);
    if !session.is_working() && !session.session.awaits_terminal {
        return Performed::recorded(kind, ActionOutcome::Outdated, texts::not_working(&label));
    }
    match app.interrupt_session(&session.session) {
        Ok(true) => Performed::recorded(kind, ActionOutcome::Done, texts::interrupting(&label)),
        Ok(false) => Performed::recorded(kind, ActionOutcome::Refused, texts::cannot_interrupt(&label)),
        Err(error) => {
            log::warn!("telegram: sessione {tab_id} non interrotta: {error}");
            Performed::recorded(kind, ActionOutcome::Refused, texts::interrupt_refused(&label))
        }
    }
}
