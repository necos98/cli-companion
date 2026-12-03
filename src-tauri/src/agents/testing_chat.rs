//! Chat finta: lo stato condiviso fra `FakeIntegration` e i test, che pilotano
//! la sorgente (eventi dal sink catturato) e osservano i comandi ricevuti.

use crate::agents::contracts::{ChatBridge, ChatContext, ChatSession, ChatSink};
use crate::chat::{ChatCommand, ChatEvent, ChatFeatures, ChatItem};
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Cio' che la chat finta ricorda. Tutti i campi sono condivisi con le sessioni
/// aperte, quindi i test li leggono dopo ogni passo.
#[derive(Debug)]
pub struct FakeChat {
    /// Il sink ricevuto dall'ultima apertura.
    sink: Mutex<Option<ChatSink>>,
    /// Comandi ricevuti dalle sessioni, in ordine.
    pub commands: Mutex<Vec<ChatCommand>>,
    /// Frame degli hook ricevuti da `on_frame`, in ordine.
    pub frames: Mutex<Vec<Value>>,
    /// Il `transcript_path` del contesto dell'ultima apertura.
    pub opened_transcript: Mutex<Option<String>>,
    /// Elementi restituiti da `snapshot()`.
    pub items: Mutex<Vec<ChatItem>>,
    /// Funzioni dichiarate da `features()`.
    pub features: Mutex<ChatFeatures>,
    /// Errore restituito dai comandi, se impostato.
    pub send_error: Mutex<Option<String>>,
    /// Errore restituito da `snapshot()`, se impostato.
    pub snapshot_error: Mutex<Option<String>>,
    /// Quante volte e' stata aperta una sessione.
    pub opens: AtomicUsize,
    /// Quante volte e' stata chiusa una sessione.
    pub closes: AtomicUsize,
}

impl Default for FakeChat {
    fn default() -> Self {
        Self {
            sink: Mutex::default(),
            commands: Mutex::default(),
            frames: Mutex::default(),
            opened_transcript: Mutex::default(),
            items: Mutex::default(),
            features: Mutex::new(ChatFeatures { permission_reply: true, interrupt: true }),
            send_error: Mutex::default(),
            snapshot_error: Mutex::default(),
            opens: AtomicUsize::new(0),
            closes: AtomicUsize::new(0),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().expect("lock avvelenato nel test")
}

impl FakeChat {
    /// Invia un evento come farebbe l'adattatore dal suo thread.
    pub fn emit(&self, event: ChatEvent) {
        let sink = lock(&self.sink).clone().expect("chat non ancora aperta");
        sink.emit(event);
    }

    pub fn received(&self) -> Vec<ChatCommand> {
        lock(&self.commands).clone()
    }

    pub fn received_frames(&self) -> Vec<Value> {
        lock(&self.frames).clone()
    }

    pub fn opened_transcript(&self) -> Option<String> {
        lock(&self.opened_transcript).clone()
    }

    pub fn open_count(&self) -> usize {
        self.opens.load(Ordering::SeqCst)
    }

    pub fn close_count(&self) -> usize {
        self.closes.load(Ordering::SeqCst)
    }
}

struct FakeSession(Arc<FakeChat>);

impl ChatSession for FakeSession {
    fn snapshot(&self) -> Result<Vec<ChatItem>, String> {
        if let Some(error) = lock(&self.0.snapshot_error).clone() {
            return Err(error);
        }
        Ok(lock(&self.0.items).clone())
    }

    fn send(&self, command: ChatCommand) -> Result<(), String> {
        if let Some(error) = lock(&self.0.send_error).clone() {
            return Err(error);
        }
        lock(&self.0.commands).push(command);
        Ok(())
    }

    fn on_frame(&self, frame: &Value) {
        lock(&self.0.frames).push(frame.clone());
    }

    fn close(&self) {
        self.0.closes.fetch_add(1, Ordering::SeqCst);
    }
}

impl ChatBridge for super::testing::FakeIntegration {
    fn features(&self) -> ChatFeatures {
        *lock(&self.chat.features)
    }

    /// Il frame e' il JSON dello stdin, se e' un JSON.
    fn hook_frame(&self, raw: &str) -> Option<Value> {
        serde_json::from_str(raw).ok()
    }

    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String> {
        *lock(&self.chat.opened_transcript) = ctx.transcript_path;
        *lock(&self.chat.sink) = Some(sink);
        self.chat.opens.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeSession(Arc::clone(&self.chat))))
    }
}
