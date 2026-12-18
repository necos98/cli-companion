//! Contratto dei dialoghi di avvio: cio' che un agente chiede nel suo terminale
//! prima di cominciare la sessione, quando nessun hook puo' ancora dirlo. Il core
//! legge lo schermo del terminale e lo passa all'agente, che riconosce i suoi
//! dialoghi e sa con quali tasti si risponde. Cio' che l'agente non riconosce con
//! certezza resta nel terminale, dove risponde l'utente.

use crate::platform::Target;
use serde::Serialize;
use ts_rs::TS;

/// Il terminale in cui e' partito l'agente.
#[derive(Debug, Clone, Copy)]
pub struct StartupContext<'a> {
    pub target: &'a Target,
    /// Cartella di partenza del terminale, nel formato del target.
    pub dir: &'a str,
}

/// Una risposta possibile, nell'ordine in cui il dialogo la mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct StartupChoice {
    pub id: String,
    pub label: String,
    /// Con questa risposta l'agente esce senza cominciare la sessione.
    pub ends_session: bool,
}

/// Un dialogo riconosciuto, con le parole dell'app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct StartupDialog {
    pub title: String,
    /// Cio' di cui si decide (es. il percorso di una cartella), per intero.
    pub subject: String,
    /// Cosa comporta accettare.
    pub explanation: String,
    pub choices: Vec<StartupChoice>,
    /// Indice in `choices` della voce selezionata adesso sullo schermo.
    #[serde(skip)]
    pub selected: usize,
}

/// Cosa dice lo schermo di un agente che non ha ancora cominciato la sessione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupScreen {
    Dialog(StartupDialog),
    /// L'agente e' uscito senza cominciare: il motivo, per l'utente.
    Ended {
        reason: String,
    },
}

/// Il prossimo passo per dare una risposta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupKeys {
    /// Sposta la selezione di un posto: la risposta non e' ancora data.
    Move(&'static [u8]),
    /// Conferma la voce selezionata, che e' quella richiesta.
    Confirm(&'static [u8]),
}

/// Dialoghi di avvio di un agente.
pub trait StartupDialogs: Sync {
    /// Legge lo schermo (una voce per riga, dall'alto). Pura. `None` se non c'e'
    /// nulla di riconosciuto con certezza: un dialogo e' tale solo se e' ancora
    /// aperto, cioe' l'ultima cosa sullo schermo, con una sola voce selezionata.
    fn read_screen(&self, screen: &[String], ctx: &StartupContext) -> Option<StartupScreen>;

    /// L'agente ha gia' registrato una risposta positiva a `dialog`, secondo i
    /// suoi file? `None` = non si sa. Puo' bloccare (disco, WSL). Solo lettura.
    fn already_accepted(&self, dialog: &StartupDialog, ctx: &StartupContext) -> Option<bool>;

    /// I tasti per avvicinarsi alla voce `choice` (indice in `dialog.choices`).
    fn keys(&self, dialog: &StartupDialog, choice: usize) -> StartupKeys;
}
