//! Cosa si fa con una sessione aperta: sceglierla, scriverle, interromperla. Prima si
//! rilegge com'e' adesso; se non puo' ricevere un testo non si scrive, e lo si dice.

use super::log::{ActionKind, ActionOutcome};
use super::perform::Performed;
use super::session_texts::{self as texts, SessionLabel};
use super::sessions::{Sent, SessionStep};
use crate::control::{deliver, find_session};
use crate::telegram::port::AppPort;

fn gone(tab_id: &str, text: Option<&str>) -> Performed {
    let step = SessionStep::Gone { tab_id: tab_id.to_string() };
    Performed { session: Some(step), ..Performed::reply(texts::gone(text)) }
}

pub fn choose(app: &dyn AppPort, tab_id: &str) -> Performed {
    let Some(session) = find_session(app, tab_id) else {
        return Performed { session: Some(SessionStep::ChoiceFailed), ..Performed::reply(texts::gone(None)) };
    };
    let step = SessionStep::Chosen { tab_id: tab_id.to_string(), label: (&session).into() };
    Performed { session: Some(step), ..Performed::reply(texts::chosen(&session)) }
}

pub fn write(app: &dyn AppPort, tab_id: &str, text: &str) -> Performed {
    let kind = ActionKind::WriteToSession;
    let Some(session) = find_session(app, tab_id) else {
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

pub fn interrupt(app: &dyn AppPort, tab_id: &str) -> Performed {
    let kind = ActionKind::InterruptSession;
    let Some(session) = find_session(app, tab_id) else { return gone(tab_id, None) };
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
