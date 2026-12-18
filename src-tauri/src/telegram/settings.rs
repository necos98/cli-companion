//! Cio' che il collegamento ricorda fra un avvio e l'altro, in `telegram.json`: bot,
//! account collegato, avvisi scelti e offset degli aggiornamenti gia' letti. Il token
//! non e' qui: sta nel portachiavi (`token`).

use super::api::BotProfile;
use super::pairing::Confirmed;
use super::status::TelegramAccount;
use crate::store::{adopt_envelope, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// Gli avvisi da mandare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct TelegramAlerts {
    pub task_done: bool,
    pub task_failed: bool,
    pub question: bool,
    /// Un worker aspetta l'utente: un permesso, o si e' fermato senza consegnare.
    pub waiting: bool,
    pub proposal: bool,
}

impl Default for TelegramAlerts {
    fn default() -> Self {
        Self { task_done: true, task_failed: true, question: true, waiting: true, proposal: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bot {
    pub id: i64,
    pub username: String,
}

/// L'unico account ammesso, con la sua chat privata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub chat_id: i64,
    pub account: TelegramAccount,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TelegramConfig {
    /// `None`: collegamento spento.
    pub bot: Option<Bot>,
    pub owner: Option<Owner>,
    /// Il prossimo `update_id` da chiedere.
    pub offset: i64,
    pub alerts: TelegramAlerts,
    /// I permessi degli agenti si decidono anche da Telegram. Di fabbrica no: chi
    /// controlla l'account potrebbe autorizzare comandi sul PC.
    pub remote_permissions: bool,
    /// Si scrive alle sessioni aperte da Telegram. Di fabbrica no: i messaggi comandano
    /// un agente sul PC e le risposte passano dai server di Telegram.
    pub remote_chat: bool,
}

static CONFIG_FILE: JsonFile<TelegramConfig> = JsonFile::new("telegram.json", &[adopt_envelope]);

pub struct Settings {
    store: JsonStore<TelegramConfig>,
    dir: PathBuf,
}

impl Settings {
    /// Le impostazioni salvate nella cartella dati `dir`.
    pub fn load(dir: PathBuf) -> Self {
        let store = JsonStore::new(&CONFIG_FILE);
        store.load(&dir);
        Self { store, dir }
    }

    pub fn get(&self) -> TelegramConfig {
        self.store.get()
    }

    fn update(&self, change: impl FnOnce(&mut TelegramConfig)) -> Result<(), String> {
        let saved = self.store.update(&self.dir, |config| {
            change(config);
            Ok(())
        });
        saved.map(drop)
    }

    /// Usa il bot `profile`. Con un token nuovo dello stesso bot il collegamento
    /// resta; un bot diverso riparte senza account.
    pub fn adopt_bot(&self, profile: BotProfile) -> Result<(), String> {
        self.update(|config| {
            if config.bot.as_ref().map(|bot| bot.id) != Some(profile.id) {
                config.owner = None;
                config.offset = 0;
                // I consensi valevano per l'account di prima.
                config.remote_permissions = false;
                config.remote_chat = false;
            }
            config.bot = Some(Bot { id: profile.id, username: profile.username });
        })
    }

    pub fn set_owner(&self, confirmed: Confirmed) -> Result<(), String> {
        self.update(|config| config.owner = Some(Owner { chat_id: confirmed.chat_id, account: confirmed.account }))
    }

    pub fn set_offset(&self, offset: i64) -> Result<(), String> {
        self.update(|config| config.offset = offset)
    }

    pub fn set_alerts(&self, alerts: TelegramAlerts) -> Result<(), String> {
        self.update(|config| config.alerts = alerts)
    }

    pub fn set_remote_permissions(&self, enabled: bool) -> Result<(), String> {
        self.update(|config| config.remote_permissions = enabled)
    }

    pub fn set_remote_chat(&self, enabled: bool) -> Result<(), String> {
        self.update(|config| config.remote_chat = enabled)
    }

    /// La cartella dati in cui si salva.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Scollega tutto; restano solo gli avvisi scelti.
    pub fn forget_link(&self) -> Result<(), String> {
        self.update(|config| *config = TelegramConfig { alerts: config.alerts, ..TelegramConfig::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::testing::{TempDir, USER_ID};

    fn profile(id: i64) -> BotProfile {
        BotProfile { id, username: format!("esempio_{id}_bot") }
    }

    fn owner() -> Confirmed {
        let account = TelegramAccount { user_id: USER_ID, name: "Ada".into(), username: None };
        Confirmed { chat_id: USER_ID, account }
    }

    #[test]
    fn by_default_there_is_no_link_and_every_alert_is_on() {
        let dir = TempDir::new("settings-default");
        let config = Settings::load(dir.path().to_path_buf()).get();
        assert_eq!((config.bot, config.owner, config.offset), (None, None, 0));
        assert_eq!(serde_json::from_str::<TelegramAlerts>("{}").unwrap(), config.alerts);
        assert!(config.alerts.task_done && config.alerts.waiting);
        assert!(!config.remote_permissions, "i permessi da Telegram si accendono apposta");
        assert!(!config.remote_chat, "la chat da Telegram si accende apposta");
    }

    #[test]
    fn the_link_survives_a_reload_and_a_renewed_token_but_not_another_bot() {
        let dir = TempDir::new("settings-link");
        let settings = Settings::load(dir.path().to_path_buf());
        settings.adopt_bot(profile(1)).unwrap();
        settings.set_owner(owner()).unwrap();
        settings.set_offset(77).unwrap();
        settings.set_remote_permissions(true).unwrap();
        settings.set_remote_chat(true).unwrap();

        let reloaded = Settings::load(dir.path().to_path_buf());
        assert_eq!(reloaded.get(), settings.get());
        reloaded.adopt_bot(profile(1)).unwrap();
        assert_eq!((reloaded.get().owner.unwrap().chat_id, reloaded.get().offset), (USER_ID, 77));
        assert!(reloaded.get().remote_permissions && reloaded.get().remote_chat);
        reloaded.adopt_bot(profile(2)).unwrap();
        assert_eq!((reloaded.get().owner, reloaded.get().offset), (None, 0));
        let consents = (reloaded.get().remote_permissions, reloaded.get().remote_chat);
        assert_eq!(consents, (false, false), "un altro account non eredita i consensi");
    }

    #[test]
    fn unlinking_keeps_only_the_chosen_alerts() {
        let dir = TempDir::new("settings-unlink");
        let settings = Settings::load(dir.path().to_path_buf());
        let alerts = TelegramAlerts { proposal: false, ..TelegramAlerts::default() };
        settings.adopt_bot(profile(1)).unwrap();
        settings.set_owner(owner()).unwrap();
        settings.set_alerts(alerts).unwrap();
        settings.set_remote_permissions(true).unwrap();
        settings.set_remote_chat(true).unwrap();
        settings.forget_link().unwrap();
        assert_eq!(settings.get(), TelegramConfig { alerts, ..TelegramConfig::default() });
    }
}
