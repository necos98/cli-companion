//! La chat con una sessione aperta: quale e' scelta, dove va un testo, le risposte
//! attese. La scelta sta solo in memoria e scade; una risposta arriva una volta sola,
//! anche se intanto la sessione e' stata lasciata. L'esecuzione e' in `session_actions`.

use super::action::{Action, Choice};
use super::offers::{label as button_label, one_per_row, Draft};
use super::session_texts::{self as texts, SessionLabel};
use super::{ActionDesk, AnswerWindow, ANSWER_WINDOW_MS};
use crate::automation::QuestionRef;
use crate::chat::{TurnWatch, WatchCancel, WatchEnd, WatchLimits};
use crate::control::find_question;
use crate::telegram::message::Message;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Quanto vale la scelta di una sessione senza usarla.
const CHOICE_TTL_MS: i64 = 30 * 60 * 1000;
/// Quanto aspettare una risposta: un turno puo' durare ore, una chat chiusa torna subito o mai.
const REPLY_LIMITS: WatchLimits =
    WatchLimits { reconnect: Duration::from_secs(30), total: Duration::from_secs(12 * 60 * 60) };

#[derive(Clone)]
struct Chosen {
    tab_id: String,
    label: SessionLabel,
    expires_at: i64,
}

#[derive(Default)]
pub struct SessionChat {
    /// Cresce quando la chat si spegne: cio' che era cominciato prima non conta piu'.
    generation: u64,
    chosen: Option<Chosen>,
    /// Le risposte attese, per tab.
    awaited: HashMap<String, WatchCancel>,
    /// L'ultima domanda di un worker mostrata dopo la scelta: il prossimo testo potrebbe
    /// essere la risposta.
    question_shown: Option<QuestionRef>,
}

/// La sessione a cui va un testo adesso.
enum Target {
    Nobody,
    Expired(SessionLabel),
    Session(Chosen),
}

impl SessionChat {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Dimentica la scelta e smette di aspettare le risposte.
    pub fn end(&mut self) {
        self.awaited.values().for_each(WatchCancel::cancel);
        *self = Self { generation: self.generation + 1, ..Self::default() };
    }

    /// Nessuna sessione e' piu' scelta; le risposte attese arrivano lo stesso.
    pub fn forget_choice(&mut self) {
        self.chosen = None;
    }

    pub fn question_shown(&mut self, question: QuestionRef) {
        self.question_shown = Some(question);
    }

    /// La sessione scelta, se vale ancora; usarla ne allunga la scadenza.
    fn use_chosen(&mut self, now: i64) -> Target {
        match self.chosen.take() {
            None => Target::Nobody,
            Some(chosen) if now >= chosen.expires_at => Target::Expired(chosen.label),
            Some(mut chosen) => {
                chosen.expires_at = now.saturating_add(CHOICE_TTL_MS);
                self.chosen = Some(chosen.clone());
                Target::Session(chosen)
            }
        }
    }

    /// Una risposta del tab e' un uso della sessione, se e' ancora quella scelta.
    fn replied(&mut self, tab_id: &str, now: i64) -> bool {
        let chosen = self.chosen.as_ref().is_some_and(|c| c.tab_id == tab_id && now < c.expires_at);
        if chosen {
            self.use_chosen(now);
        }
        chosen
    }
}

/// Cosa cambia per la sessione scelta dopo un'azione.
pub enum SessionStep {
    Chosen {
        tab_id: String,
        label: SessionLabel,
    },
    /// Quella scelta adesso non c'e' piu'. Non resta la precedente: l'utente voleva
    /// cambiarla, e puo' aver gia' scritto per l'altra.
    ChoiceFailed,
    /// Un messaggio e' partito: si aspetta la risposta.
    Sent(Sent),
    /// La sessione non c'e' piu'.
    Gone {
        tab_id: String,
    },
}

pub struct Sent {
    pub tab_id: String,
    pub label: SessionLabel,
    pub watch: TurnWatch,
}

/// Una domanda che il testo potrebbe riguardare.
enum Asked {
    Open {
        question: QuestionRef,
        /// Il titolo del task.
        task: String,
    },
    /// L'utente stava rispondendo a una domanda a cui non si puo' piu' rispondere.
    Stale,
    Nothing,
}

