//! Pulizia, all'avvio, dei dati delle funzioni tolte nella 0.32: Agents HUB,
//! connettori e segretari. L'app non li legge piu'; chi aggiorna dalla 0.31 non
//! deve trovare errori ne' perdere dati senza saperlo. Idempotente: cio' che non
//! c'e' piu' non si tocca, quindi dal secondo avvio non succede nulla.
//!
//! - `hub_settings.json`, `connectors.json` e i file `.json` di `threads/` e di
//!   `connector_state/`: copiati in un backup datato accanto all'originale
//!   (`store::preserve`, `<nome>.bak-<AAAAMMGG-OOMMSSmmm>` in UTC, al massimo 5
//!   per file), poi l'originale si cancella. Se la copia fallisce l'originale
//!   resta e si riprova al prossimo avvio. Niente avviso all'utente (non e' un
//!   file danneggiato: niente `set_aside`). Sul main thread: pochi file locali.
//! - `hub_attachments/` (gli allegati dei thread): all'avvio si guarda solo se
//!   c'e'; si svuota e si rimuove in background, perche' puo' essere grande.
//! - Portachiavi, in background e best-effort: il conto della API key dei
//!   segretari, sempre (la chiave puo' restare anche senza altri dati
//!   dell'HUB), e quelli dei segreti dei connettori (`connector-<istanza>-<slot>`,
//!   istanze lette da `connectors.json` o dai suoi backup). Un conto assente non
//!   e' un errore. Su Linux passa dal Secret Service, che puo' mancare o essere
//!   bloccato (e chiedere lo sblocco): un errore e' una riga nel log, l'avvio
//!   prosegue e si riprova al prossimo. Si fa una volta sola: quando riesce, o
//!   alla prima installazione (cartella dati vuota, nulla da togliere), si crea
//!   il marcatore vuoto `SECRETS_DONE` e il portachiavi non si tocca piu'.
//!
//! Limite noto: se `connectors.json` (e ogni suo backup) e' corrotto le istanze
//! non si leggono, quindi i segreti dei connettori restano nel portachiavi
//! (servizio `cli-companion`, si tolgono a mano) e la pulizia conta come riuscita.
//!
//! Il downgrade non e' supportato: chi torna alla 0.31 trova l'HUB vuoto. I conti
//! del portachiavi ancora in uso (`telegram::token`) hanno altri nomi e non si toccano.

use crate::secrets::{OsKeyring, SecretStore};
use crate::store::preserve;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// Impostazioni dell'Agents HUB e dei segretari.
const HUB_SETTINGS: &str = "hub_settings.json";
/// Thread dell'HUB, un file per canale.
const THREADS_DIR: &str = "threads";
/// Allegati dei messaggi dei thread.
const HUB_ATTACHMENTS_DIR: &str = "hub_attachments";
/// Istanze, regole e collegamenti dei connettori.
const CONNECTORS: &str = "connectors.json";
/// Stato (cursori) delle istanze dei connettori, un file per istanza.
const CONNECTOR_STATE_DIR: &str = "connector_state";
/// Conto della API key del provider dei segretari (servizio `cli-companion`).
const HUB_API_KEY_ACCOUNT: &str = "hub-provider-api-key";
/// Gli slot del portachiavi dei connettori della 0.31: `client_secret` e
/// `refresh_token` di Gmail, `bot_token` di Telegram. Si tolgono tutti da ogni
/// istanza: uno che non c'e' non e' un errore.
const CONNECTOR_SLOTS: [&str; 3] = ["client_secret", "refresh_token", "bot_token"];
/// Lunghezza massima dell'id di un'istanza (`con-<ms>-<n>`).
const INSTANCE_ID_MAX: usize = 64;
/// Marcatore vuoto nella cartella dati: i segreti sono gia' stati tolti (o non
/// c'era nulla da togliere) e il portachiavi non si tocca piu'.
const SECRETS_DONE: &str = "legacy_secrets_removed";

