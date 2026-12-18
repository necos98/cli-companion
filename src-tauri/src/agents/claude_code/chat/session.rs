//! La chat di un tab di Claude Code: invia i messaggi e i tasti al terminale e
//! mostra la conversazione ricostruita dagli hook (`ChatMirror`) sopra la
//! storia del transcript.

use super::frame::HookFrame;
use super::mapping::ChatMirror;
use super::outcomes;
use super::transcript_file::read_history;
use crate::agents::{ChatContext, ChatSession, ChatSink, Effort, TerminalInput};
use crate::chat::{ChatCommand, ChatEvent, ChatItem, NoticeLevel};
use crate::platform::Target;
use crate::pty::keys::{paste, sanitize, SUBMIT_DELAY};
use serde::Deserialize;
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Caratteri di un messaggio dalla chat (sotto il tetto in byte dell'hub).
const MAX_SEND_CHARS: usize = 8000;
/// Esc.
const ESCAPE: &[u8] = b"\x1b";
/// Un secondo Esc a ridosso del primo apre il menu di ritorno indietro di Claude Code.
const INTERRUPT_MIN_GAP: Duration = Duration::from_millis(1500);
const HISTORY_NOTICE_ID: &str = "notice:history";
const HISTORY_UNREADABLE: &str = "Storia della conversazione non leggibile: la chat mostra i messaggi da adesso";

struct Inner {
    mirror: ChatMirror,
    closed: bool,
    last_interrupt: Option<Instant>,
    /// Transcript della sessione, come path visto dall'agente; arriva dall'hook
    /// `SessionStart` e puo' mancare all'apertura (tab ripristinato).
    transcript_path: Option<String>,
    /// Il transcript gia' letto nella chat: evita di rileggerlo e riemettere la
    /// storia a ogni hook che ripete lo stesso path.
    loaded_transcript: Option<String>,
}

pub(super) struct ClaudeChat {
    sink: ChatSink,
    terminal: Arc<dyn TerminalInput>,
    target: Target,
    inner: Mutex<Inner>,
}

impl ClaudeChat {
    pub fn new(ctx: ChatContext, sink: ChatSink) -> Self {
        Self {
            sink,
            terminal: ctx.terminal,
            target: ctx.target,
            inner: Mutex::new(Inner {
                mirror: ChatMirror::default(),
                closed: false,
                last_interrupt: None,
                transcript_path: ctx.transcript_path,
                loaded_transcript: None,
            }),
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Gli eventi si inviano col lock in mano: e' cio' che ne mantiene l'ordine
    /// fra i thread degli hook.
    fn emit_all(&self, events: Vec<ChatEvent>) {
        events.into_iter().for_each(|event| self.sink.emit(event));
    }

    fn send_text(&self, text: &str) -> Result<(), String> {
        let clean = sanitize(text);
        if clean.is_empty() {
            return Err("Il messaggio e' vuoto".to_string());
        }
        if clean.chars().count() > MAX_SEND_CHARS {
            return Err(format!("Il messaggio e' troppo lungo (massimo {MAX_SEND_CHARS} caratteri)"));
        }
        let keys = paste(&clean);
        self.terminal.write(&keys.text)?;
        {
            let mut inner = self.inner();
            let events = inner.mirror.sent_from_chat(&clean);
            self.emit_all(events);
        }
        self.terminal.write_after(SUBMIT_DELAY, keys.submit);
        Ok(())
    }

    /// Un comando del terminale (`/model opus`): incollato e confermato come un
    /// messaggio, ma senza finire fra quelli inviati dalla chat. Solo con l'agente
    /// al prompt: durante un turno (o con un permesso aperto, che e' dentro un turno)
    /// il TUI mostra un dialogo o una bozza e il testo incollato finirebbe nel posto sbagliato.
    /// `what` e' l'oggetto del cambio, per il messaggio all'utente.
    fn run_command(&self, command: &str, what: &str) -> Result<(), String> {
        if self.inner().mirror.turn_open() {
            return Err(format!("Aspetta la fine del turno per cambiare {what}"));
        }
        let keys = paste(&sanitize(command));
        self.terminal.write(&keys.text)?;
        self.terminal.write_after(SUBMIT_DELAY, keys.submit);
        Ok(())
    }

    /// Esc, al piu' una volta ogni `INTERRUPT_MIN_GAP`: `now` e' l'istante della richiesta.
    pub(super) fn interrupt_at(&self, now: Instant) -> Result<(), String> {
        let mut inner = self.inner();
        if inner.last_interrupt.is_some_and(|last| now.saturating_duration_since(last) < INTERRUPT_MIN_GAP) {
            return Ok(());
        }
        self.terminal.write(ESCAPE)?;
        inner.last_interrupt = Some(now);
        let events = inner.mirror.interrupted();
        self.emit_all(events);
        Ok(())
    }
}

impl ChatSession for ClaudeChat {
    fn snapshot(&self) -> Result<Vec<ChatItem>, String> {
        let mut inner = self.inner();
        let Some(path) = inner.transcript_path.clone() else { return Ok(Vec::new()) };
        let items = match read_history(&self.target, &path) {
            Ok(items) => {
                inner.loaded_transcript = Some(path);
                items
            }
            Err(e) => {
                log::warn!("chat: storia non leggibile: {e}");
                vec![ChatItem::Notice {
                    id: HISTORY_NOTICE_ID.to_string(),
                    level: NoticeLevel::Warn,
                    text: HISTORY_UNREADABLE.to_string(),
                }]
            }
        };
        inner.mirror.seed(&items);
        Ok(items)
    }

    fn ready_to_send(&self) -> bool {
        self.inner().transcript_path.is_some()
    }

    fn send(&self, command: ChatCommand) -> Result<(), String> {
        match command {
            ChatCommand::Send { text } => self.send_text(&text),
            ChatCommand::Interrupt => self.interrupt_at(Instant::now()),
            // Le card di permesso le crea e le risolve l'hub, tramite l'hook.
            ChatCommand::ReplyPermission { .. } => {
                Err("Questa richiesta di permesso non si puo' rispondere dalla chat".to_string())
            }
            // Come i permessi: senza un hook in attesa la domanda e' del terminale.
            ChatCommand::ReplyQuestion { .. } => {
                Err("A questa domanda si risponde dal riquadro del terminale".to_string())
            }
        }
    }

    /// `/model <nome>`: il nome e' gia' validato dal `ModelCatalog` (una sola parola sicura).
    fn set_model(&self, model: &str) -> Result<(), String> {
        if model.is_empty() || model.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("Nome del modello non valido".to_string());
        }
        self.run_command(&format!("/model {model}"), "modello")
    }

    /// `/effort <livello>`, con il vocabolario del core (lo stesso di `--effort`).
    fn set_effort(&self, effort: Effort) -> Result<(), String> {
        self.run_command(&format!("/effort {}", effort.as_str()), "ragionamento")
    }

    fn on_frame(&self, frame: &Value) {
        let Ok(frame) = HookFrame::deserialize(frame) else { return };
        let mut inner = self.inner();
        if inner.closed {
            return;
        }
        let events = inner.mirror.apply(frame);
        self.emit_all(events);
    }

    /// Il transcript indicato da un hook arrivato dopo l'apertura: se e' nuovo
    /// (o mancava all'apertura) si rilegge la storia e la si rimanda come
    /// `Snapshot`. La lettura avviene sotto il lock del mirror, cosi' nessun
    /// frame si interpone fra la lettura e l'emissione.
    fn on_transcript(&self, path: &str) {
        let mut inner = self.inner();
        if inner.closed {
            return;
        }
        inner.transcript_path = Some(path.to_string());
        if inner.loaded_transcript.as_deref() == Some(path) {
            return;
        }
        let items = match read_history(&self.target, path) {
            Ok(items) => items,
            Err(e) => {
                log::warn!("chat: storia non leggibile dopo l'hook: {e}");
                return;
            }
        };
        inner.mirror.seed(&items);
        inner.loaded_transcript = Some(path.to_string());
        self.sink.emit(ChatEvent::Snapshot { items });
    }

    /// Un rifiuto dato nel terminale non fa scattare nessun hook, ma finisce nel transcript.
    fn has_outcome(&self, call: &str) -> bool {
        let path = self.inner().transcript_path.clone();
        path.is_some_and(|path| outcomes::has_outcome(&self.target, &path, call))
    }

    fn close(&self) {
        self.inner().closed = true;
    }
}
