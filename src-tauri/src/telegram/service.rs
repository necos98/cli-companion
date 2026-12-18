//! Il collegamento con Telegram: accensione, spegnimento, abbinamento e avvisi. Non sa
//! nulla di Tauri (`app`) ne' di `curl` (`transport`): li riceve da fuori.

use super::alerts::{About, Alert, AlertTracker, News};
use super::api::{ApiError, BotApi, TextFormat};
use super::link::{Clock, Link};
use super::pairing::CODE_LEN;
use super::port::AppPort;
use super::session::{Session, Transports};
use super::settings::{Settings, TelegramAlerts};
use super::status::{TelegramHealth, TelegramStatus};
use super::texts;
use super::token::{BotToken, TOKEN_ACCOUNT};
use super::transport::Transport;
use crate::board::BoardView;
use crate::chat::{HeldOutcome, HeldPermission};
use crate::secrets::SecretStore;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const BUSY: &str = "Un'altra modifica al collegamento con Telegram è in corso: riprova fra poco.";
const NO_BOT: &str = "Prima collega un bot.";
const ALREADY_LINKED: &str = "C'è già un account collegato: scollega Telegram per cambiarlo.";
const NOT_LINKED: &str = "Prima abbina il tuo account Telegram.";
const PAIRING_GONE: &str = "L'abbinamento è scaduto o è cambiato: ricomincia con un codice nuovo.";
const TOKEN_MISSING: &str = "Il token non è più nel portachiavi: inseriscilo di nuovo.";

/// Crea un trasporto nuovo per la Bot API.
pub type TransportFactory = Box<dyn Fn() -> Arc<dyn Transport> + Send + Sync>;

#[derive(Default)]
struct Slot {
    session: Option<Session>,
    /// L'app sta uscendo: non parte piu' nulla.
    closed: bool,
}

pub struct TelegramService {
    link: Arc<Link>,
    secrets: Box<dyn SecretStore>,
    transports: TransportFactory,
    slot: Mutex<Slot>,
    /// Un'accensione o uno spegnimento in corso: durano quanto la rete, quindi si
    /// rifiuta il secondo invece di tenere un lock.
    changing: AtomicBool,
    tracker: Mutex<AlertTracker>,
}

/// Il permesso di cambiare il collegamento; si restituisce da solo.
struct ChangeGuard<'a>(&'a AtomicBool);

impl Drop for ChangeGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl TelegramService {
    pub fn new(
        settings: Settings,
        clock: Clock,
        app: Box<dyn AppPort>,
        secrets: Box<dyn SecretStore>,
        transports: TransportFactory,
    ) -> Self {
        Self {
            link: Arc::new(Link::new(settings, clock, app)),
            secrets,
            transports,
            slot: Mutex::default(),
            changing: AtomicBool::new(false),
            tracker: Mutex::default(),
        }
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tracker(&self) -> MutexGuard<'_, AlertTracker> {
        self.tracker.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn begin_change(&self) -> Result<ChangeGuard<'_>, String> {
        if self.changing.swap(true, Ordering::Acquire) {
            return Err(BUSY.to_string());
        }
        Ok(ChangeGuard(&self.changing))
    }

    pub fn status(&self) -> TelegramStatus {
        self.link.status()
    }

    fn published(&self) -> TelegramStatus {
        self.link.publish();
        self.status()
    }

    /// Un bot e' configurato: all'avvio c'e' qualcosa da accendere.
    pub fn is_configured(&self) -> bool {
        self.link.settings.get().bot.is_some()
    }

    // --- accensione e spegnimento ---

    /// Accende il collegamento salvato. Bloccante (portachiavi).
    pub fn start_saved(&self) {
        let started = self.begin_change().and_then(|_change| self.start_from_keyring());
        if let Err(error) = started {
            log::error!("telegram: collegamento non avviato: {error}");
        }
    }

    fn start_from_keyring(&self) -> Result<(), String> {
        if !self.is_configured() {
            self.link.set_health(TelegramHealth::Off);
            return Ok(());
        }
        let started = self.saved_token().and_then(|token| self.start(token));
        if started.is_err() {
            self.link.set_health(TelegramHealth::TokenUnavailable);
        }
        started
    }

    fn saved_token(&self) -> Result<BotToken, String> {
        let saved = self.secrets.get(TOKEN_ACCOUNT)?;
        BotToken::parse(&saved.ok_or(TOKEN_MISSING)?)
    }

