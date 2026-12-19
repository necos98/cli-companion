//! La scrittura di un import: tutta, o niente.

use super::backup::Backup;
use super::config::{AppState, Stores};
use super::merge::Merged;
use crate::store::JsonStore;
use crate::telegram::TelegramAlerts;
use crate::{notify_sounds, schedule, user_skills};
use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::path::{Path, PathBuf};

const CHANGED: &str = "la configurazione è cambiata nel frattempo: riprova";

/// Dove si scrive.
pub(super) struct Destination<'a> {
    pub dir: &'a Path,
    pub stores: &'a Stores<'a>,
    /// Salva gli avvisi scelti per Telegram, che appartengono al suo servizio.
    pub set_telegram_alerts: &'a dyn Fn(TelegramAlerts) -> Result<(), String>,
}

/// Scrive `merged`, calcolato da `current`. Se un passo fallisce la configurazione torna quella di
/// prima, su disco e in memoria. Risponde con la cartella della copia di sicurezza. Le fasce orarie
/// si salvano soltanto: in memoria le pubblica chi chiama, a cose fatte.
pub(super) fn apply(
    destination: &Destination,
    current: &AppState,
    merged: &Merged,
    now: DateTime<Utc>,
) -> Result<PathBuf, String> {
    let backup = Backup::create(destination.dir, now)?;
    // Gli avvisi di Telegram non stanno nella copia: per ultimi, cosi' dopo di loro niente puo' fallire.
    let alerts = || merged.telegram_alerts.map_or(Ok(()), |alerts| (destination.set_telegram_alerts)(alerts));
    let written = write(destination, current, merged).and_then(|()| backup.finish()).and_then(|()| alerts());
    let Err(error) = written else { return Ok(backup.folder().to_path_buf()) };

    log::warn!("import non riuscito, ripristino della configurazione");
    let restored = backup.restore().map_err(|e| e.to_string());
    destination.stores.reload(destination.dir);
    match restored.and_then(|()| backup.finish()) {
        Ok(()) => Err(format!("Import non riuscito, la configurazione è quella di prima: {error}")),
        // Il segno resta: ci riprova il prossimo avvio.
        Err(e) => Err(format!(
            "Import non riuscito ({error}) e ripristino non completo ({e}): riavvia l'app per completarlo. La copia \
             è in {}",
            backup.folder().display()
        )),
    }
}

fn write(to: &Destination, current: &AppState, merged: &Merged) -> Result<(), String> {
    let (dir, stores, next) = (to.dir, to.stores, &merged.next);
    if let Some(sounds) = &merged.sounds {
        notify_sounds::write_custom(dir, sounds)?;
    }
    let skills = user_skills::store_dir(dir);
    for skill in &merged.skills {
        // Il testo dell'errore e' in inglese, per il modello.
        user_skills::save(&skills, skill).map_err(|_| format!("skill “{}” non salvata", skill.name))?;
    }
    swap(stores.integrations, dir, &current.integrations, &next.integrations)?;
    swap(stores.bots, dir, &current.bots, &next.bots)?;
    swap(stores.workspace_defaults, dir, &current.workspace_defaults, &next.workspace_defaults)?;
    swap(stores.launch_settings, dir, &current.launch_settings, &next.launch_settings)?;
    swap(stores.notify_sounds, dir, &current.notify_sounds, &next.notify_sounds)?;
    swap(stores.dictation, dir, &current.dictation, &next.dictation)?;
    swap(stores.voice, dir, &current.voice, &next.voice)?;
    swap(stores.headroom, dir, &current.headroom, &next.headroom)?;
    swap(stores.search_folders, dir, &current.search_folders, &next.search_folders)?;
    swap(stores.workspaces, dir, &current.workspaces, &next.workspaces)?;
    swap(stores.pending, dir, &current.pending, &next.pending)?;
    if current.schedule != next.schedule {
        schedule::save_schedule(dir, &next.schedule)?;
    }
    Ok(())
}

/// Sostituisce il contenuto di uno store, se e' ancora quello su cui si e' deciso.
fn swap<T>(store: &JsonStore<T>, dir: &Path, expected: &T, next: &T) -> Result<(), String>
where
    T: Serialize + DeserializeOwned + Default + Clone + PartialEq,
{
    if expected == next {
        return Ok(());
    }
    store.update(dir, |value| {
        if value != expected {
            return Err(CHANGED.to_string());
        }
        *value = next.clone();
        Ok(())
    })?;
    Ok(())
}

impl Stores<'_> {
    /// Rilegge ogni file, per esempio dopo un ripristino.
    pub(super) fn reload(&self, dir: &Path) {
        self.workspaces.load(dir);
        self.pending.load(dir);
        self.workspace_defaults.load(dir);
        self.launch_settings.load(dir);
        self.bots.load(dir);
        self.integrations.load(dir);
        self.notify_sounds.load(dir);
        self.dictation.load(dir);
        self.voice.load(dir);
        self.headroom.load(dir);
        self.search_folders.load(dir);
    }
}
