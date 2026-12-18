//! La ricezione: un giro di `getUpdates` alla volta, sempre in uscita.
//!
//! Al primo contatto si saltano i messaggi scritti ad app spenta. In ogni giro
//! l'offset si salva prima di eseguire i comandi: se l'app si chiude a meta' un
//! comando puo' andare perso, mai ripetuto.
//!
//! Testi e pulsanti si elaborano uno alla volta nell'ordine di Telegram, e un pulsante che
//! cambia a chi va il prossimo testo ha effetto prima di passare oltre: un testo va a chi
//! era scelto quando e' stato scritto.

use super::api::{ApiError, BotApi};
use super::backoff::Backoff;
use super::link::Link;
use super::status::TelegramHealth;
use super::updates::{self, Batch, ButtonTap, Update};
use serde_json::Value;
use std::time::Duration;

/// Pausa dopo ogni giro riuscito: un server che risponde subito non crea un ciclo stretto.
pub const ROUND_PAUSE: Duration = Duration::from_millis(500);
/// Attesa minima quando un altro programma legge i messaggi dello stesso bot.
pub const CONFLICT_WAIT: Duration = Duration::from_secs(30);

/// Cosa fare dopo un giro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    After(Duration),
    /// La sessione finisce: annullata, o token rifiutato.
    Stop,
}

pub struct Receiver<'a> {
    api: &'a BotApi,
    link: &'a Link,
    backoff: Backoff,
    /// I messaggi scritti ad app spenta sono stati saltati.
    caught_up: bool,
}

impl<'a> Receiver<'a> {
    pub fn new(api: &'a BotApi, link: &'a Link) -> Self {
        Self { api, link, backoff: Backoff::default(), caught_up: false }
    }

    pub fn round(&mut self) -> Next {
        let result = if self.caught_up { self.listen() } else { self.skip_backlog() };
        match result {
            Ok(()) => {
                self.backoff.reset();
                Next::After(ROUND_PAUSE)
            }
            Err(failure) => self.failed(failure),
        }
    }

    fn skip_backlog(&mut self) -> Result<(), Failure> {
        let batch = read(&self.api.latest()?)?;
        self.save_offset(&batch)?;
        self.caught_up = true;
        self.link.set_health(TelegramHealth::Online);
        Ok(())
    }

    fn listen(&mut self) -> Result<(), Failure> {
        let batch = read(&self.api.poll(self.link.settings.get().offset)?)?;
        self.save_offset(&batch)?;
        self.link.set_health(TelegramHealth::Online);
        let mut stale_told = false;
        for update in &batch.updates {
            match update {
                Update::Tap(tap) => self.tapped(tap),
                Update::Message(message) => self.link.receive(message, &mut stale_told),
            }
        }
        Ok(())
    }

    fn tapped(&self, tap: &ButtonTap) {
        if let Some(notice) = self.link.tapped(tap) {
            self.acknowledge(&tap.id, notice);
        }
    }

    /// Ferma l'attesa sul pulsante. Se non arriva il telefono la smette da solo: non si riprova.
    fn acknowledge(&self, tap_id: &str, notice: Option<&str>) {
        if let Err(error) = self.api.acknowledge(tap_id, notice) {
            log::warn!("telegram: tocco non confermato ({error:?})");
        }
    }

    fn save_offset(&self, batch: &Batch) -> Result<(), Failure> {
        match batch.next_offset {
            Some(offset) => self.link.settings.set_offset(offset).map_err(Failure::Storage),
            None => Ok(()),
        }
    }

    fn failed(&mut self, failure: Failure) -> Next {
        let error = match failure {
            Failure::Storage(error) => {
                log::error!("telegram: offset non salvato, comandi non eseguiti: {error}");
                return Next::After(self.backoff.failure(None));
            }
            Failure::Unreadable => ApiError::Unexpected(0),
            Failure::Api(error) => error,
        };
        match error {
            ApiError::Cancelled => return Next::Stop,
            ApiError::Unauthorized => {
                log::error!("telegram: token rifiutato, collegamento fermo");
                self.link.set_health(TelegramHealth::TokenRejected);
                return Next::Stop;
            }
            _ => {}
        }
        if self.backoff.failures() == 0 {
            log::warn!("telegram: ricezione interrotta ({error:?}), riprovo");
        }
        match error {
            ApiError::Conflict => {
                self.link.set_health(TelegramHealth::BusyElsewhere);
                Next::After(self.backoff.failure(Some(CONFLICT_WAIT)))
            }
            // Telegram risponde: il collegamento c'e', va solo rallentato.
            ApiError::RateLimited(wait) => Next::After(self.backoff.failure(wait)),
            _ => {
                self.link.set_health(TelegramHealth::Offline);
                Next::After(self.backoff.failure(None))
            }
        }
    }
}

enum Failure {
    Api(ApiError),
    /// La risposta non e' un elenco di aggiornamenti.
    Unreadable,
    Storage(String),
}

impl From<ApiError> for Failure {
    fn from(error: ApiError) -> Self {
        Self::Api(error)
    }
}

fn read(result: &Value) -> Result<Batch, Failure> {
    updates::parse(result).ok_or(Failure::Unreadable)
}
