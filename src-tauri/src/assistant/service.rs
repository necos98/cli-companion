//! La conversazione: domande, risposte che arrivano a pezzi, interruzioni. Il lock dello
//! stato copre solo decisioni e righe messe in coda: processi e strumenti girano fuori.
//! Ordine dei lock: stato, poi conversazione (`journal`).

use super::events::{AssistantOrigin, AssistantPhase, AssistantProblem, AssistantView};
use super::journal::Journal;
use super::port::{Agent, AssistantPort};
use super::state::{Question, State};
use super::{lock, names, problems, prompt};
use crate::agents::{AssistantSignal, AssistantToolSpec};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// Caratteri di una domanda.
pub const QUESTION_MAX: usize = 4_000;
/// Quanto puo' durare una risposta, strumenti compresi.
const TURN_LIMIT: Duration = Duration::from_secs(5 * 60);
/// Quanto si aspetta che l'agente smetta da solo dopo "Interrompi".
const STOP_GRACE: Duration = Duration::from_secs(3);
/// Dopo quanto si chiude una sessione che nessuno usa.
const IDLE_LIMIT: Duration = Duration::from_secs(15 * 60);

pub(super) const CLOSING: &str = "L'app si sta chiudendo.";
pub(super) const NOT_ENABLED: &str = "L'assistente non è attivo.";
const BUSY: &str = "Aspetta la risposta, o interrompila.";

pub struct AssistantService {
    pub(super) me: Weak<Self>,
    pub(super) app: Arc<dyn AssistantPort>,
    pub(super) journal: Journal,
    pub(super) state: Mutex<State>,
    /// Gli strumenti ammessi, come li legge il modello.
    pub(super) tools: Vec<AssistantToolSpec>,
}

/// Una sessione decisa ma non ancora partita.
#[derive(Clone, Copy)]
pub(super) struct Start {
    pub generation: u64,
    pub agent: Agent,
}

impl AssistantService {
    pub fn new(app: Arc<dyn AssistantPort>, tools: Vec<AssistantToolSpec>) -> Arc<Self> {
        Arc::new_cyclic(|me| {
            let publisher = app.clone();
            let journal = Journal::new(Box::new(move |event| publisher.publish(event)));
            Self { me: me.clone(), app, journal, state: Mutex::default(), tools }
        })
    }

    pub fn view(&self) -> AssistantView {
        let (seq, phase, items) = self.journal.snapshot();
        let agent = self.app.agent().map(|agent| agent.name.to_string());
        AssistantView { seq, enabled: self.app.is_enabled(), agent, phase, items }
    }

    /// Accende o spegne l'uso. Da spento non resta ne' la sessione ne' la conversazione.
    pub fn enable(&self, enabled: bool) -> Result<(), String> {
        self.app.save_enabled(enabled)?;
        self.start_over(enabled);
        Ok(())
    }

    /// "Nuova conversazione".
    pub fn renew(&self) {
        self.start_over(self.app.is_enabled());
    }

    fn start_over(&self, enabled: bool) {
        let old = {
            let state = &mut *lock(&self.state);
            state.forget();
            self.journal.reset(enabled);
            state.take_session()
        };
        if let Some(session) = old {
            session.close();
        }
        self.warm();
    }

    /// Prepara la sessione prima della domanda, cosi' la risposta arriva in fretta.
    pub fn warm(&self) {
        if !self.app.is_enabled() {
            return;
        }
        self.retire_other_agent();
        let start = {
            let state = &mut *lock(&self.state);
            // Dopo un problema si riparte solo con "Riprova" o con una domanda.
            if state.closed || state.session.is_some() || self.journal.ends_with_problem() {
                return;
            }
            let Some(agent) = self.app.agent() else { return };
            self.journal.phase(AssistantPhase::Starting);
            Start { generation: state.open_session(agent), agent }
        };
        self.launch(start);
    }

