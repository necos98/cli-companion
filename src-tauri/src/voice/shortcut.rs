//! La scorciatoia che vale anche con l'app in secondo piano: facoltativa, spenta di partenza.
//! Se un'altra app l'ha gia' presa lo si dice, e quella dentro l'app continua a funzionare.

use serde::Serialize;
use std::sync::{Mutex, PoisonError};
use tauri::AppHandle;
use ts_rs::TS;

/// Il nome mostrato: la stessa combinazione vale dentro l'app.
pub const SHORTCUT_LABEL: &str = "Ctrl+Maiusc+Spazio";
#[cfg(windows)]
const SHORTCUT: &str = "ctrl+shift+space";
#[cfg(windows)]
const EVENT: &str = "voice-shortcut";

/// La scorciatoia globale e' stata premuta o rilasciata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
// Altrove nessuno la manda, ma l'interfaccia ne usa il tipo.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct VoiceShortcut {
    pub pressed: bool,
}

/// Perche' la scorciatoia globale, accesa, non funziona.
#[derive(Debug, Default)]
pub struct ShortcutProblem(Mutex<Option<String>>);

impl ShortcutProblem {
    pub fn get(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set(&self, problem: Option<String>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = problem;
    }

    /// Registra o toglie la scorciatoia globale.
    pub fn apply(&self, app: &AppHandle, enabled: bool) {
        self.set(register(app, enabled).err());
    }
}

#[cfg(windows)]
fn register(app: &AppHandle, enabled: bool) -> Result<(), String> {
    use tauri::Emitter;
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

    let shortcuts = app.global_shortcut();
    let registered = shortcuts.is_registered(SHORTCUT);
    if registered == enabled {
        return Ok(());
    }
    if !enabled {
        return shortcuts.unregister(SHORTCUT).map_err(|e| format!("Scorciatoia non disattivata: {e}."));
    }
    let pressed = |app: &AppHandle, _: &_, event: tauri_plugin_global_shortcut::ShortcutEvent| {
        let payload = VoiceShortcut { pressed: event.state == ShortcutState::Pressed };
        if let Err(e) = app.emit(EVENT, payload) {
            log::warn!("scorciatoia della voce non consegnata: {e}");
        }
    };
    shortcuts.on_shortcut(SHORTCUT, pressed).map_err(|e| {
        log::info!("scorciatoia globale non registrata: {e}");
        format!("{SHORTCUT_LABEL} è già usata da un'altra app: qui funziona solo con cli-companion in primo piano.")
    })
}

#[cfg(not(windows))]
fn register(_: &AppHandle, enabled: bool) -> Result<(), String> {
    if enabled {
        return Err("La scorciatoia globale funziona solo su Windows.".to_string());
    }
    Ok(())
}

/// Il plugin delle scorciatoie: serve solo dove la voce funziona.
#[cfg(windows)]
pub fn install(app: &AppHandle) -> Result<(), String> {
    app.plugin(tauri_plugin_global_shortcut::Builder::new().build()).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn install(_: &AppHandle) -> Result<(), String> {
    Ok(())
}
