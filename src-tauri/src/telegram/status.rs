//! I dati del collegamento che l'interfaccia mostra (comandi `telegram_*` ed evento
//! `telegram-status`). Il token non c'e' mai.

use super::settings::TelegramAlerts;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Come va il collegamento con Telegram.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TelegramHealth {
    /// Nessun bot: l'app non parla con Telegram.
    #[default]
    Off,
    Connecting,
    Online,
    /// Telegram non risponde: si riprova da soli.
    Offline,
    /// Un altro programma legge i messaggi del bot: si riprova da soli.
    BusyElsewhere,
    /// Token revocato: serve quello nuovo.
    TokenRejected,
    /// Il portachiavi non restituisce il token.
    TokenUnavailable,
}

/// Un account di Telegram come si presenta: nome e nome utente li sceglie chi scrive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TelegramAccount {
    pub user_id: i64,
    pub name: String,
    pub username: Option<String>,
}

/// Un abbinamento in corso. `expires_at` e' in millisecondi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "step", rename_all = "snake_case")]
#[ts(export)]
pub enum TelegramPairing {
    /// Si aspetta il codice nella chat con il bot.
    Waiting { code: String, attempts_left: u32, expires_at: i64 },
    /// Qualcuno ha scritto il codice giusto: l'utente conferma che e' lui.
    Claimed { account: TelegramAccount, expires_at: i64 },
}

/// Perche' un abbinamento e' finito senza collegamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TelegramPairingEnd {
    Expired,
    TooManyAttempts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TelegramStatus {
    /// Cresce a ogni lettura: eventi e risposte ai comandi possono arrivare
    /// all'interfaccia in ordine diverso, vale quella piu' alta.
    pub revision: u32,
    pub health: TelegramHealth,
    /// Nome utente del bot, senza `@`.
    pub bot: Option<String>,
    /// L'account collegato: l'unico a cui il bot risponde.
    pub account: Option<TelegramAccount>,
    pub pairing: Option<TelegramPairing>,
    pub pairing_ended: Option<TelegramPairingEnd>,
    pub alerts: TelegramAlerts,
    /// I permessi degli agenti si decidono anche da Telegram.
    pub remote_permissions: bool,
    /// Da Telegram si scrive anche alle sessioni aperte.
    pub remote_chat: bool,
    /// L'ultimo messaggio e' stato rifiutato: l'utente ha bloccato il bot.
    pub blocked: bool,
}
