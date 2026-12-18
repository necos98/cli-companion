//! La chat di un tab di OpenCode: un client del server del tab, alla pari del
//! TUI nel terminale. Un thread legge il flusso di eventi (`GET /api/event`),
//! li mappa in elementi (`Conversation`) e li invia all'hub; i comandi
//! (messaggio, interruzione, permesso, domanda) sono richieste HTTP. Se il flusso cade
//! si riconnette, rilegge la storia e rimanda lo `Snapshot`.

use super::api::{Api, FormError};
use super::history::items_from_messages;
use super::http::{EventStream, StreamRead};
use super::mapping::{Conversation, PERMISSION_PREFIX};
use super::server::TabServer;
use super::sse::{SseEvent, SseParser};
use super::wire::{parse_event, WireEvent};
use crate::agents::{ChatSession, ChatSink};
use crate::chat::{ChatCommand, ChatEvent, ChatItem, QuestionReply};
use serde_json::Value;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Attesa della prima lettura (connessione e storia) prima di dire che la chat non parte.
const FIRST_SYNC_TIMEOUT: Duration = Duration::from_secs(20);
/// Attese fra due riconnessioni (nei test sono brevi).
const RETRY_MIN: Duration = if cfg!(test) { Duration::from_millis(10) } else { Duration::from_millis(500) };
const RETRY_MAX: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(5) };
/// Riconnessioni consecutive fallite (storia illeggibile, flusso rifiutato) dopo
/// le quali la chat si arrende dicendo perche', invece di riprovare per sempre.
const MAX_RECONNECT_FAILURES: u32 = 8;
const NOT_WAITING: &str = "La domanda non è più in attesa: ha già avuto una risposta";
const FORMS_UNSUPPORTED: &str =
    "Questa versione di OpenCode non riceve la risposta dalla chat: rispondi dal riquadro del terminale";
/// Granularita' con cui l'attesa fra due tentativi controlla la chiusura.
const PAUSE_STEP: Duration = Duration::from_millis(100);

/// Se e' impostata `CLI_COMPANION_OPENCODE_SSE_LOG`, ogni evento del server si
/// accoda (una riga JSON) al file indicato: serve a registrare i flussi veri per
/// le fixture dei test. Solo nelle build di sviluppo: il flusso contiene il
/// contenuto delle conversazioni e in una build di rilascio non va scritto in chiaro.
#[cfg(debug_assertions)]
fn recording_path() -> Option<PathBuf> {
    std::env::var_os("CLI_COMPANION_OPENCODE_SSE_LOG").map(PathBuf::from)
}

#[cfg(not(debug_assertions))]
fn recording_path() -> Option<PathBuf> {
    None
}

/// L'evento porta cio' che l'utente ha risposto? (La decisione su un permesso non e' un contenuto.)
fn carries_answers(kind: &str) -> bool {
    kind.ends_with(".replied") && kind != "permission.replied"
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) struct OpenCodeChat {
    api: Api,
    session: String,
    state: Arc<Mutex<Conversation>>,
    sink: ChatSink,
    closed: Arc<AtomicBool>,
    /// L'esito della prima lettura, finche' `snapshot` non l'ha atteso.
    first: Mutex<Option<Receiver<Result<(), String>>>>,
}

impl OpenCodeChat {
    /// Avvia il thread che segue la sessione `session` del server.
    pub fn start(server: Arc<TabServer>, session: String, sink: ChatSink) -> Self {
        let api = server.api().clone();
        let state = Arc::new(Mutex::new(Conversation::new(&session)));
        let closed = Arc::new(AtomicBool::new(false));
        let (done, first) = channel();
        let worker = Worker {
            api: api.clone(),
            server,
            session: session.clone(),
            state: Arc::clone(&state),
            sink: sink.clone(),
            closed: Arc::clone(&closed),
            record_to: recording_path(),
        };
        std::thread::spawn(move || worker.run(&done));
        Self { api, session, state, sink, closed, first: Mutex::new(Some(first)) }
    }

    /// Gli eventi si inviano col lock della conversazione in mano: e' cio' che ne mantiene l'ordine.
    fn emit_all(&self, events: Vec<ChatEvent>) {
        events.into_iter().for_each(|event| self.sink.emit(event));
    }