/// Decisa la destinazione di un testo, le domande che la mettevano in dubbio si scordano.
pub(super) fn settle_doubt(chat: &mut SessionChat, answering: &mut Option<AnswerWindow>, action: &Action) {
    match action {
        Action::WriteToSession { .. } => {
            *answering = None;
            chat.question_shown = None;
        }
        Action::Answer { question, .. } => {
            answering.take_if(|window| window.question == *question);
            chat.question_shown.take_if(|shown| shown == question);
        }
        _ => {}
    }
}

impl ActionDesk {
    /// La chat con le sessioni si spegne: nessuna scelta, nessun pulsante, nessuna attesa.
    pub fn end_session_chat(&self) {
        let mut state = self.state();
        state.refs.forget(Action::is_session_chat);
        state.chat.end();
    }

    /// Le sessioni aperte, ognuna con il suo pulsante.
    pub fn sessions(&self) -> Draft {
        let sessions = self.app.sessions();
        let now = (self.clock)();
        let chosen = self.state().chat.chosen.clone().filter(|chosen| now < chosen.expires_at);
        let choices = sessions.iter().take(texts::LISTED_MAX).map(|entry| {
            let name = format!("{} · {}", entry.session.title, entry.workspace);
            Choice::new(button_label("💬", &name), Action::ChooseSession(entry.session.tab_id.clone()))
        });
        let rows = one_per_row(choices.collect());
        let message = texts::list(&sessions, chosen.as_ref().map(|chosen| chosen.tab_id.as_str()));
        Draft { message, rows, exclusive: false, ttl_ms: CHOICE_TTL_MS }
    }

    pub fn leave_session(&self) -> Message {
        let mut state = self.state();
        match state.chat.chosen.take() {
            Some(chosen) => texts::left(&chosen.label, state.chat.awaited.contains_key(&chosen.tab_id)),
            None => texts::no_session(None),
        }
    }

    /// Interrompe la sessione scelta; l'esito arriva dopo. `Some`: non c'e' una scelta.
    pub fn interrupt_session(self: &Arc<Self>, chat_id: i64) -> Option<Message> {
        let target = self.state().chat.use_chosen((self.clock)());
        match target {
            Target::Session(chosen) => {
                self.execute(chat_id, None, Action::InterruptSession(chosen.tab_id));
                None
            }
            Target::Expired(label) => Some(texts::no_session(Some(&label))),
            Target::Nobody => Some(texts::no_session(None)),
        }
    }

    /// Un testo dell'utente collegato, con la chat accesa. Se potrebbe rispondere alla
    /// domanda di un worker si chiede a chi va, prima di mandarlo.
    pub fn text_with_sessions(self: &Arc<Self>, chat_id: i64, text: &str) {
        let target = self.state().chat.use_chosen((self.clock)());
        let chosen = match target {
            Target::Session(chosen) => chosen,
            Target::Expired(label) => return self.text_without_session(chat_id, text, Some(&label)),
            Target::Nobody => return self.text_without_session(chat_id, text, None),
        };
        match self.possible_question() {
            Asked::Open { question, task } => self.ask_for_whom(chat_id, text, question, &task, chosen),
            // Aveva scelto di rispondere a una domanda che non c'e' piu', o troppo tardi: lo dice `text`.
            Asked::Stale => {
                self.text(chat_id, text);
            }
            Asked::Nothing => {
                self.execute(chat_id, None, Action::WriteToSession { tab_id: chosen.tab_id, text: text.to_string() });
            }
        }
    }

    fn text_without_session(self: &Arc<Self>, chat_id: i64, text: &str, expired: Option<&SessionLabel>) {
        if !self.text(chat_id, text) {
            self.send(chat_id, texts::no_session(expired).into());
        }
    }

    fn ask_for_whom(&self, chat_id: i64, text: &str, question: QuestionRef, task: &str, chosen: Chosen) {
        let message = texts::for_whom(task, &chosen.label, text);
        let choices = vec![
            Choice::new(button_label("🤖 Al worker:", task), Action::Answer { question, text: text.to_string() }),
            Choice::new(
                button_label("💬 Alla sessione:", &chosen.label.title),
                Action::WriteToSession { tab_id: chosen.tab_id, text: text.to_string() },
            ),
            Choice::new("🗑 Non inviarlo", Action::DropText),
        ];
        self.send(chat_id, Draft::decision(message, choices, ANSWER_WINDOW_MS));
    }

