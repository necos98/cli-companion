//! Lo stato del collegamento, condiviso fra i comandi dell'interfaccia e i thread
//! della sessione: impostazioni, abbinamento, salute. Decide anche cosa rispondere a
//! un messaggio. Nessun lock resta preso durante una chiamata di rete.

use super::actions::{chat_off, only_text, ActionDesk, Draft, SharedClock};
use super::bot_commands::{admit, may_tap, Admission, BotCommand};
use super::message::Message;
use super::pairing::{Claim, Pairing, CODE_LEN};
use super::port::AppPort;
use super::settings::{Owner, Settings};
use super::status::{TelegramHealth, TelegramStatus};
use super::texts;
use super::updates::{ButtonTap, PrivateMessage};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// L'ora corrente (ms).
pub type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Condition {
    health: TelegramHealth,
    blocked: bool,
}

pub struct Link {
    pub settings: Settings,
    pub actions: Arc<ActionDesk>,
    pairing: Mutex<Pairing>,
    condition: Mutex<Condition>,
    revision: AtomicU32,
    clock: SharedClock,
    app: Arc<dyn AppPort>,
}

impl Link {
    pub fn new(settings: Settings, clock: Clock, app: Box<dyn AppPort>) -> Self {
        let (clock, app): (SharedClock, Arc<dyn AppPort>) = (Arc::from(clock), Arc::from(app));
        let actions = ActionDesk::new(app.clone(), clock.clone(), settings.dir().to_path_buf());
        Self {
            settings,
            actions: Arc::new(actions),
            pairing: Mutex::default(),
            condition: Mutex::default(),
            revision: AtomicU32::new(0),
            clock,
            app,
        }
    }

    fn pairing(&self) -> MutexGuard<'_, Pairing> {
        self.pairing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn status(&self) -> TelegramStatus {
        // Prima di leggere: una revisione piu' alta contiene almeno gli stessi cambiamenti.
        let revision = self.revision.fetch_add(1, Ordering::SeqCst);
        let config = self.settings.get();
        let condition = self.condition();
        let (pairing, pairing_ended) = self.pairing().view((self.clock)());
        TelegramStatus {
            revision,
            health: condition.health,
            bot: config.bot.map(|bot| bot.username),
            account: config.owner.map(|owner| owner.account),
            pairing,
            pairing_ended,
            alerts: config.alerts,
            remote_permissions: config.remote_permissions,
            remote_chat: config.remote_chat,
            blocked: condition.blocked,
        }
    }

    pub fn publish(&self) {
        self.app.publish(&self.status());
    }

    /// Cambia la condizione del collegamento e, se e' diversa, avvisa l'interfaccia.
    fn change(&self, f: impl FnOnce(&mut Condition)) {
        let changed = {
            let mut condition = self.condition.lock().unwrap_or_else(PoisonError::into_inner);
            let before = *condition;
            f(&mut condition);
            *condition != before
        };
        if changed {
            self.publish();
            self.release_permissions_if_off();
        }
    }

