//! Cio' che si decide da Telegram: domande, permessi, proposte, task e code. Il banco
//! (`ActionDesk`) consegna i messaggi con i pulsanti, riconosce il pulsante toccato ed
//! esegue l'azione fuori dal thread che ascolta, salvo quelle che cambiano a chi va il
//! prossimo testo.
//!
//! - `action`: cosa puo' fare un pulsante; `refs`: i riferimenti opachi; `spent`: i
//!   pulsanti che non valgono piu';
//! - `offers`: quali scelte si offrono; `texts`: i testi; `permissions`: i permessi;
//! - `sessions`, `session_actions`, `session_texts`: la chat con una sessione aperta;
//! - `perform`: l'esecuzione, dopo aver riletto lo stato; `lanes`: le consegne a una
//!   sessione, una alla volta; `log`: il registro locale.

mod action;
mod lanes;
pub(super) mod log;
mod offers;
mod perform;
mod permissions;
mod refs;
mod session_actions;
mod session_texts;
mod sessions;
mod spent;
mod texts;

use self::log::{ActionLog, LogEntry};
use super::alerts::About;
use super::message::Message;
use super::outbox::{Outbox, Outgoing};
use super::port::AppPort;
use super::updates::ButtonTap;
use crate::automation::QuestionRef;
use crate::chat::{HeldOutcome, HeldPermission};
use action::{Action, Redirect};
use lanes::{Job, Lanes};
pub use offers::Draft;
use perform::{perform, AnswerNext, Performed};
use permissions::Announced;
use refs::RefBook;
pub use session_texts::{chat_off, only_text};
use sessions::SessionChat;
#[cfg(test)]
pub use spent::{ANSWER_BUTTON_GONE, BUTTON_GONE, SESSION_BUTTON_GONE};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// L'ora corrente (ms), condivisa con chi esegue le azioni.
pub type SharedClock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Quanto vale la scelta di scrivere una risposta.
const ANSWER_WINDOW_MS: i64 = 10 * 60 * 1000;

/// La domanda a cui risponde il prossimo testo dell'utente.
struct AnswerWindow {
    question: QuestionRef,
    /// La domanda era gia' chiusa quando l'utente ha scelto di rispondere, e gli e' stato detto.
    closed: bool,
    expires_at: i64,
}

impl AnswerWindow {
    /// L'utente sa che da qui non si risponde piu'.
    fn known_useless(&self, now: i64) -> bool {
        self.closed || now >= self.expires_at
    }
}

#[derive(Default)]
struct State {
    refs: RefBook,
    answering: Option<AnswerWindow>,
    /// Il riferimento dell'ultimo "Scrivi la risposta" usato.
    answer_button: Option<String>,
    /// I permessi annunciati, per id della richiesta.
    permissions: HashMap<String, Announced>,
    chat: SessionChat,
    /// La coda d'invio della sessione in corso.
    outbox: Option<Arc<Outbox>>,
}

impl State {
    fn post(&self, outgoing: Outgoing) {
        if let Some(outbox) = &self.outbox {
            outbox.post(outgoing);
        }
    }

    /// Il prossimo testo non va a nessuno, finche' l'utente non sceglie di nuovo.
    fn redirect_to_nobody(&mut self) {
        self.chat.forget_choice();
        self.answering = None;
    }
}

pub struct ActionDesk {
    app: Arc<dyn AppPort>,
    clock: SharedClock,
    log: ActionLog,
    lanes: Lanes,
    /// Mai preso mentre si chiama l'app: gli avvisi arrivano qui sotto i suoi lock.
    state: Mutex<State>,
}

