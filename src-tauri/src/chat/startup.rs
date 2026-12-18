//! L'avvio di una sessione visto dalla chat: finche' l'agente non e' pronto puo' essere
//! fermo su un dialogo nel suo terminale, e nessun hook lo dice. Il frontend, che ha lo
//! schermo, lo passa qui a intervalli brevi; qui si decide se l'agente parte, aspetta o e'
//! uscito. Cio' che l'agente riconosce e' un dialogo a cui si risponde dalla chat
//! (`StartupDialogs`); il resto si capisce dal tempo.
//!
//! Dello schermo si ricorda solo un'impronta: il testo non si conserva e non va nei log.

use crate::agents::{StartupContext, StartupDialog, StartupDialogs, StartupScreen};
use serde::Serialize;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use ts_rs::TS;

/// Un avvio regolare finisce prima. Passato questo tempo, uno schermo fermo e' un'attesa...
const STALL_AFTER: Duration = Duration::from_secs(8);
/// ...se non cambia da almeno tanto.
const QUIET_FOR: Duration = Duration::from_millis(1500);
/// Passato questo tempo e' un'attesa anche se lo schermo si muove (un dialogo animato).
const STALL_ANYWAY_AFTER: Duration = Duration::from_secs(20);

/// Motivo di una sessione finita con la risposta dell'utente, se l'agente non ne da' uno.
const DECLINED: &str = "hai scelto di non continuare.";

/// A che punto e' l'avvio, per la chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum ChatStartup {
    /// La sessione accetta messaggi.
    Ready,
    Starting,
    /// L'agente aspetta una risposta nel terminale; con `dialog` la si da' dalla chat.
    Waiting {
        dialog: Option<StartupDialog>,
    },
    /// L'agente e' uscito senza cominciare la sessione.
    Ended {
        reason: String,
    },
}

/// Cio' che si osserva di un avvio in un istante.
pub struct StartupProbe<'a> {
    pub screen: &'a [String],
    pub dialogs: Option<&'a dyn StartupDialogs>,
    pub ctx: StartupContext<'a>,
    pub now: Instant,
}

impl StartupProbe<'_> {
    pub fn read(&self) -> Option<StartupScreen> {
        self.dialogs?.read_screen(self.screen, &self.ctx)
    }

    fn fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.screen.hash(&mut hasher);
        hasher.finish()
    }
}

/// Un avvio in corso, o finito bene (`Ready` non si dimentica: una sessione cominciata
/// che perde il collegamento non e' un avvio).
struct Launch {
    phase: ChatStartup,
    since: Instant,
    screen: u64,
    changed_at: Instant,
    /// `already_accepted` si chiede una volta per dialogo, non a ogni osservazione.
    accepted: Option<(String, bool)>,
    declined: bool,
}

impl Launch {
    fn new(now: Instant) -> Self {
        Self { phase: ChatStartup::Starting, since: now, screen: 0, changed_at: now, accepted: None, declined: false }
    }

    fn has_dialog(&self) -> bool {
        matches!(self.phase, ChatStartup::Waiting { dialog: Some(_) })
    }

    fn watch_screen(&mut self, screen: u64, now: Instant) {
        if self.screen != screen {
            self.screen = screen;
            self.changed_at = now;
        }
    }

    fn is_stalled(&self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.since);
        let quiet = now.saturating_duration_since(self.changed_at) >= QUIET_FOR;
        elapsed >= STALL_ANYWAY_AFTER || (elapsed >= STALL_AFTER && quiet)
    }

    /// La fase senza un dialogo riconosciuto. `judged`: la chat e' aperta, quindi si sa
    /// che la sessione non e' pronta; altrimenti il tempo non dice nulla.
    fn without_dialog(&mut self, judged: bool, now: Instant) -> ChatStartup {
        if self.has_dialog() {
            if self.declined {
                return ChatStartup::Ended { reason: DECLINED.to_string() };
            }
            // Risposto: l'agente riparte da qui.
            self.since = now;
            return ChatStartup::Starting;
        }
        let settled = matches!(self.phase, ChatStartup::Waiting { .. } | ChatStartup::Ended { .. });
        if !settled && judged && self.is_stalled(now) {
            return ChatStartup::Waiting { dialog: None };
        }
        self.phase.clone()
    }
}

#[derive(Default)]
pub(super) struct StartupDesk {
    tabs: Mutex<HashMap<String, Launch>>,
}

impl StartupDesk {
    fn tabs(&self) -> MutexGuard<'_, HashMap<String, Launch>> {
        self.tabs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn phase(&self, tab_id: &str) -> Option<ChatStartup> {
        self.tabs().get(tab_id).map(|launch| launch.phase.clone())
    }

    pub fn set_ready(&self, tab_id: &str, now: Instant) {
        self.tabs().entry(tab_id.to_string()).or_insert_with(|| Launch::new(now)).phase = ChatStartup::Ready;
    }

    /// L'utente ha confermato una risposta che fa uscire l'agente.
    pub fn declined(&self, tab_id: &str) {
        if let Some(launch) = self.tabs().get_mut(tab_id) {
            launch.declined = true;
        }
    }

    /// L'agente si e' fatto sentire: un'attesa precedente non vale piu'.
    pub fn restart(&self, tab_id: &str) {
        let mut tabs = self.tabs();
        if tabs.get(tab_id).is_some_and(|launch| launch.phase != ChatStartup::Ready) {
            tabs.remove(tab_id);
        }
    }

    pub fn forget(&self, tab_id: &str) {
        self.tabs().remove(tab_id);
    }

    /// Aggiorna l'avvio di una sessione non ancora pronta. Puo' bloccare (l'agente legge
    /// i suoi file), senza lock in mano.
    pub fn observe(&self, tab_id: &str, probe: &StartupProbe, judged: bool) -> ChatStartup {
        let found = match probe.read() {
            Some(StartupScreen::Dialog(dialog)) if self.is_stale(tab_id, &dialog, probe) => None,
            found => found,
        };
        let mut tabs = self.tabs();
        let launch = tabs.entry(tab_id.to_string()).or_insert_with(|| Launch::new(probe.now));
        launch.watch_screen(probe.fingerprint(), probe.now);
        launch.phase = match found {
            Some(StartupScreen::Dialog(dialog)) => {
                // Un dialogo ricomparso dopo l'uscita e' di un nuovo avvio.
                launch.declined &= launch.has_dialog();
                ChatStartup::Waiting { dialog: Some(dialog) }
            }
            Some(StartupScreen::Ended { reason }) => ChatStartup::Ended { reason },
            None => launch.without_dialog(judged, probe.now),
        };
        launch.phase.clone()
    }

    /// L'agente ha gia' registrato la risposta: cio' che si legge non e' un dialogo aperto.
    fn is_stale(&self, tab_id: &str, dialog: &StartupDialog, probe: &StartupProbe) -> bool {
        let known = self.tabs().get(tab_id).and_then(|launch| launch.accepted.clone());
        if let Some((_, accepted)) = known.filter(|(subject, _)| *subject == dialog.subject) {
            return accepted;
        }
        let accepted =
            probe.dialogs.and_then(|dialogs| dialogs.already_accepted(dialog, &probe.ctx)).unwrap_or_default();
        self.tabs().entry(tab_id.to_string()).or_insert_with(|| Launch::new(probe.now)).accepted =
            Some((dialog.subject.clone(), accepted));
        accepted
    }
}
