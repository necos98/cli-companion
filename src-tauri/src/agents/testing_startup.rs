//! Dialoghi di avvio finti. Sullo schermo: `ask <cosa>` e sotto le voci `yes` e `no`,
//! una con `> ` davanti; `gone` se l'agente e' uscito.

use super::testing::{FakeIntegration, Flaw};
use crate::agents::contracts::{
    StartupChoice, StartupContext, StartupDialog, StartupDialogs, StartupKeys, StartupScreen,
};
use std::sync::atomic::Ordering;

pub const FAKE_MOVE: &[u8] = b"j";
pub const FAKE_CONFIRM: &[u8] = b"\r";
pub const FAKE_GONE: &str = "gone";

/// Lo schermo del dialogo finto con `selected` selezionata.
pub fn fake_dialog_screen(selected: &str) -> Vec<String> {
    let entry = |id: &str| format!("{}{id}", if id == selected { "> " } else { "  " });
    vec!["ask folder".to_string(), entry("no"), entry("yes")]
}

impl StartupDialogs for FakeIntegration {
    fn read_screen(&self, screen: &[String], _ctx: &StartupContext) -> Option<StartupScreen> {
        if screen.iter().any(|line| line == FAKE_GONE) {
            return Some(StartupScreen::Ended { reason: "uscito".to_string() });
        }
        let subject = screen.first()?.strip_prefix("ask ")?.to_string();
        let choices = screen[1..]
            .iter()
            .map(|line| line.trim_start_matches(['>', ' ']))
            .map(|id| StartupChoice { id: id.to_string(), label: id.to_string(), ends_session: id == "no" })
            .collect();
        let selected = screen[1..].iter().position(|line| line.starts_with('>'))?;
        let title = "Continuare?".to_string();
        Some(StartupScreen::Dialog(StartupDialog { title, subject, explanation: String::new(), choices, selected }))
    }

    fn already_accepted(&self, _dialog: &StartupDialog, _ctx: &StartupContext) -> Option<bool> {
        self.chat.startup_checks.fetch_add(1, Ordering::SeqCst);
        *self.chat.startup_accepted.lock().unwrap()
    }

    fn keys(&self, dialog: &StartupDialog, choice: usize) -> StartupKeys {
        if dialog.selected == choice || self.flaw == Some(Flaw::StartupConfirmsAnything) {
            StartupKeys::Confirm(FAKE_CONFIRM)
        } else {
            StartupKeys::Move(FAKE_MOVE)
        }
    }
}