    /// La domanda a cui il prossimo testo potrebbe rispondere: quella scelta con un
    /// pulsante, o una mostrata dopo aver scelto la sessione.
    fn possible_question(&self) -> Asked {
        let (window, shown) = {
            let state = self.state();
            let window = state.answering.as_ref().map(|w| (w.question.clone(), w.expires_at));
            (window, state.chat.question_shown.clone())
        };
        let open = |question: QuestionRef| {
            let (_, task) = find_question(&*self.app, &question)?;
            Some(Asked::Open { question, task: task.task.title.clone() })
        };
        match (window, shown) {
            (Some((_, expires_at)), _) if (self.clock)() >= expires_at => Asked::Stale,
            (Some((question, _)), _) => open(question).unwrap_or(Asked::Stale),
            (None, Some(question)) => open(question).unwrap_or(Asked::Nothing),
            (None, None) => Asked::Nothing,
        }
    }

    /// Applica la scelta e restituisce la risposta da aspettare, se un messaggio e' partito.
    pub(super) fn take_step(&self, generation: u64, step: SessionStep) -> Option<Sent> {
        let now = (self.clock)();
        let mut guard = self.state();
        let state = &mut *guard;
        let chat = &mut state.chat;
        if chat.generation != generation {
            return None;
        }
        match step {
            SessionStep::Chosen { tab_id, label } => {
                let expires_at = now.saturating_add(CHOICE_TTL_MS);
                chat.chosen = Some(Chosen { tab_id, label, expires_at });
                // Ha scelto dopo aver visto la domanda: non c'e' piu' dubbio.
                chat.question_shown = None;
                // Nemmeno se sapeva di non poter piu' rispondere.
                state.answering.take_if(|window| window.known_useless(now));
                None
            }
            SessionStep::ChoiceFailed => {
                state.redirect_to_nobody();
                None
            }
            SessionStep::Gone { tab_id } => {
                chat.chosen.take_if(|chosen| chosen.tab_id == tab_id);
                None
            }
            SessionStep::Sent(sent) => {
                chat.awaited.insert(sent.tab_id.clone(), sent.watch.canceller());
                Some(sent)
            }
        }
    }

    /// Aspetta la risposta su un thread suo: la chat non lo sa e non lo aspetta.
    pub(super) fn await_reply(self: &Arc<Self>, chat_id: i64, generation: u64, sent: Sent) {
        let (desk, label) = (self.clone(), sent.label.clone());
        let body = move || {
            let Sent { tab_id, label, watch } = sent;
            let end = watch.wait(REPLY_LIMITS);
            // L'osservatore se ne va prima della risposta: chi la legge puo' gia' scrivere di nuovo.
            drop(watch);
            desk.reply_arrived(chat_id, generation, &tab_id, &label, &end);
        };
        if let Err(error) = std::thread::Builder::new().name("telegram-reply".to_string()).spawn(body) {
            log::error!("telegram: attesa della risposta non avviata: {error}");
            self.send(chat_id, texts::reply_lost(&label).into());
        }
    }

    fn reply_arrived(&self, chat_id: i64, generation: u64, tab_id: &str, label: &SessionLabel, end: &WatchEnd) {
        let message = match end {
            WatchEnd::Finished(reply) => texts::reply(label, reply),
            WatchEnd::Lost => texts::reply_lost(label),
            WatchEnd::Cancelled => return,
        };
        let still_chosen = {
            let mut state = self.state();
            if state.chat.generation != generation {
                return;
            }
            state.chat.awaited.remove(tab_id);
            state.chat.replied(tab_id, (self.clock)())
        };
        if still_chosen || *end == WatchEnd::Lost {
            return self.send(chat_id, message.into());
        }
        let again = Choice::new(button_label("💬", &label.title), Action::ChooseSession(tab_id.to_string()));
        let message = texts::choose_again(message);
        self.send(chat_id, Draft { message, rows: vec![vec![again]], exclusive: false, ttl_ms: CHOICE_TTL_MS });
    }
}