    fn send_text(&self, text: &str) -> Result<(), String> {
        // Il messaggio compare subito; l'evento del server lo sostituira'.
        let local = {
            let mut conversation = lock(&self.state);
            let (id, events) = conversation.sent_from_chat(text);
            self.emit_all(events);
            id
        };
        let sent = self.api.prompt(&self.session, text);
        if sent.is_err() {
            let mut conversation = lock(&self.state);
            let events = conversation.unsent(&local);
            self.emit_all(events);
        }
        sent
    }

    /// Risponde al modulo della scheda `card`. La richiesta parte senza il lock della
    /// conversazione: l'evento che chiude il modulo puo' arrivare prima dell'esito.
    fn reply_question(&self, card: &str, reply: &QuestionReply) -> Result<(), String> {
        let form = lock(&self.state).open_form(card).ok_or(NOT_WAITING)?;
        let sent = match reply {
            QuestionReply::Answer { answers } => {
                let answer = form.answer(answers).ok_or("La risposta non corrisponde alla richiesta")?;
                self.api.reply_form(&self.session, &form.id, answer)
            }
            QuestionReply::Decline { .. } | QuestionReply::Cancel => self.api.cancel_form(&self.session, &form.id),
        };
        let mut conversation = lock(&self.state);
        let (events, outcome) = match sent {
            Ok(()) => (conversation.form_answered(card, &form, reply), Ok(())),
            Err(FormError::Settled) => (conversation.form_closed(card), Err(NOT_WAITING.to_string())),
            Err(FormError::Unsupported) => (conversation.form_to_terminal(card), Err(FORMS_UNSUPPORTED.to_string())),
            // La scheda resta aperta: si puo' correggere la risposta o riprovare.
            Err(FormError::Failed(e)) => (Vec::new(), Err(e)),
        };
        self.emit_all(events);
        outcome
    }
}

impl ChatSession for OpenCodeChat {
    fn snapshot(&self) -> Result<Vec<ChatItem>, String> {
        let first = lock(&self.first).take();
        if let Some(first) = first {
            match first.recv_timeout(FIRST_SYNC_TIMEOUT) {
                Ok(Ok(())) => {}
                Ok(Err(e)) => return Err(e),
                Err(_) => return Err("il server non risponde".to_string()),
            }
        }
        Ok(lock(&self.state).items())
    }

    fn send(&self, command: ChatCommand) -> Result<(), String> {
        match command {
            ChatCommand::Send { text } => self.send_text(&text),
            ChatCommand::Interrupt => self.api.interrupt(&self.session),
            ChatCommand::ReplyPermission { id, decision } => {
                let request = id
                    .strip_prefix(PERMISSION_PREFIX)
                    .ok_or_else(|| "Questa richiesta di permesso non si puo' rispondere dalla chat".to_string())?;
                self.api.reply_permission(&self.session, request, decision)
            }
            ChatCommand::ReplyQuestion { id, reply } => self.reply_question(&id, &reply),
        }
    }

    /// OpenCode non manda frame dagli hook: la sorgente e' il server.
    fn on_frame(&self, _frame: &Value) {}

    /// Ferma la lettura; il server resta (e' del terminale, non della chat).
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

impl Drop for OpenCodeChat {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

/// Cosa e' successo alla lettura del flusso.
#[derive(Debug, PartialEq, Eq)]
enum Pumped {
    Closed,
    Lost,
}

/// Il thread di lettura.
struct Worker {
    api: Api,
    server: Arc<TabServer>,
    session: String,
    state: Arc<Mutex<Conversation>>,
    sink: ChatSink,
    closed: Arc<AtomicBool>,
    record_to: Option<PathBuf>,
}

impl Worker {
    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Connette, legge e riconnette finche' la chat non si chiude o il server
    /// non finisce. L'esito del primo collegamento va a `snapshot`.
    fn run(self, done: &Sender<Result<(), String>>) {
        let mut first = true;
        let mut delay = RETRY_MIN;
        let mut failures = 0;
        while !self.is_closed() {
            match self.connect(first) {
                Ok(stream) => {
                    if std::mem::take(&mut first) {
                        let _ = done.send(Ok(()));
                    }
                    delay = RETRY_MIN;
                    failures = 0;
                    if self.pump(stream) == Pumped::Closed {
                        return;
                    }
                }
                Err(e) if first => {
                    let _ = done.send(Err(e));
                    return;
                }
                Err(e) => {
                    failures += 1;
                    if failures >= MAX_RECONNECT_FAILURES && self.server.exit_reason().is_none() {
                        let reason = format!("la chat non riesce a ricollegarsi al server: {e}");
                        return self.finish(reason);
                    }
                }
            }
            if let Some(reason) = self.server.exit_reason() {
                return self.finish(reason);
            }
            self.pause(delay);
            delay = (delay * 2).min(RETRY_MAX);
        }
    }