    fn start(&self, token: BotToken) -> Result<(), String> {
        let mut slot = self.slot();
        if slot.closed {
            return Ok(());
        }
        self.link.set_health(TelegramHealth::Connecting);
        let transports = Transports { listening: (self.transports)(), sending: (self.transports)() };
        slot.session = Some(Session::start(token, transports, &self.link)?);
        Ok(())
    }

    fn stop(&self) {
        let session = self.slot().session.take();
        if let Some(session) = session {
            session.stop();
        }
    }

    /// Spegne tutto all'uscita dell'app, senza aspettare i thread.
    pub fn close(&self) {
        let mut slot = self.slot();
        slot.closed = true;
        if let Some(session) = slot.session.take() {
            session.cancel();
        }
        drop(slot);
        self.link.actions.end_session_chat();
    }

    /// Collega il bot di `raw_token`, dopo averlo provato. Bloccante (rete).
    pub fn connect(&self, raw_token: &str) -> Result<TelegramStatus, String> {
        let token = BotToken::parse(raw_token)?;
        let _change = self.begin_change()?;
        let profile = BotApi::new(token.clone(), (self.transports)()).get_me().map_err(explain)?;
        let previous = self.secrets.get(TOKEN_ACCOUNT)?;
        self.stop();
        let saved = self
            .secrets
            .set(TOKEN_ACCOUNT, token.expose())
            .and_then(|()| self.link.settings.adopt_bot(profile).inspect_err(|_| self.restore_token(previous)));
        if let Err(error) = saved {
            // Resta il collegamento di prima, se c'era.
            if let Err(resume) = self.start_from_keyring() {
                log::error!("telegram: collegamento precedente non riavviato: {resume}");
            }
            return Err(error);
        }
        self.link.cancel_pairing();
        if self.link.settings.get().owner.is_none() {
            self.link.actions.reset();
        }
        self.link.set_blocked(false);
        self.start(token)?;
        Ok(self.published())
    }

    fn restore_token(&self, previous: Option<String>) {
        let restored = match previous {
            Some(token) => self.secrets.set(TOKEN_ACCOUNT, &token),
            None => self.secrets.delete(TOKEN_ACCOUNT),
        };
        if let Err(error) = restored {
            log::error!("telegram: token precedente non ripristinato: {error}");
        }
    }

    /// Scollega bot e account. Il token si elimina per primo: se il portachiavi non
    /// risponde non cambia nulla e si puo' riprovare. Bloccante.
    pub fn disconnect(&self) -> Result<TelegramStatus, String> {
        let _change = self.begin_change()?;
        self.secrets.delete(TOKEN_ACCOUNT)?;
        self.stop();
        self.link.cancel_pairing();
        self.link.settings.forget_link()?;
        self.link.actions.reset();
        self.link.set_blocked(false);
        self.link.set_health(TelegramHealth::Off);
        Ok(self.published())
    }

    // --- abbinamento ---

    pub fn start_pairing(&self) -> Result<TelegramStatus, String> {
        let config = self.link.settings.get();
        if config.bot.is_none() {
            return Err(NO_BOT.to_string());
        }
        if config.owner.is_some() {
            return Err(ALREADY_LINKED.to_string());
        }
        let mut random = [0u8; CODE_LEN];
        getrandom::fill(&mut random).map_err(|e| format!("generatore casuale non disponibile: {e}"))?;
        self.link.start_pairing(random);
        Ok(self.published())
    }

    pub fn cancel_pairing(&self) -> TelegramStatus {
        self.link.cancel_pairing();
        self.published()
    }

    /// L'utente conferma che l'account `user_id`, mostrato nell'app, e' il suo.
    pub fn confirm_pairing(&self, user_id: i64) -> Result<TelegramStatus, String> {
        let _change = self.begin_change()?;
        let chat_id = self.link.confirm_pairing(user_id)?.ok_or(PAIRING_GONE)?;
        if let Some(session) = &self.slot().session {
            session.outbox().push(chat_id, texts::linked());
        }
        Ok(self.published())
    }

    // --- avvisi ---

    pub fn set_alerts(&self, alerts: TelegramAlerts) -> Result<TelegramStatus, String> {
        self.link.settings.set_alerts(alerts)?;
        Ok(self.published())
    }