/// Cio' che resta da fare in background dopo `retire`.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Pending {
    /// La cartella degli allegati dell'HUB, se c'era: da cancellare.
    attachments: Option<PathBuf>,
    /// Conti da togliere dal portachiavi; vuoto se e' gia' stato fatto.
    accounts: Vec<String>,
}

/// Il passo all'avvio: file subito (sono pochi e locali), cartella degli
/// allegati e portachiavi in background.
pub fn run_at_startup(app: &tauri::App) {
    let dir = match crate::store::data_dir(app.handle()) {
        Ok(dir) => dir,
        Err(e) => {
            log::error!("cartella dati non disponibile, dati di HUB e connettori non ripuliti: {e}");
            return;
        }
    };
    let pending = retire(&dir, Utc::now());
    if pending != Pending::default() {
        tauri::async_runtime::spawn_blocking(move || finish(&dir, pending, &OsKeyring));
    }
}

/// Mette da parte i file di HUB e connettori nella cartella dati `dir` e
/// restituisce cio' che resta da fare in background.
pub(crate) fn retire(dir: &Path, now: DateTime<Utc>) -> Pending {
    retire_with(dir, now, &|path| fs::remove_file(path))
}

/// `retire` con la cancellazione degli originali passata da fuori: i test la
/// fanno fallire.
fn retire_with(dir: &Path, now: DateTime<Utc>, remove: &dyn Fn(&Path) -> io::Result<()>) -> Pending {
    let accounts = if dir.join(SECRETS_DONE).exists() {
        Vec::new()
    } else if is_empty_dir(dir) {
        // Prima installazione: nessun segreto di una versione precedente.
        mark_secrets_done(dir);
        Vec::new()
    } else {
        // Le istanze prima del backup: dopo `connectors.json` non c'e' piu'.
        let mut accounts = vec![HUB_API_KEY_ACCOUNT.to_string()];
        for id in connector_instances(dir) {
            accounts.extend(CONNECTOR_SLOTS.iter().map(|slot| format!("connector-{id}-{slot}")));
        }
        accounts
    };
    retire_file(dir, HUB_SETTINGS, now, remove);
    retire_json_files(&dir.join(THREADS_DIR), now, remove);
    retire_file(dir, CONNECTORS, now, remove);
    retire_json_files(&dir.join(CONNECTOR_STATE_DIR), now, remove);
    let attachments = dir.join(HUB_ATTACHMENTS_DIR);
    let attachments = fs::symlink_metadata(&attachments).is_ok().then_some(attachments);
    Pending { attachments, accounts }
}

/// Il lavoro in background: la cartella degli allegati, poi il portachiavi. Se
/// tutti i conti sono stati tolti si crea il marcatore.
pub(crate) fn finish(dir: &Path, pending: Pending, store: &dyn SecretStore) {
    if let Some(attachments) = &pending.attachments {
        remove_dir(attachments);
    }
    if !pending.accounts.is_empty() && forget_secrets(store, &pending.accounts) {
        mark_secrets_done(dir);
    }
}

/// `true` se la cartella manca o non contiene nulla.
fn is_empty_dir(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(mut entries) => entries.next().is_none(),
        Err(e) => e.kind() == ErrorKind::NotFound,
    }
}

/// Crea il marcatore `SECRETS_DONE` (e la cartella dati, se manca). Un errore
/// e' una riga nel log: al prossimo avvio si ripete la pulizia del portachiavi.
fn mark_secrets_done(dir: &Path) {
    if let Err(e) = fs::create_dir_all(dir).and_then(|()| fs::write(dir.join(SECRETS_DONE), b"")) {
        log::warn!("{SECRETS_DONE} non creato, il portachiavi si ripulisce al prossimo avvio: {e}");
    }
}