    /// La chat non si ricollega piu': nessuna richiesta si puo' ancora rispondere da qui.
    fn finish(&self, reason: String) {
        let mut conversation = lock(&self.state);
        conversation.close_requests().into_iter().for_each(|event| self.sink.emit(event));
        self.sink.emit(ChatEvent::Closed { reason: Some(reason) });
    }

    /// Si abbona agli eventi, poi legge la storia, i permessi e le domande ancora aperti:
    /// cio' che accade nel mezzo resta nel flusso e viene applicato dopo. Dopo
    /// la prima volta la storia rimpiazza quanto l'hub ha, per recuperare gli
    /// eventi persi. Una storia che non si legge (errore, risposta troncata) e'
    /// un errore e lascia la conversazione com'e': mai azzerata.
    fn connect(&self, first: bool) -> Result<EventStream, String> {
        let stream = self.api.open_events()?;
        let items = items_from_messages(&self.api.messages(&self.session)?);
        // Questi elenchi sono un'aggiunta: se non si leggono la chat funziona lo stesso.
        let permissions = self.api.pending_permissions(&self.session).unwrap_or_default();
        let forms = self.api.pending_forms(&self.session).unwrap_or_else(|_| Some(Vec::new()));
        let asked = permissions.into_iter().map(|data| ("permission.asked", data));
        let created = forms.iter().flatten().cloned().map(|data| ("form.created", data));
        let mut conversation = lock(&self.state);
        conversation.reset(items);
        conversation.set_forms_supported(forms.is_some());
        for (kind, data) in asked.chain(created) {
            // Le card tornano nell'elenco (e nello `Snapshot`): nessun evento da inviare.
            conversation.apply(&WireEvent { kind: kind.to_string(), data });
        }
        if !first {
            self.sink.emit(ChatEvent::Snapshot { items: conversation.items() });
        }
        Ok(stream)
    }

    fn pump(&self, mut stream: EventStream) -> Pumped {
        let mut parser = SseParser::default();
        let mut chunk = Vec::new();
        loop {
            if self.is_closed() {
                return Pumped::Closed;
            }
            chunk.clear();
            match stream.read(&mut chunk) {
                Ok(StreamRead::Data) => parser.feed(&chunk).iter().for_each(|event| self.handle(event)),
                Ok(StreamRead::Idle) => {}
                Ok(StreamRead::End) | Err(_) => return Pumped::Lost,
            }
        }
    }

    fn handle(&self, sse: &SseEvent) {
        let event = parse_event(sse);
        // Le risposte dell'utente non si registrano mai.
        if event.as_ref().is_none_or(|event| !carries_answers(&event.kind)) {
            self.record(sse);
        }
        let Some(event) = event else { return };
        let mut conversation = lock(&self.state);
        for out in conversation.apply(&event) {
            self.sink.emit(out);
        }
    }

    /// Accoda l'evento al file di registrazione, se e' stato chiesto (`recording_path`).
    fn record(&self, sse: &SseEvent) {
        let Some(path) = &self.record_to else { return };
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{}", sse.data.replace('\n', " "));
        }
    }

    /// Attende `delay`, uscendo appena la chat si chiude.
    fn pause(&self, delay: Duration) {
        let until = Instant::now() + delay;
        while !self.is_closed() && Instant::now() < until {
            std::thread::sleep(PAUSE_STEP);
        }
    }
}