    pub fn ask(&self, text: &str, origin: AssistantOrigin) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Scrivi una domanda.".to_string());
        }
        if text.chars().count() > QUESTION_MAX {
            return Err(format!("La domanda è troppo lunga (massimo {QUESTION_MAX} caratteri)."));
        }
        // Solo una trascrizione sbaglia i nomi: chi scrive li scrive come vuole.
        let spoken = origin == AssistantOrigin::Spoken;
        let (heard, heard_archived) = if spoken {
            // Cercati a parte: gli archiviati non tolgono posto agli attivi.
            (names::heard(text, &self.app.boards()), names::heard(text, &self.app.archived_boards()))
        } else {
            Default::default()
        };
        let question = Question { text: text.to_string(), origin, heard, heard_archived };
        self.put(|state| {
            self.journal.user(text);
            state.open_turn(question)
        })
    }

    /// Rifa' la domanda rimasta senza risposta o, se non ce n'e', riapre la sessione.
    pub fn retry(&self) -> Result<(), String> {
        let Some(question) = lock(&self.state).unanswered.clone() else {
            self.journal.drop_last_problem();
            self.warm();
            return Ok(());
        };
        self.put(|state| {
            self.journal.drop_last_problem();
            state.open_turn(question)
        })
    }

    fn put(&self, open: impl FnOnce(&mut State) -> u64) -> Result<(), String> {
        if !self.app.is_enabled() {
            return Err(NOT_ENABLED.to_string());
        }
        self.retire_other_agent();
        let (turn, start) = {
            let state = &mut *lock(&self.state);
            if state.closed {
                return Err(CLOSING.to_string());
            }
            if state.turn.is_some() {
                return Err(BUSY.to_string());
            }
            let turn = open(state);
            self.journal.phase(AssistantPhase::Thinking);
            if state.session.is_some() {
                self.put_to_session(state);
                (turn, None)
            } else if let Some(agent) = self.app.agent() {
                (turn, Some(Start { generation: state.open_session(agent), agent }))
            } else {
                let problem = AssistantProblem::Unsupported;
                self.give_up(state, problem, problems::explain(problem, ""));
                return Ok(());
            }
        };
        self.later(TURN_LIMIT, move |service| service.overdue(turn));
        if let Some(start) = start {
            self.launch(start);
        }
        Ok(())
    }

    /// Manda la domanda in attesa, se la sessione e' pronta.
    fn put_to_session(&self, state: &mut State) {
        if !state.session.as_ref().is_some_and(|session| session.ready) {
            return;
        }
        let notes = state.take_notes();
        let (Some(session), Some(turn)) = (&mut state.session, &mut state.turn) else { return };
        let Some(dialogue) = &mut session.dialogue else { return };
        let earlier = if session.fresh { self.journal.exchanges() } else { Vec::new() };
        let question = prompt::question(&turn.question, &earlier, &notes);
        session.fresh = false;
        turn.sent = true;
        let line = dialogue.question(&question);
        session.send(line);
    }

    pub(super) fn on_signal(&self, generation: u64, signal: AssistantSignal) {
        let state = &mut *lock(&self.state);
        let Some(session) = state.session_of(generation) else { return };
        match signal {
            AssistantSignal::Send(line) => session.send(line),
            AssistantSignal::Ready => {
                session.ready = true;
                if state.turn.is_some() {
                    self.put_to_session(state);
                } else {
                    self.rest(state);
                }
            }
            AssistantSignal::ToolsVerified => session.verified = true,
            AssistantSignal::TextStarted => self.end_answer(state),
            AssistantSignal::Text(delta) => {
                let Some(turn) = state.turn.as_mut().filter(|turn| turn.sent && !turn.stopping) else { return };
                let answer = turn.answer.get_or_insert_with(|| self.journal.start_answer());
                self.journal.write(answer, &delta);
            }
            AssistantSignal::TurnEnded { failed } => {
                let problem = AssistantProblem::ServiceUnavailable;
                let text = problems::explain(problem, session.agent.name);
                if failed {
                    self.give_up(state, problem, text);
                }
                self.end_answer(state);
                state.turn = None;
                self.rest(state);
            }
            // Li gestisce chi legge la riga (`hear`), fuori dal lock.
            AssistantSignal::Trouble(_) | AssistantSignal::ToolCalled(_) => {}
        }
    }

    /// Nessuna risposta in corso: la sessione resta pronta per un po'.
    fn rest(&self, state: &mut State) {
        self.journal.phase(AssistantPhase::Idle);
        state.uses += 1;
        let uses = state.uses;
        self.later(IDLE_LIMIT, move |service| service.close_if_unused(uses));
    }

    fn end_answer(&self, state: &mut State) {
        if let Some(answer) = state.turn.as_mut().and_then(|turn| turn.answer.take()) {
            self.journal.end_answer(&answer);
        }
    }

    /// "Interrompi": la risposta smette subito di crescere; la sessione resta, se l'agente
    /// smette in tempo.
    pub fn interrupt(&self) {
        let turn = {
            let state = &mut *lock(&self.state);
            self.end_answer(state);
            let (Some(turn), Some(session)) = (&mut state.turn, &mut state.session) else { return };
            if turn.stopping {
                return;
            }
            self.journal.interrupted();
            if !turn.sent {
                state.turn = None;
                return self.journal.phase(AssistantPhase::Starting);
            }
            turn.stopping = true;
            self.journal.phase(AssistantPhase::Stopping);
            if let Some(line) = session.dialogue.as_mut().and_then(|dialogue| dialogue.interrupt()) {
                session.send(line);
            }
            turn.id
        };
        self.later(STOP_GRACE, move |service| service.overdue(turn));
    }

    /// La risposta `turn` non e' finita in tempo.
    fn overdue(&self, turn: u64) {
        let late = {
            let state = lock(&self.state);
            state.turn.as_ref().is_some_and(|current| current.id == turn).then_some(state.generation)
        };
        if let Some(generation) = late {
            self.stop(generation);
        }
    }

    /// La domanda in corso, se c'e', resta senza risposta: lo si dice, e "Riprova" la rifa'.
    pub(super) fn give_up(&self, state: &mut State, problem: AssistantProblem, text: String) {
        self.end_answer(state);
        let turn = state.turn.take();
        // Chi ha interrotto sa gia' perche' la risposta e' finita.
        if !turn.as_ref().is_some_and(|turn| turn.stopping) {
            self.journal.problem(problem, text);
            state.unanswered = turn.map(|turn| turn.question);
        }
        self.journal.phase(AssistantPhase::Idle);
    }

    pub(super) fn later(&self, delay: Duration, job: impl FnOnce(&Self) + Send + 'static) {
        let me = self.me.clone();
        let run = move || {
            if let Some(service) = me.upgrade() {
                job(&service);
            }
        };
        self.app.defer(delay, Box::new(run));
    }
}
