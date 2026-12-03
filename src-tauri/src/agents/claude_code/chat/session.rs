//! La chat di un tab di Claude Code: invia i messaggi e i tasti al terminale e
//! mostra la conversazione ricostruita dagli hook (`ChatMirror`) sopra la
//! storia del transcript.

use super::frame::HookFrame;
use super::mapping::ChatMirror;
use super::transcript_file::read_history;
use crate::agents::{ChatContext, ChatSession, ChatSink, TerminalInput};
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
}

pub(super) struct ClaudeChat {
    sink: ChatSink,
    terminal: Arc<dyn TerminalInput>,
    target: Target,
    transcript_path: Option<String>,
    inner: Mutex<Inner>,
}

impl ClaudeChat {
    pub fn new(ctx: ChatContext, sink: ChatSink) -> Self {
        Self {
            sink,
            terminal: ctx.terminal,
            target: ctx.target,
            transcript_path: ctx.transcript_path,
            inner: Mutex::new(Inner { mirror: ChatMirror::default(), closed: false, last_interrupt: None }),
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
        self.inner().mirror.sent_from_chat(&clean);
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
        let Some(path) = &self.transcript_path else { return Ok(Vec::new()) };
        let items = match read_history(&self.target, path) {
            Ok(items) => items,
            Err(e) => {
                log::warn!("chat: storia non leggibile: {e}");
                vec![ChatItem::Notice {
                    id: HISTORY_NOTICE_ID.to_string(),
                    level: NoticeLevel::Warn,
                    text: HISTORY_UNREADABLE.to_string(),
                }]
            }
        };
        self.inner().mirror.seed(&items);
        Ok(items)
    }

    fn send(&self, command: ChatCommand) -> Result<(), String> {
        match command {
            ChatCommand::Send { text } => self.send_text(&text),
            ChatCommand::Interrupt => self.interrupt_at(Instant::now()),
            // Le card di permesso le crea e le risolve l'hub, tramite l'hook.
            ChatCommand::ReplyPermission { .. } => {
                Err("Questa richiesta di permesso non si puo' rispondere dalla chat".to_string())
            }
        }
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

    fn close(&self) {
        self.inner().closed = true;
    }
}
