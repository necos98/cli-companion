//! La risposta a una domanda mandata da fuori dal terminale (interfaccia, Telegram). Per il worker
//! e' il messaggio successivo dell'utente: il testo si incolla nel suo terminale e,
//! dopo una pausa, parte l'invio, che chiude la domanda come un Invio dell'utente.
//!
//! Ogni scrittura avviene sotto il lock del registro, subito dopo aver ricontrollato
//! che il worker aspetti proprio quella risposta. L'hook di un permesso passa dallo
//! stesso lock prima che l'agente mostri il suo dialogo: il testo e l'invio non
//! possono quindi finire in un dialogo e approvarlo.

use super::*;
use crate::pty::keys::{paste, sanitize, SUBMIT_DELAY};

/// Caratteri di una risposta, al massimo.
const ANSWER_MAX: usize = 8_000;

/// Una domanda precisa di un worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionRef {
    pub workspace_id: String,
    pub task_id: String,
    pub question_id: String,
}

/// Perche' una risposta non e' stata consegnata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerError {
    /// Niente da scrivere dopo la ripulitura.
    Empty,
    TooLong,
    /// Gia' risposta, o il task non e' piu' in corso.
    Closed,
    /// La domanda e' aperta ma il worker non la sta aspettando: finisce il turno o
    /// chiede un permesso.
    NotWaiting,
    /// Un'altra risposta alla stessa domanda e' in consegna.
    InProgress,
    /// Il testo e' nel terminale ma non e' stato inviato: intanto qualcosa e' cambiato.
    NotSubmitted,
    /// Il terminale non accetta input.
    Terminal(String),
}

impl AnswerError {
    /// Cosa legge l'utente nell'interfaccia.
    pub fn message(&self) -> &'static str {
        match self {
            Self::Empty => "La risposta è vuota",
            Self::TooLong => "La risposta è troppo lunga",
            Self::Closed => "La domanda non è più aperta: ha già avuto una risposta o il task è finito",
            Self::NotWaiting => {
                "Il worker non aspetta ancora questa risposta: sta finendo il turno o chiede un permesso. Riprova fra poco"
            }
            Self::InProgress => "Un'altra risposta è già in consegna",
            Self::NotSubmitted => {
                "Risposta non inviata: intanto il worker ha chiesto altro. Il testo può essere rimasto nel suo terminale"
            }
            Self::Terminal(_) => "Il terminale del worker non accetta la risposta",
        }
    }
}

/// Consegna `text` come risposta alla domanda, se e' ancora aperta e il worker la
/// aspetta. Blocca per `SUBMIT_DELAY`, senza lock in mano.
pub(super) fn answer_question<H: Host>(
    st: &AutomationState,
    host: &H,
    question: &QuestionRef,
    text: &str,
) -> Result<String, AnswerError> {
    let clean = sanitize(text);
    if clean.is_empty() {
        return Err(AnswerError::Empty);
    }
    if clean.chars().count() > ANSWER_MAX {
        return Err(AnswerError::TooLong);
    }
    let keys = paste(&clean);
    let session = st.run(host, |r| r.paste_answer(question, |tab| host.write_to_tab(tab, &keys.text)))?;
    host.pause(SUBMIT_DELAY);
    st.run(host, |r| r.submit_answer(question, &session, now_millis(), |tab| host.write_to_tab(tab, &keys.submit)))?;
    Ok(session)
}

impl Registry {
    /// Il worker che aspetta la risposta a `question`.
    fn awaiting_worker(&mut self, question: &QuestionRef) -> Result<&mut Worker, AnswerError> {
        let task = self.boards.get(&question.workspace_id).and_then(|b| b.task(&question.task_id));
        let session = task
            .filter(|t| t.pending_question().is_some_and(|q| q.id == question.question_id))
            .and_then(|t| t.session())
            .ok_or(AnswerError::Closed)?
            .to_string();
        if self.worker_activity(&session) != Some(WorkerActivity::AwaitingAnswer) {
            return Err(AnswerError::NotWaiting);
        }
        self.live_worker(&session).map_err(|_| AnswerError::Closed)
    }

    /// Incolla la risposta nel terminale del worker e ne prenota l'invio.
    fn paste_answer(
        &mut self,
        question: &QuestionRef,
        write: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<String, AnswerError> {
        let worker = self.awaiting_worker(question)?;
        if worker.answering {
            return Err(AnswerError::InProgress);
        }
        write(&worker.session).map_err(AnswerError::Terminal)?;
        worker.answering = true;
        Ok(worker.session.clone())
    }

    /// Invia la risposta incollata: da qui la domanda e' chiusa e il worker riprende.
    fn submit_answer(
        &mut self,
        question: &QuestionRef,
        session: &str,
        now: i64,
        write: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<(), AnswerError> {
        if let Some(worker) = self.workers.get_mut(session) {
            worker.answering = false;
        }
        let same = self.awaiting_worker(question).is_ok_and(|worker| worker.session == session);
        if !same {
            return Err(AnswerError::NotSubmitted);
        }
        write(session).map_err(|_| AnswerError::NotSubmitted)?;
        self.user_input(session, now);
        Ok(())
    }
}
