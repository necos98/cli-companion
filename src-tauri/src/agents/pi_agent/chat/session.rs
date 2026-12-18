//! La chat di un tab di Pi: aspetta l'`hello` del processo ponte (dall'hub,
//! come frame degli hook), vi si collega e traduce gli eventi dell'estensione
//! (`Mirror`). I comandi vanno all'estensione sullo stesso collegamento. Se il
//! ponte sparisce (Pi chiuso, sessione cambiata) la chat lo dice e si
//! ricollega al prossimo `hello`; la storia rimandata sostituisce la lista.

use super::frame::PiFrame;
use super::link::{read_events, Link};
use super::mapping::Mirror;
use super::protocol::{abort_line, send_line, LinkFrame, COMMAND_LINE_MAX, SEND_TEXT_MAX};
use crate::agents::{ChatSession, ChatSink};
use crate::chat::{ChatCommand, ChatEvent, ChatItem, NoticeLevel};
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Id dell'avviso sullo stato del collegamento (uno solo, sostituito).
const LINK_NOTICE_ID: &str = "notice:link";
const CONNECTING: &str = "Collegamento alla sessione di Pi in corso\u{2026}";
const NO_ANSWER: &str = "Pi non risponde alla chat. Serve l'estensione di cli-companion attiva nel terminale: \
                         se Pi era gia' aperto prima dell'ultimo aggiornamento dell'app, riavvialo.";
const LOST: &str = "Collegamento con Pi interrotto: la chat si ricollega da sola quando Pi torna disponibile.";
const NOT_LINKED: &str = "Pi non e' ancora collegato alla chat: riprova tra qualche secondo";
/// Dopo quanto, senza collegamento, l'avviso diventa un problema.
const NO_ANSWER_AFTER: Duration = Duration::from_secs(5);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn link_notice(level: NoticeLevel, text: &str) -> ChatItem {
    ChatItem::Notice { id: LINK_NOTICE_ID.to_string(), level, text: text.to_string() }
}

#[derive(Default)]
struct Inner {
    mirror: Mirror,
    link: Option<Arc<Link>>,
    /// Il ponte a cui ci si sta collegando: niente doppioni dagli `hello` ripetuti.
    connecting: bool,
    /// Cresce a ogni collegamento: gli eventi di un collegamento vecchio si scartano.
    generation: u64,
    linked_once: bool,
    closed: bool,
}

struct Shared {
    sink: ChatSink,
    inner: Mutex<Inner>,
}

impl Shared {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }

    /// Gli eventi si inviano col lock in mano: e' cio' che ne mantiene l'ordine.
    fn emit_all(&self, events: Vec<ChatEvent>) {
        events.into_iter().for_each(|event| self.sink.emit(event));
    }

    /// Una riga dell'estensione dal collegamento `generation`.
    fn on_line(&self, generation: u64, line: &str) {
        let Some(frame) = PiFrame::parse(line) else { return };
        let mut inner = self.inner();
        if inner.closed || inner.generation != generation {
            return;
        }
        let events = inner.mirror.apply(frame);
        self.emit_all(events);
    }

    /// Il collegamento `generation` e' finito.
    fn on_lost(&self, generation: u64) {
        let mut inner = self.inner();
        if inner.closed || inner.generation != generation {
            return;
        }
        inner.link = None;
        let events = inner.mirror.prompt_closed();
        self.emit_all(events);
        self.sink.emit(ChatEvent::Upsert { item: link_notice(NoticeLevel::Warn, LOST) });
    }

    /// Esito del tentativo di collegamento al ponte.
    fn on_connected(self: &Arc<Self>, result: Result<(Link, std::net::TcpStream), String>) {
        let mut inner = self.inner();
        inner.connecting = false;
        let (link, reader) = match result {
            Ok(pair) => pair,
            Err(e) => {
                log::debug!("chat pi: ponte non raggiungibile: {e}");
                return;
            }
        };
        if inner.closed || inner.link.is_some() {
            link.close();
            return;
        }
        inner.generation += 1;
        inner.linked_once = true;
        inner.link = Some(Arc::new(link));
        let generation = inner.generation;
        drop(inner);
        let shared = Arc::clone(self);
        let spawned = std::thread::Builder::new().name("chat-pi-events".to_string()).spawn(move || {
            read_events(reader, |line| shared.on_line(generation, &line));
            shared.on_lost(generation);
        });
        if let Err(e) = spawned {
            log::warn!("chat pi: lettore del collegamento non avviato: {e}");
            self.on_lost(generation);
        }
    }

    fn link(&self) -> Result<Arc<Link>, String> {
        self.inner().link.clone().ok_or_else(|| NOT_LINKED.to_string())
    }
}

