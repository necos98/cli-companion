//! Cio' che l'assistente chiede al resto dell'app, oltre a comandare code e sessioni
//! (`AppControl`). L'app vera e' `TauriControl` (`app`), i test usano un finto.

use super::events::AssistantEvent;
use super::ui::{AssistantUiAction, AssistantUiReply};
use crate::agents::AssistantRuntime;
use crate::automation::SessionCredential;
use crate::chat::{OpenSession, Reading};
use crate::control::{AppControl, WorkspaceBoard};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

/// L'agente che risponde.
#[derive(Clone, Copy)]
pub struct Agent {
    pub id: &'static str,
    pub name: &'static str,
    pub runtime: &'static dyn AssistantRuntime,
}

/// Il programma dell'agente, per spiegare una sessione che non parte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installation {
    Missing,
    /// La versione non sa fare da assistente.
    Outdated,
    Suitable,
}

/// Chi riceve cio' che il processo scrive.
pub trait ProcessSink: Send + Sync {
    fn line(&self, line: &str);
    /// Il processo e' finito; `stderr`: la coda di cio' che ha scritto.
    fn ended(&self, stderr: &str);
}

/// Il processo di una sessione.
pub trait AssistantProcess: Send + Sync {
    /// Comincia a leggerne l'uscita, da altri thread.
    fn listen(&self, sink: Arc<dyn ProcessSink>);
    /// Mette una riga in coda verso il processo: non blocca.
    fn send(&self, line: String);
    /// Lo termina con tutti i suoi figli. Bloccante.
    fn kill(&self);
    /// Gli lascia il tempo di eseguire le ultime righe, poi lo termina. Bloccante.
    fn dismiss(&self, farewell: Vec<String>);
}

pub trait AssistantPort: AppControl {
    /// L'utente ha acconsentito all'uso con l'agente di adesso.
    fn is_enabled(&self) -> bool;
    fn save_enabled(&self, enabled: bool) -> Result<(), String>;

    /// L'agente che fa da assistente; `None` se nessuno attivo lo sa fare.
    fn agent(&self) -> Option<Agent>;
    /// Il programma dell'agente su questo PC. Bloccante.
    fn installation(&self, agent: &Agent) -> Installation;
    fn credential(&self) -> Result<SessionCredential, String>;
    /// La cartella dell'assistente, gia' creata.
    fn files_dir(&self) -> Result<PathBuf, String>;
    /// L'eseguibile dell'app.
    fn exe(&self) -> Result<String, String>;
    fn spawn(&self, command: Command) -> Result<Arc<dyn AssistantProcess>, String>;

    /// I workspace archiviati, con la loro coda ferma: `boards` e `board` non li danno.
    fn archived_boards(&self) -> Vec<WorkspaceBoard>;

    /// La conversazione di una sessione com'e' adesso.
    fn read_session(&self, session: &OpenSession) -> Result<Reading, String>;
    /// Chiede all'interfaccia e ne aspetta l'esito; l'errore e' in italiano. Bloccante.
    fn ask_ui(&self, action: AssistantUiAction) -> Result<AssistantUiReply, String>;
    fn publish(&self, event: &AssistantEvent);

    /// Esegue `job` dopo `delay`, su un altro thread.
    fn defer(&self, delay: Duration, job: Box<dyn FnOnce() + Send>);
    /// Adesso, in millisecondi.
    fn now(&self) -> i64;
}
