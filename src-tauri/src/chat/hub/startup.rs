//! L'avvio della sessione nell'hub: lo stato per la chat, la risposta a un dialogo di
//! avvio e l'attesa di chi vuole scrivere. Un dialogo aperto chiude anche il terminale a
//! chi scrive da lontano (`terminal_gate`).

use super::{AfarError, ChatHub, ChatTab};
use crate::agents::{StartupKeys, StartupScreen, TerminalInput};
use crate::chat::startup::{ChatStartup, StartupProbe};
use serde::Serialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ts_rs::TS;

const READY_TIMEOUT: Duration = Duration::from_secs(20);
const READY_POLL: Duration = Duration::from_millis(100);

const NOT_READY: &str = "La sessione non è ancora pronta. Riprova tra qualche secondo.";
const DIALOG_GONE: &str = "La domanda non è più sullo schermo, o non la riconosco: rispondi nel terminale.";
const UNKNOWN_CHOICE: &str = "Risposta non prevista da questa domanda.";

/// Cosa ha fatto un passo della risposta a un dialogo di avvio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum StartupAnswer {
    /// La selezione si e' spostata: si rilegge lo schermo e si riprova.
    Moved,
    Confirmed,
}

impl ChatHub {
    /// A che punto e' l'avvio del tab, dallo schermo di `probe`. Bloccante.
    pub fn startup(&self, tab_id: &str, probe: &StartupProbe) -> ChatStartup {
        let before = self.startups.phase(tab_id);
        let phase = if self.has_started(tab_id, probe.now) {
            ChatStartup::Ready
        } else {
            self.startups.observe(tab_id, probe, self.live_tab(tab_id).is_ok())
        };
        let waits = matches!(phase, ChatStartup::Waiting { .. });
        // Solo i propri passaggi: cio' che gli hook hanno detto del terminale resta.
        if waits || matches!(before, Some(ChatStartup::Waiting { .. })) {
            self.afar.gate.set_dialog(tab_id, waits);
        }
        phase
    }

    /// La sessione accetta messaggi, adesso o gia' prima (una volta cominciata, un
    /// collegamento perso e' un errore della sessione e non piu' un avvio).
    fn has_started(&self, tab_id: &str, now: Instant) -> bool {
        if self.startups.phase(tab_id) == Some(ChatStartup::Ready) {
            return true;
        }
        let ready = self.live_tab(tab_id).is_ok_and(|tab| tab.session.ready_to_send());
        if ready {
            self.startups.set_ready(tab_id, now);
        }
        ready
    }

    /// Un passo della risposta `choice` al dialogo di avvio del tab: si rilegge lo
    /// schermo e si preme un tasto solo se il dialogo e' ancora quello. Conferma solo
    /// quando la voce selezionata sullo schermo e' quella chiesta.
    pub fn answer_startup(
        &self,
        tab_id: &str,
        probe: &StartupProbe,
        choice: &str,
        terminal: &dyn TerminalInput,
    ) -> Result<StartupAnswer, String> {
        let offered = matches!(self.startups.phase(tab_id), Some(ChatStartup::Waiting { dialog: Some(_) }));
        let dialog = match probe.read() {
            Some(StartupScreen::Dialog(dialog)) if offered => dialog,
            _ => return Err(DIALOG_GONE.to_string()),
        };
        let index = dialog.choices.iter().position(|entry| entry.id == choice).ok_or(UNKNOWN_CHOICE)?;
        match probe.dialogs.ok_or(DIALOG_GONE)?.keys(&dialog, index) {
            StartupKeys::Move(keys) => terminal.write(keys).map(|()| StartupAnswer::Moved),
            StartupKeys::Confirm(keys) => {
                terminal.write(keys)?;
                if dialog.choices[index].ends_session {
                    self.startups.declined(tab_id);
                }
                Ok(StartupAnswer::Confirmed)
            }
        }
    }

    /// La chat del tab per chi vuole scriverci. Per alcuni agenti scrivere e' premere tasti
    /// nel terminale: un dialogo di avvio li prenderebbe come risposta.
    pub(super) fn writable_tab(&self, tab_id: &str) -> Result<Arc<ChatTab>, String> {
        match self.startups.phase(tab_id) {
            Some(ChatStartup::Waiting { .. }) if !self.has_started(tab_id, Instant::now()) => {
                Err(AfarError::Dialog.to_string())
            }
            _ => self.live_tab(tab_id),
        }
    }

    /// Aspetta che la sessione accetti messaggi, prima di prendere gli allegati o scrivere.
    /// Se l'agente e' fermo nel terminale, o e' uscito, non aspetta: lo dice subito.
    pub fn wait_to_send(&self, tab_id: &str) -> Result<(), AfarError> {
        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            self.live_tab(tab_id).map_err(AfarError::Unavailable)?;
            if self.has_started(tab_id, Instant::now()) {
                return Ok(());
            }
            match self.startups.phase(tab_id) {
                Some(ChatStartup::Waiting { .. }) => return Err(AfarError::Dialog),
                Some(ChatStartup::Ended { reason }) => return Err(AfarError::Unavailable(reason)),
                _ => {}
            }
            if Instant::now() >= deadline {
                return Err(AfarError::Unavailable(NOT_READY.to_string()));
            }
            std::thread::sleep(READY_POLL);
        }
    }
}