pub(super) struct PiChat {
    shared: Arc<Shared>,
}

impl PiChat {
    pub fn new(sink: ChatSink) -> Self {
        Self::with_patience(sink, NO_ANSWER_AFTER)
    }

    /// Come `new`, con l'attesa dell'avviso scelta da chi chiama (i test).
    pub fn with_patience(sink: ChatSink, after: Duration) -> Self {
        let chat = Self { shared: Arc::new(Shared { sink, inner: Mutex::new(Inner::default()) }) };
        chat.watch_first_link(after);
        chat
    }

    /// Se dopo `after` il ponte non si e' fatto vivo, l'avviso lo dice.
    fn watch_first_link(&self, after: Duration) {
        let shared = Arc::downgrade(&self.shared);
        let spawned = std::thread::Builder::new().name("chat-pi-watch".to_string()).spawn(move || {
            std::thread::sleep(after);
            let Some(shared) = shared.upgrade() else { return };
            let inner = shared.inner();
            if !inner.closed && !inner.linked_once {
                shared.sink.emit(ChatEvent::Upsert { item: link_notice(NoticeLevel::Warn, NO_ANSWER) });
            }
        });
        if let Err(e) = spawned {
            log::debug!("chat pi: controllo del collegamento non avviato: {e}");
        }
    }

    fn send_text(&self, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Il messaggio e' vuoto".to_string());
        }
        if text.len() > SEND_TEXT_MAX {
            return Err(format!("Il messaggio e' troppo lungo (massimo {} KiB)", SEND_TEXT_MAX / 1024));
        }
        let line = send_line(text);
        // Il ponte scarta in silenzio le righe oltre il tetto: l'errore deve arrivare all'utente.
        if line.len() > COMMAND_LINE_MAX {
            return Err("Il messaggio e' troppo lungo una volta codificato: accorcialo".to_string());
        }
        self.shared.link()?.send(&line)?;
        // Il messaggio compare subito; l'eco dell'estensione lo sostituira'.
        let mut inner = self.shared.inner();
        let (_, events) = inner.mirror.sent_from_chat(text);
        self.shared.emit_all(events);
        Ok(())
    }
}

impl ChatSession for PiChat {
    /// La storia arriva dall'estensione appena il ponte si collega (un
    /// `Snapshot`); fino ad allora la chat dice che si sta collegando.
    fn snapshot(&self) -> Result<Vec<ChatItem>, String> {
        Ok(vec![link_notice(NoticeLevel::Info, CONNECTING)])
    }

    fn ready_to_send(&self) -> bool {
        self.shared.link().is_ok()
    }

    fn send(&self, command: ChatCommand) -> Result<(), String> {
        match command {
            ChatCommand::Send { text } => self.send_text(&text),
            ChatCommand::Interrupt => self.shared.link()?.send(&abort_line()),
            ChatCommand::ReplyPermission { .. } => Err("Pi non chiede permessi".to_string()),
            ChatCommand::ReplyQuestion { .. } => {
                Err("A questa domanda si risponde dal riquadro del terminale".to_string())
            }
        }
    }

    /// L'`hello` di un ponte: ci si collega, fuori da questo thread, se non si
    /// e' gia' collegati (un ponte collegato non si annuncia).
    fn on_frame(&self, frame: &Value) {
        let Some(LinkFrame::Hello { port, key }) = LinkFrame::parse(frame) else { return };
        {
            let mut inner = self.shared.inner();
            if inner.closed || inner.connecting || inner.link.is_some() {
                return;
            }
            inner.connecting = true;
        }
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name("chat-pi-connect".to_string())
            .spawn(move || shared.on_connected(Link::connect(port, &key)));
        if let Err(e) = spawned {
            log::warn!("chat pi: collegamento non avviato: {e}");
            self.shared.inner().connecting = false;
        }
    }

    fn close(&self) {
        let link = {
            let mut inner = self.shared.inner();
            inner.closed = true;
            inner.link.take()
        };
        if let Some(link) = link {
            link.close();
        }
    }
}