    fn condition(&self) -> Condition {
        *self.condition.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// L'account collegato, se puo' decidere i permessi. Una rete che va e viene non
    /// basta a togliergli quelli che gia' aspettano.
    pub fn permission_owner(&self) -> Option<Owner> {
        let condition = self.condition();
        let reachable = matches!(
            condition.health,
            TelegramHealth::Online
                | TelegramHealth::Connecting
                | TelegramHealth::Offline
                | TelegramHealth::BusyElsewhere
        );
        let config = self.settings.get();
        config.owner.filter(|_| config.remote_permissions && reachable && !condition.blocked)
    }

    /// Una richiesta di permesso mandata adesso arriverebbe a chi puo' decidere.
    pub fn permissions_available(&self) -> bool {
        self.condition().health == TelegramHealth::Online && self.permission_owner().is_some()
    }

    /// Se da Telegram non si possono piu' decidere permessi, nessuno resta ad aspettare li'.
    pub fn release_permissions_if_off(&self) {
        if self.permission_owner().is_none() {
            self.actions.forget_permission_buttons();
            self.app.release_permissions();
        }
    }

    pub fn set_health(&self, health: TelegramHealth) {
        self.change(|condition| condition.health = health);
    }

    pub fn set_blocked(&self, blocked: bool) {
        self.change(|condition| condition.blocked = blocked);
    }

    pub fn start_pairing(&self, random: [u8; CODE_LEN]) {
        self.pairing().start(random, (self.clock)());
    }

    pub fn cancel_pairing(&self) {
        self.pairing().cancel();
    }

    /// Collega l'account `user_id`, che ha scritto il codice, e restituisce la sua
    /// chat. `Ok(None)`: non c'e' piu' nulla da confermare.
    pub fn confirm_pairing(&self, user_id: i64) -> Result<Option<i64>, String> {
        let Some(confirmed) = self.pairing().confirm(user_id, (self.clock)()) else { return Ok(None) };
        let chat_id = confirmed.chat_id;
        self.settings.set_owner(confirmed)?;
        Ok(Some(chat_id))
    }

    /// Risponde ai messaggi di un giro. Chi non e' collegato non riceve nulla, salvo
    /// chi scrive il codice giusto durante l'abbinamento.
    pub fn receive(&self, messages: &[PrivateMessage]) {
        let mut stale_told = false;
        for message in messages {
            let now = (self.clock)();
            let answers: Vec<Draft> = match self.settings.get().owner {
                None => self.claim(message, now).map(Draft::from).into_iter().collect(),
                Some(owner) => match admit(&owner, message, now) {
                    Admission::Stranger => Vec::new(),
                    // Un avviso solo, anche per tanti messaggi arrivati insieme.
                    Admission::Stale if stale_told => Vec::new(),
                    Admission::Stale => {
                        stale_told = true;
                        vec![texts::stale_command().into()]
                    }
                    Admission::Command(command) => self.answer(command, message),
                },
            };
            answers.into_iter().for_each(|draft| self.actions.send(message.chat_id, draft));
        }
    }

    /// Un pulsante toccato. `None`: non viene dall'account collegato, si ignora.
    /// Altrimenti cosa dire subito a chi l'ha toccato, se serve.
    pub fn tapped(&self, tap: &ButtonTap) -> Option<Option<&'static str>> {
        let owner = self.settings.get().owner?;
        may_tap(&owner, tap).then(|| self.actions.tapped(tap))
    }

    fn claim(&self, message: &PrivateMessage, now: i64) -> Option<Message> {
        let claim = self.pairing().claim(message, now);
        if claim != Claim::Ignored {
            self.publish();
        }
        (claim == Claim::Accepted).then(texts::code_received)
    }

    fn answer(&self, command: BotCommand, message: &PrivateMessage) -> Vec<Draft> {
        let answer = match command {
            BotCommand::Status => texts::status(&self.app.overview()),
            BotCommand::Workspaces => texts::workspaces(&self.app.overview()),
            BotCommand::Queue => return vec![self.actions.queue(texts::queue(&self.app.overview()))],
            BotCommand::Waiting => return self.actions.waiting(),
            BotCommand::Sessions | BotCommand::Leave | BotCommand::Interrupt if !self.settings.get().remote_chat => {
                chat_off()
            }
            BotCommand::Sessions => return vec![self.actions.sessions()],
            BotCommand::Leave => self.actions.leave_session(),
            BotCommand::Interrupt => match self.actions.interrupt_session(message.chat_id) {
                Some(answer) => answer,
                None => return Vec::new(),
            },
            BotCommand::Help => texts::help(),
            // Un comando sbagliato non diventa mai un messaggio per un agente.
            BotCommand::Unknown if !message.text.starts_with('/') => return self.written(message),
            BotCommand::Unknown => texts::unknown_command(),
        };
        vec![answer.into()]
    }

    /// Cio' che non e' un comando: la risposta a una domanda scelta poco fa o, con la chat
    /// accesa, un messaggio per la sessione scelta.
    fn written(&self, message: &PrivateMessage) -> Vec<Draft> {
        let remote_chat = self.settings.get().remote_chat;
        if message.text.is_empty() {
            return if remote_chat { vec![only_text().into()] } else { Vec::new() };
        }
        if remote_chat {
            self.actions.text_with_sessions(message.chat_id, &message.text);
        } else if !self.actions.text(message.chat_id, &message.text) {
            return vec![texts::unknown_command().into()];
        }
        Vec::new()
    }
}
