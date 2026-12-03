//! Contratto della chat: la sessione di un tab mostrata come conversazione.
//! L'adattatore traduce la sorgente dell'agente (hook, trascrizione, server
//! locale) in `ChatEvent`; il core li normalizza e li inoltra al frontend.

use crate::chat::{ChatCommand, ChatEvent, ChatFeatures, ChatItem};
use crate::platform::Target;
use std::fmt;
use std::sync::Arc;

/// Contesto del tab la cui sessione e' mostrata come chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatContext {
    pub tab_id: String,
    pub target: Target,
}

/// Dove l'adattatore invia gli eventi. Si puo' chiamare da qualunque thread e
/// si puo' clonare.
#[derive(Clone)]
#[cfg_attr(not(test), expect(dead_code, reason = "nessun adattatore emette ancora eventi"))]
pub struct ChatSink(Arc<dyn Fn(ChatEvent) + Send + Sync>);

impl ChatSink {
    pub fn new(f: impl Fn(ChatEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "nessun adattatore emette ancora eventi"))]
    pub fn emit(&self, event: ChatEvent) {
        (self.0)(event);
    }
}

impl fmt::Debug for ChatSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChatSink")
    }
}

/// Apertura della chat di un tab.
pub trait ChatBridge: Sync {
    /// Cosa sa fare la chat di questo agente. Stabile e pura.
    fn features(&self) -> ChatFeatures;

    /// Apre la sorgente della chat di un tab: gli eventi vanno a `sink`.
    /// Puo' bloccare (processo, rete): il core la chiama fuori dal main thread.
    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String>;
}

/// Una chat aperta. Chi la tiene e' l'hub, che chiama i metodi fuori dal main
/// thread e mai sotto un suo lock.
pub trait ChatSession: Send + Sync {
    /// Lo stato attuale della conversazione.
    fn snapshot(&self) -> Result<Vec<ChatItem>, String>;

    /// Esegue un comando dell'utente.
    fn send(&self, command: ChatCommand) -> Result<(), String>;

    /// Chiude la sorgente. Idempotente.
    fn close(&self);
}