/// Gli id delle istanze dei connettori, letti da `connectors.json` e dai suoi
/// backup datati (dopo un avvio in cui il portachiavi non rispondeva resta solo
/// il backup), senza doppioni.
fn connector_instances(dir: &Path) -> Vec<String> {
    let prefix = format!("{CONNECTORS}.bak-");
    let mut backups: Vec<String> = match fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.starts_with(&prefix))
            .collect(),
        Err(_) => Vec::new(),
    };
    backups.sort();
    let mut ids: Vec<String> = Vec::new();
    for name in std::iter::once(CONNECTORS.to_string()).chain(backups) {
        for id in instances_in(&dir.join(&name)) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// Gli id delle istanze nel file (con o senza la busta di `store`). File
/// assente o illeggibile: nessuna (con una riga nel log); un id che non ha la
/// forma di un id dell'app si salta.
fn instances_in(path: &Path) -> Vec<String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            log::warn!("{name} illeggibile, segreti dei connettori non rimossi: {e}");
            return Vec::new();
        }
    };
    let value: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(e) => {
            log::warn!("{name} non valido, segreti dei connettori non rimossi: {e}");
            return Vec::new();
        }
    };
    let data = if value.get("schema_version").is_some() { &value["data"] } else { &value };
    let Some(instances) = data.get("instances").and_then(Value::as_array) else {
        return Vec::new();
    };
    instances
        .iter()
        .filter_map(|i| i.get("id").and_then(Value::as_str))
        .filter(|id| valid_instance_id(id))
        .map(str::to_string)
        .collect()
}

fn valid_instance_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= INSTANCE_ID_MAX
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Copia `dir/name` in un backup datato e cancella l'originale con `remove`.
/// Se la copia fallisce (anche perche' al posto del file c'e' una cartella)
/// l'originale resta e si riprova al prossimo avvio; se fallisce la
/// cancellazione, al prossimo avvio si fa un altro backup (`preserve` ne tiene
/// al massimo 5).
fn retire_file(dir: &Path, name: &str, now: DateTime<Utc>, remove: &dyn Fn(&Path) -> io::Result<()>) {
    let path = dir.join(name);
    if fs::symlink_metadata(&path).is_err() {
        return;
    }
    match preserve(dir, name, now) {
        Ok(backup) => match remove(&path) {
            Ok(()) => log::info!("{name}: funzione tolta nella 0.32, copia in {backup}"),
            Err(e) => log::error!("{name}: copiato in {backup} ma non eliminato: {e}"),
        },
        Err(e) => log::error!("{name}: backup non riuscito, il file resta: {e}"),
    }
}

/// `retire_file` per ogni file `.json` della cartella (i backup gia' fatti
/// finiscono in `.bak-...` e si saltano).
fn retire_json_files(dir: &Path, now: DateTime<Utc>, remove: &dyn Fn(&Path) -> io::Result<()>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return,
        Err(e) => {
            log::error!("{} illeggibile: {e}", dir.display());
            return;
        }
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort();
    for name in names {
        retire_file(dir, &name, now, remove);
    }
}

/// Svuota e rimuove la cartella; assente non e' un errore.
fn remove_dir(path: &Path) {
    match fs::remove_dir_all(path) {
        Ok(()) => log::info!("{}: funzione tolta nella 0.32, cartella rimossa", path.display()),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => log::error!("{} non rimossa: {e}", path.display()),
    }
}

/// Toglie i conti dal portachiavi; `true` se ci e' riuscito per tutti. Al primo
/// errore si ferma (il portachiavi manca o e' bloccato: gli altri fallirebbero
/// allo stesso modo, magari dopo un'attesa) con una riga nel log.
fn forget_secrets(store: &dyn SecretStore, accounts: &[String]) -> bool {
    for (done, account) in accounts.iter().enumerate() {
        if let Err(e) = store.delete(account) {
            log::warn!(
                "segreti di HUB e connettori non rimossi dal portachiavi ({} di {}), si riprova al prossimo avvio: {e}",
                accounts.len() - done,
                accounts.len()
            );
            return false;
        }
    }
    log::info!("segreti di HUB e connettori tolti dal portachiavi ({} conti)", accounts.len());
    true
}

#[cfg(test)]
mod tests;
