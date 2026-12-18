//! Il collegamento intero con un trasporto, un portachiavi e un'app finti.

use super::api::BotApi;
use super::link::Link;
use super::outbox::{Outbox, Outgoing};
use super::receiver::{Next, Receiver, CONFLICT_WAIT, ROUND_PAUSE};
use super::settings::{Settings, TelegramAlerts};
use super::status::{TelegramHealth, TelegramPairing};
use super::testing::*;
use super::token::TOKEN_ACCOUNT;
use super::TelegramService;
use crate::board::{Board, FailReason};
use crate::secrets::{MemorySecrets, SecretStore};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod actions;
mod listening;
mod ordering;
mod permissions;
mod service;
mod sessions;
mod spent_buttons;

/// Il portachiavi finto, visibile anche al test, con un guasto a richiesta.
#[derive(Default)]
struct SharedSecrets {
    store: MemorySecrets,
    broken: Mutex<bool>,
}

impl SharedSecrets {
    fn check(&self) -> Result<(), String> {
        if *self.broken.lock().unwrap() {
            return Err("portachiavi del sistema: accesso negato".into());
        }
        Ok(())
    }
}

impl SecretStore for Arc<SharedSecrets> {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        self.check()?;
        self.store.get(account)
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        self.check()?;
        self.store.set(account, secret)
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.check()?;
        self.store.delete(account)
    }
}

/// I finti di un servizio e i dati che restano fra un servizio e il successivo.
struct Bench {
    dir: TempDir,
    app: Arc<FakeApp>,
    secrets: Arc<SharedSecrets>,
    clock: FakeClock,
    /// I trasporti creati finora, in ordine.
    transports: Arc<Mutex<Vec<Arc<FakeTransport>>>>,
    /// Preparano il prossimo trasporto creato.
    scripts: Arc<Mutex<Vec<Script>>>,
}

type Script = Box<dyn FnOnce(&FakeTransport) + Send>;

impl Bench {
    fn new(name: &str) -> Self {
        Self {
            dir: TempDir::new(name),
            app: Arc::default(),
            secrets: Arc::default(),
            clock: FakeClock::new(),
            transports: Arc::default(),
            scripts: Arc::default(),
        }
    }

    fn settings(&self) -> Settings {
        Settings::load(self.dir.path().to_path_buf())
    }

    fn service(&self) -> TelegramService {
        let (transports, scripts) = (self.transports.clone(), self.scripts.clone());
        let factory = move || -> Arc<dyn super::transport::Transport> {
            let transport = FakeTransport::new();
            let mut scripts = scripts.lock().unwrap();
            if !scripts.is_empty() {
                scripts.remove(0)(&transport);
            }
            transports.lock().unwrap().push(transport.clone());
            transport
        };
        TelegramService::new(
            self.settings(),
            self.clock.reader(),
            Box::new(self.app.clone()),
            Box::new(self.secrets.clone()),
            Box::new(factory),
        )
    }

    fn link(&self) -> Link {
        Link::new(self.settings(), self.clock.reader(), Box::new(self.app.clone()))
    }

    /// Prepara il prossimo trasporto che il servizio crea.
    fn next_transport(&self, script: impl FnOnce(&FakeTransport) + Send + 'static) {
        self.scripts.lock().unwrap().push(Box::new(script));
    }

    fn transport(&self, index: usize) -> Arc<FakeTransport> {
        self.transports.lock().unwrap()[index].clone()
    }

    /// Salva un bot con un account gia' collegato.
    fn link_owner(&self) {
        let settings = self.settings();
        settings.adopt_bot(super::api::BotProfile { id: 42, username: "esempio_bot".into() }).unwrap();
        let account = super::status::TelegramAccount { user_id: USER_ID, name: "Ada Prova".into(), username: None };
        settings.set_owner(super::pairing::Confirmed { chat_id: USER_ID, account }).unwrap();
        self.secrets.store.set(TOKEN_ACCOUNT, FAKE_TOKEN).unwrap();
    }
}

fn known_bot(transport: &FakeTransport) {
    transport.reply_ok("getMe", json!({ "id": 42, "is_bot": true, "username": "esempio_bot" }));
}