impl ActionDesk {
    pub fn new(app: Arc<dyn AppPort>, clock: SharedClock, dir: PathBuf) -> Self {
        Self { app, clock, log: ActionLog::load(dir), lanes: Lanes::default(), state: Mutex::default() }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Da qui in poi i messaggi escono da `outbox`.
    pub fn attach(&self, outbox: Arc<Outbox>) {
        self.state().outbox = Some(outbox);
    }

    /// L'account o il bot sono cambiati: nessun pulsante gia' mandato vale piu'.
    pub fn reset(&self) {
        let mut state = self.state();
        state.chat.end();
        let (outbox, chat) = (state.outbox.take(), std::mem::take(&mut state.chat));
        *state = State { outbox, chat, ..State::default() };
    }

    // --- invio ---

    /// Manda `draft` nella chat, con i suoi pulsanti.
    pub fn send(&self, chat_id: i64, draft: Draft) {
        self.deliver(Outgoing::new(chat_id, draft.message.clone()), draft);
    }

    fn deliver(&self, outgoing: Outgoing, draft: Draft) {
        let mut state = self.state();
        let outgoing = self.with_buttons(&mut state, outgoing, draft);
        state.post(outgoing);
    }

    /// Senza numeri casuali il messaggio parte lo stesso, senza pulsanti.
    fn with_buttons(&self, state: &mut State, outgoing: Outgoing, draft: Draft) -> Outgoing {
        if draft.rows.is_empty() {
            return outgoing;
        }
        let expires_at = (self.clock)().saturating_add(draft.ttl_ms);
        match state.refs.issue(draft.rows, draft.exclusive, expires_at) {
            Ok(keyboard) => outgoing.with_keyboard(keyboard),
            Err(error) => {
                ::log::error!("telegram: messaggio senza pulsanti: {error}");
                outgoing
            }
        }
    }

    /// L'avviso di una novita' con le scelte che la riguardano.
    pub fn send_alert(&self, chat_id: i64, message: Message, workspace_id: &str, about: &About) {
        if let About::Question(task) = about {
            self.question_shown(offers::question_ref(workspace_id, task));
        }
        let draft = match about {
            About::Question(task) => offers::question(message, workspace_id, task),
            About::Failure(task) => offers::failed_task(message, workspace_id, task),
            About::Proposal(proposal) => offers::proposal_notice(message, workspace_id, proposal),
            About::Settings(proposal) => offers::settings_notice(message, workspace_id, proposal),
            About::Nothing => message.into(),
        };
        self.send(chat_id, draft);
    }

    /// Da qui in poi un testo potrebbe rispondere a questa domanda.
    fn question_shown(&self, question: Option<QuestionRef>) {
        if let Some(question) = question {
            self.state().chat.question_shown(question);
        }
    }

    /// La coda (`message`) con i pulsanti per gestirla.
    pub fn queue(&self, message: Message) -> Draft {
        offers::queue(message, &self.app.boards())
    }

    /// Le domande e le proposte che aspettano una decisione, una per messaggio.
    pub fn waiting(&self) -> Vec<Draft> {
        let boards = self.app.boards();
        self.question_shown(offers::last_question(&boards));
        let waiting = offers::waiting(&boards);
        if waiting.is_empty() {
            vec![texts::nothing_waiting().into()]
        } else {
            waiting
        }
    }

    // --- pulsanti e risposte ---

    /// L'utente collegato ha toccato un pulsante. Restituisce cosa dirgli subito, se il
    /// pulsante non porta a nulla; l'azione risponde nella chat, di solito piu' tardi.
    pub fn tapped(self: &Arc<Self>, tap: &ButtonTap) -> Option<&'static str> {
        let now = (self.clock)();
        let taken = {
            let mut state = self.state();
            let Some(taken) = state.refs.take(&tap.data, now) else { return Some(state.spent_button(&tap.data)) };
            if taken.action.redirects_texts() == Some(Redirect::Worker) {
                state.answer_button = Some(tap.data.clone());
            }
            taken
        };
        let replaces = taken.exclusive.then_some(tap.message_id);
        self.execute(tap.chat_id, replaces, taken.action);
        None
    }

    /// Un testo dell'utente collegato. `false`: non stava rispondendo a nessuna domanda.
    pub fn text(self: &Arc<Self>, chat_id: i64, text: &str) -> bool {
        let Some(window) = self.state().answering.take() else { return false };
        if (self.clock)() < window.expires_at {
            self.execute(chat_id, None, Action::Answer { question: window.question, text: text.to_string() });
        } else {
            self.send(chat_id, texts::answer_window_closed().into());
        }
        true
    }

    /// Esegue `action`. L'esito prende il posto del messaggio `replaces`, o ne diventa uno
    /// nuovo.
    fn execute(self: &Arc<Self>, chat_id: i64, replaces: Option<i64>, action: Action) {
        let generation = {
            let mut guard = self.state();
            let state = &mut *guard;
            sessions::settle_doubt(&mut state.chat, &mut state.answering, &action);
            state.chat.generation()
        };
        if action.redirects_texts().is_some() {
            // Subito: il prossimo testo puo' essere gia' arrivato.
            return self.carry_out(chat_id, replaces, generation, action);
        }
        let lane = action.delivers_to().map(str::to_string);
        let desk = self.clone();
        let job: Job = Box::new(move || desk.carry_out(chat_id, replaces, generation, action));
        match lane {
            Some(tab_id) => self.run_in_lane(tab_id, job),
            None => self.app.run(job),
        }
    }

