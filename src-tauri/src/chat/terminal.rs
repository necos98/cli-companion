//! Il terminale di un tab offerto all'adattatore della chat (`TerminalInput`):
//! le scritture vanno nel pty come se l'utente le digitasse, con gli stessi
//! effetti di `pty_write` sull'automazione.

use super::hub::ChatHub;
use crate::agents::TerminalInput;
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub(super) struct TabTerminal {
    pub app: AppHandle,
    pub tab_id: String,
}

/// Scrive `data` nel tab. Un Invio dato a un worker che aspettava l'utente vuol
/// dire che ha risposto: l'automazione lo viene a sapere, fuori dal thread
/// chiamante perche' prende i suoi lock (come fa `pty_write`).
fn write(app: &AppHandle, tab_id: &str, data: &[u8]) -> Result<(), String> {
    if data.contains(&b'\r') {
        let (app, tab_id) = (app.clone(), tab_id.to_string());
        tauri::async_runtime::spawn_blocking(move || crate::automation::user_input(&app, &tab_id));
    }
    super::on_terminal_input(app, tab_id);
    crate::pty::write_to_tab(app, tab_id, data)
}

impl TerminalInput for TabTerminal {
    fn write(&self, data: &[u8]) -> Result<(), String> {
        write(&self.app, &self.tab_id, data)
    }

    fn write_after(&self, delay: Duration, data: Vec<u8>) {
        let (app, tab_id) = (self.app.clone(), self.tab_id.clone());
        // Un permesso chiesto nel frattempo aspetta che la scrittura sia arrivata.
        let pending = app.state::<ChatHub>().pending_write(&tab_id);
        crate::automation::defer(
            delay,
            Box::new(move || {
                let _pending = pending;
                if let Err(e) = write(&app, &tab_id, &data) {
                    log::warn!("chat: scrittura differita non riuscita nel tab {tab_id}: {e}");
                }
            }),
        );
    }
}
