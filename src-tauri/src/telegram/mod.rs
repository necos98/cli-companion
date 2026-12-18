//! Collegamento con un bot Telegram personale: avvisi sulle code, pochi comandi, le
//! decisioni che l'utente prende dal telefono e, se accesa, la chat con una sessione
//! aperta, per un solo account. Spento finche'
//! l'utente non inserisce un token. Solo richieste in uscita (long polling): nessuna porta aperta, nessun
//! webhook. Sta sopra `automation`, che non lo conosce.
//!
//! Logica pura:
//! - `token`: forma del token e conto nel portachiavi; `pairing`: codice monouso;
//! - `updates`: lettura di `getUpdates`; `bot_commands`: chi e' ammesso e cosa chiede;
//! - `keyboard`: i pulsanti sotto un messaggio;
//! - `alerts`: novita' fra due viste di una board; `overview`: la coda in breve;
//! - `message`, `texts`: HTML con escape, divisione in parti, testi in italiano;
//! - `backoff`: attese dopo gli errori; `status`: cio' che l'interfaccia vede.
//!
//! Effetti:
//! - `transport`: il viaggio di una chiamata (`curl`), sostituibile nei test;
//! - `api`: metodi della Bot API e classi d'errore; `settings`: `telegram.json`;
//! - `link`: stato condiviso; `receiver`, `sender`: un giro di ricezione, un invio;
//! - `outbox`, `stop`, `session`: coda d'invio, arresto e i due thread;
//! - `actions`: cosa si decide da Telegram, la chat con le sessioni e come si esegue;
//! - `service`: le operazioni; `port`, `app`, `commands`: il confine con Tauri.

mod actions;
mod alerts;
mod api;
mod app;
mod backoff;
mod bot_commands;
mod commands;
mod keyboard;
mod link;
mod message;
mod outbox;
mod overview;
mod pairing;
mod port;
mod receiver;
mod sender;
mod service;
mod session;
mod settings;
mod status;
mod stop;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
mod texts;
mod token;
mod transport;
mod updates;

pub use app::{close, init};
pub use commands::*;
pub use service::TelegramService;
pub use settings::TelegramAlerts;
#[cfg(test)]
pub use token::TOKEN_ACCOUNT;