    /// Accende o spegne le decisioni sui permessi da Telegram. Serve un account collegato.
    pub fn set_remote_permissions(&self, enabled: bool) -> Result<TelegramStatus, String> {
        let _change = self.begin_change()?;
        if enabled && self.link.settings.get().owner.is_none() {
            return Err(NOT_LINKED.to_string());
        }
        self.link.settings.set_remote_permissions(enabled)?;
        self.link.release_permissions_if_off();
        Ok(self.published())
    }

    /// Accende o spegne la chat con le sessioni aperte. Serve un account collegato.
    /// Spegnerla lascia la sessione scelta e smette di aspettare le risposte.
    pub fn set_remote_chat(&self, enabled: bool) -> Result<TelegramStatus, String> {
        let _change = self.begin_change()?;
        if enabled && self.link.settings.get().owner.is_none() {
            return Err(NOT_LINKED.to_string());
        }
        self.link.settings.set_remote_chat(enabled)?;
        if !enabled {
            self.link.actions.end_session_chat();
        }
        Ok(self.published())
    }

    /// Una richiesta di permesso annunciata adesso arriverebbe a chi puo' decidere.
    pub fn permissions_available(&self) -> bool {
        self.link.permissions_available()
    }

    pub fn permission_held(&self, held: &HeldPermission) {
        if let Some(owner) = self.link.permission_owner() {
            self.link.actions.permission_held(owner.chat_id, held);
        }
    }

    pub fn permission_settled(&self, id: &str, outcome: HeldOutcome) {
        self.link.actions.permission_settled(id, outcome);
    }

    /// Manda subito un messaggio di prova e dice com'e' andata. Bloccante (rete).
    pub fn send_test(&self) -> Result<TelegramStatus, String> {
        let owner = self.link.settings.get().owner.ok_or(NOT_LINKED)?;
        let api = BotApi::new(self.saved_token()?, (self.transports)());
        for part in texts::test().parts() {
            let sent = api.send(owner.chat_id, &part.html, TextFormat::Html);
            if let Ok(()) | Err(ApiError::Forbidden) = sent {
                self.link.set_blocked(sent.is_err());
            }
            sent.map_err(explain)?;
        }
        Ok(self.status())
    }

    /// La board com'e' all'avvio: cio' che contiene non e' una novita'.
    pub fn seed_board(&self, view: &BoardView) {
        self.tracker().observe(view);
    }

    /// Una board e' cambiata: avvisa delle novita'. Non aspetta la rete.
    pub fn board_changed(&self, workspace: &str, view: &BoardView) {
        let news = self.tracker().observe(view);
        self.alert(workspace, &view.workspace_id, &news);
    }

    pub fn project_proposed(&self, workspace: &str, reason: &str) {
        // Le proposte del Progetto si decidono nell'app: nessun pulsante.
        let news = News { alert: Alert::ProjectProposal { reason }, about: About::Nothing };
        self.alert(workspace, "", &[news]);
    }

    fn alert(&self, workspace: &str, workspace_id: &str, news: &[News]) {
        if news.is_empty() {
            return;
        }
        let config = self.link.settings.get();
        let Some(owner) = config.owner.filter(|_| self.slot().session.is_some()) else { return };
        let decided_here = self.link.permissions_available();
        for News { alert, about } in news.iter().filter(|news| news.alert.enabled_in(&config.alerts)) {
            let message = match alert {
                Alert::Permission { title } if decided_here => texts::permission_waiting(workspace, title),
                alert => texts::alert(workspace, alert),
            };
            self.link.actions.send_alert(owner.chat_id, message, workspace_id, about);
        }
    }
}

/// Un errore della Bot API detto all'utente.
fn explain(error: ApiError) -> String {
    match error {
        ApiError::Cancelled => "Operazione annullata.".to_string(),
        ApiError::Network => "Telegram non risponde: controlla la connessione e riprova.".to_string(),
        ApiError::Unauthorized => {
            "Telegram non riconosce il token: controllalo, o creane uno nuovo con BotFather.".to_string()
        }
        ApiError::RateLimited(wait) => {
            let delay = wait.map(|w| format!(" fra {} secondi", w.as_secs())).unwrap_or_default();
            format!("Troppe richieste a Telegram: riprova{delay}.")
        }
        ApiError::Forbidden => "Hai bloccato il bot su Telegram: sbloccalo dalla chat e riprova.".to_string(),
        ApiError::Conflict | ApiError::FormatRejected | ApiError::Rejected(_) | ApiError::Unexpected(_) => {
            "Telegram ha risposto in modo inatteso: riprova fra poco.".to_string()
        }
    }
}