    /// Esegue `job` altrove, dopo cio' che era gia' diretto alla stessa sessione.
    fn run_in_lane(self: &Arc<Self>, tab_id: String, job: Job) {
        if self.lanes.join(&tab_id, job) {
            let desk = self.clone();
            self.app.run(Box::new(move || desk.lanes.work(&tab_id)));
        }
    }

    /// Puo' durare quanto git o quanto una sessione che non e' ancora pronta.
    fn carry_out(self: &Arc<Self>, chat_id: i64, replaces: Option<i64>, generation: u64, action: Action) {
        // La chat con le sessioni puo' essere stata spenta mentre l'azione aspettava il suo turno.
        let withdrawn = action.is_session_chat() && self.state().chat.generation() != generation;
        let performed = if withdrawn { Performed::reply(chat_off()) } else { perform(&*self.app, action) };
        self.conclude(chat_id, replaces, generation, performed);
    }

    fn conclude(self: &Arc<Self>, chat_id: i64, replaces: Option<i64>, generation: u64, performed: Performed) {
        let now = (self.clock)();
        if let Some((action, outcome)) = performed.record {
            self.log.add(LogEntry { at: now, action, outcome });
        }
        if let Some(AnswerNext { question, closed }) = performed.answer_next {
            let expires_at = now.saturating_add(ANSWER_WINDOW_MS);
            self.state().answering = Some(AnswerWindow { question, closed, expires_at });
        }
        let sent = performed.session.and_then(|step| self.take_step(generation, step));
        if let Some(draft) = performed.reply {
            let mut outgoing = Outgoing::new(chat_id, draft.message.clone());
            outgoing.replaces = replaces;
            self.deliver(outgoing, draft);
        }
        // Dopo la conferma: la risposta non deve arrivare prima.
        if let Some(sent) = sent {
            self.await_reply(chat_id, generation, sent);
        }
    }

    // --- permessi ---

    /// Una richiesta di permesso aspetta: la manda con le scelte possibili.
    pub fn permission_held(&self, chat_id: i64, held: &HeldPermission) {
        let origin = self.app.origin(&held.tab_id, &held.agent_id);
        let (draft, announced) = permissions::announce(chat_id, &origin, held);
        let mut state = self.state();
        let outgoing = Outgoing::new(chat_id, draft.message.clone()).with_receipt(held.id.clone());
        let outgoing = self.with_buttons(&mut state, outgoing, draft);
        state.permissions.insert(held.id.clone(), announced);
        state.post(outgoing);
    }

    /// La richiesta si e' chiusa, da qualunque parte: il suo messaggio lo dice.
    pub fn permission_settled(&self, id: &str, outcome: HeldOutcome) {
        let mut state = self.state();
        state.refs.forget(|action| matches!(action, Action::Permission { id: of, .. } if of == id));
        let withdrawn = state.outbox.as_ref().is_some_and(|outbox| outbox.withdraw(id));
        if withdrawn {
            // Mai partito: non c'e' nulla da correggere.
            state.permissions.remove(id);
            return;
        }
        if let Some(announced) = state.permissions.get_mut(id) {
            announced.outcome = Some(outcome);
        }
        close_if_settled(&mut state, id);
    }

    /// Il messaggio con la ricevuta `id` e' arrivato come `message_id`, o e' stato rifiutato.
    pub fn delivered(&self, id: &str, message_id: Option<i64>) {
        if message_id.is_none() {
            self.state().permissions.remove(id);
            // Nessuno l'ha visto: meglio il terminale che aspettare a vuoto.
            self.app.release_permissions();
            return;
        }
        let mut state = self.state();
        if let Some(announced) = state.permissions.get_mut(id) {
            announced.message_id = message_id;
        }
        close_if_settled(&mut state, id);
    }

    /// Da Telegram non si decidono piu' permessi: i pulsanti gia' mandati non valgono.
    /// I messaggi diranno lo stesso com'e' finita.
    pub fn forget_permission_buttons(&self) {
        self.state().refs.forget(|action| matches!(action, Action::Permission { .. }));
    }
}

/// Scrive l'esito sul messaggio del permesso, quando si sanno entrambi.
fn close_if_settled(state: &mut State, id: &str) {
    let ready = state.permissions.get(id).and_then(|a| Some((a.message_id?, a.outcome?)));
    let Some((message_id, outcome)) = ready else { return };
    if let Some(announced) = state.permissions.remove(id) {
        let mut outgoing = Outgoing::new(announced.chat_id, announced.closed(outcome));
        outgoing.replaces = Some(message_id);
        state.post(outgoing);
    }
}
