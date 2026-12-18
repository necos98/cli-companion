//! Lo stato del collegamento, condiviso fra i comandi dell'interfaccia e i thread
//! della sessione: impostazioni, abbinamento, salute. Decide anche cosa rispondere a
//! un messaggio. Nessun lock resta preso durante una chiamata di rete.

use super::bot_commands::{admit, Admission, BotCommand};
use super::message::Message;
use super::pairing::{Claim, Pairing, CODE_LEN};
use super::port::AppPort;
use super::settings::Settings;
use super::status::{TelegramHealth, TelegramStatus};
use super::texts;
use super::updates::PrivateMessage;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// L'ora corrente (ms).
pub type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Condition {
    health: TelegramHealth,
    blocked: bool,
}

pub struct Link {
    pub settings: Settings,
    pairing: Mutex<Pairing>,
    condition: Mutex<Condition>,
    revision: AtomicU32,
    clock: Clock,
    app: Box<dyn AppPort>,
}

/// Una risposta da inviare: chat e testo.
pub type Answer = (i64, Message);

impl Link {
    pub fn new(settings: Settings, clock: Clock, app: Box<dyn AppPort>) -> Self {
        Self {
            settings,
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
        let condition = *self.condition.lock().unwrap_or_else(PoisonError::into_inner);
        let (pairing, pairing_ended) = self.pairing().view((self.clock)());
        TelegramStatus {
            revision,
            health: condition.health,
            bot: config.bot.map(|bot| bot.username),
            account: config.owner.map(|owner| owner.account),
            pairing,
            pairing_ended,
            alerts: config.alerts,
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

    /// Le risposte ai messaggi di un giro. Chi non e' collegato non ne riceve, salvo
    /// chi scrive il codice giusto durante l'abbinamento.
    pub fn receive(&self, messages: &[PrivateMessage]) -> Vec<Answer> {
        let mut answers: Vec<Answer> = Vec::new();
        let mut stale_told = false;
        for message in messages {
            let now = (self.clock)();
            let answer = match self.settings.get().owner {
                None => self.claim(message, now),
                Some(owner) => match admit(&owner, message, now) {
                    Admission::Stranger => None,
                    // Un avviso solo, anche per tanti messaggi arrivati insieme.
                    Admission::Stale if stale_told => None,
                    Admission::Stale => {
                        stale_told = true;
                        Some(texts::stale_command())
                    }
                    Admission::Command(command) => Some(self.answer(command)),
                },
            };
            answers.extend(answer.map(|text| (message.chat_id, text)));
        }
        answers
    }

    fn claim(&self, message: &PrivateMessage, now: i64) -> Option<Message> {
        let claim = self.pairing().claim(message, now);
        if claim != Claim::Ignored {
            self.publish();
        }
        (claim == Claim::Accepted).then(texts::code_received)
    }

    fn answer(&self, command: BotCommand) -> Message {
        match command {
            BotCommand::Status => texts::status(&self.app.overview()),
            BotCommand::Workspaces => texts::workspaces(&self.app.overview()),
            BotCommand::Queue => texts::queue(&self.app.overview()),
            BotCommand::Help => texts::help(),
            BotCommand::Unknown => texts::unknown_command(),
        }
    }
}
