//! La chat di un tab di Codex: un client del server del tab, alla pari del TUI
//! nel terminale. Un thread legge i messaggi del server (`rpc`), li mappa in
//! elementi (`Conversation`) e li invia all'hub; i comandi (messaggio,
//! interruzione, permesso, controlli) sono richieste JSON-RPC. Se la
//! connessione cade si riconnette, rilegge la storia e rimanda lo `Snapshot`.
//!
//! Il thread (la conversazione) lo crea il TUI: la chat lo scopre da
//! `thread/started` o da `thread/loaded/list`, poi vi si sottoscrive con
//! `thread/resume`. Finche' nessun messaggio e' stato scritto il server non ha
//! ancora un rollout e il resume fallisce con `no rollout found`: la chat
//! riprova ogni secondo (e il suo primo messaggio, con `turn/start`, lo crea).

use super::catalog::{parse_model_list, ListedModel};
use super::history::{
    candidate_of, history_from_turns, pick_thread, turns_from_list, turns_from_read, Candidate, HISTORY_TURNS,
};
use super::items::IMAGE_PLACEHOLDER;
use super::mapping::{Conversation, PendingRequest};
use super::rpc::{Incoming, Rpc, RpcError};
use super::server::TabServer;
use super::wire::{
    image_input, initialize_params, is_safe_id, mode_policy, str_of, text_input, CLIENT_ID_PREFIX, NO_ACTIVE_TURN,
    NO_ROLLOUT,
};
use super::ws::{is_refused, is_too_big};
use crate::agents::{ChatSession, ChatSink, Effort, PermissionMode};
use crate::chat::outgoing::compose;
use crate::chat::{ChatCommand, ChatEvent, ChatItem, OutgoingMessage, PermissionDecision, QuestionReply};
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Se e' impostata, ogni messaggio del server si accoda (una riga JSON) al file
/// indicato: serve a registrare i flussi veri per le fixture dei test. Solo nelle
/// build di debug: il file conterrebbe in chiaro tutta la conversazione.
const RECORD_ENV: &str = "CLI_COMPANION_CODEX_RPC_LOG";
/// Attesa della prima connessione prima di dire che la chat non parte (deve
/// superare `FIRST_CONNECT_BUDGET` piu' l'ultimo tentativo).
const FIRST_SYNC_TIMEOUT: Duration = Duration::from_secs(30);
/// Per quanto la prima connessione si ritenta (con attesa crescente) prima di rinunciare:
/// un server lento a partire o una porta occupata un attimo non chiudono la chat per sempre.
const FIRST_CONNECT_BUDGET: Duration = if cfg!(test) { Duration::from_millis(1500) } else { Duration::from_secs(15) };
/// Attesa del server a ogni (ri)connessione: la chat si apre dopo che il server e' pronto.
const READY_TIMEOUT: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(10) };
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// La storia di una conversazione lunga pesa.
const HISTORY_TIMEOUT: Duration = Duration::from_secs(60);
/// Attese crescenti fra due tentativi di riconnessione (brevi nei test).
const RETRY_MIN: Duration = if cfg!(test) { Duration::from_millis(30) } else { Duration::from_millis(500) };
const RETRY_MAX: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(5) };
/// Ogni quanto si cerca il thread o ci si sottoscrive.
const TICK: Duration = if cfg!(test) { Duration::from_millis(40) } else { Duration::from_secs(1) };
/// Granularita' con cui l'attesa fra due tentativi controlla la chiusura.
const PAUSE_STEP: Duration = if cfg!(test) { Duration::from_millis(10) } else { Duration::from_millis(100) };
/// Thread caricati nel server che si leggono per sceglierne uno.
const MAX_CANDIDATES: usize = 8;
/// Ripresa o lettura della storia fallite di fila oltre le quali la chat rinuncia, dicendo
/// perche': a ogni lettura troppo grande per un messaggio i turni chiesti si dimezzano
/// (50, 25, 12, 6, 3, 1), poi basta.
pub(super) const HISTORY_ATTEMPTS: u32 = 6;

const NO_SESSION: &str = "La sessione non e' ancora iniziata: attendi che Codex si avvii nel terminale";
const NOT_CONNECTED: &str = "La chat non e' collegata al server di Codex";
const NOT_ANSWERABLE: &str = "La richiesta non aspetta piu' una risposta dalla chat";
const BYPASS_AT_LAUNCH: &str = "Senza protezioni (bypass) si sceglie solo all'avvio della sessione";
const SANDBOX_MISSING: &str =
    "Il sandbox di Windows non e' configurato: «accetta modifiche» non e' disponibile (configuralo in Codex)";
const NOT_APPLIED: &str = "il server non l'ha applicato subito: lo usera' dal prossimo messaggio scritto qui";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Cosa e' successo alla connessione.
#[derive(Debug, PartialEq, Eq)]
enum Pumped {
    Closed,
    Lost,
}

/// Lo stato condiviso fra la chat (i comandi) e il thread che legge il server.
struct Core {
    server: Arc<TabServer>,
    state: Mutex<Conversation>,
    /// La connessione corrente, finche' c'e'.
    rpc: Mutex<Option<Arc<Rpc>>>,
    /// Cio' che la chat ha scelto per la sessione (modello, ragionamento,
    /// approvazione, sandbox): con i nomi dei parametri di `turn/start`.
    settings: Mutex<Map<String, Value>>,
    /// I modelli del server, letti alla prima immagine.
    models: Mutex<Option<Vec<ListedModel>>>,
    sink: ChatSink,
    closed: AtomicBool,
    /// La connessione corrente e' sottoscritta al thread seguito.
    subscribed: AtomicBool,
    sent: AtomicU64,
    /// Turni che si chiedono al server per la storia: scende se una risposta e' troppo grande.
    history_limit: AtomicU32,
    /// Riprese o letture della storia fallite di fila (`HISTORY_ATTEMPTS`).
    history_failures: AtomicU32,
    /// Istante di avvio: rende unici gli id dei messaggi fra un avvio e l'altro.
    started_at: u128,
}

pub(super) struct CodexChat {
    core: Arc<Core>,
    /// L'esito della prima connessione, finche' `snapshot` non l'ha atteso.
    first: Mutex<Option<Receiver<Result<(), String>>>>,
}

impl CodexChat {
    /// Avvia il thread che segue il server del tab.
    pub fn start(server: Arc<TabServer>, sink: ChatSink) -> Self {
        let started_at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis());
        let core = Arc::new(Core {
            server,
            state: Mutex::new(Conversation::new()),
            rpc: Mutex::new(None),
            settings: Mutex::new(Map::new()),
            models: Mutex::new(None),
            sink,
            closed: AtomicBool::new(false),
            subscribed: AtomicBool::new(false),
            sent: AtomicU64::new(0),
            history_limit: AtomicU32::new(HISTORY_TURNS),
            history_failures: AtomicU32::new(0),
            started_at,
        });
        let (done, first) = channel();
        let worker = Arc::clone(&core);
        let record_to = if cfg!(debug_assertions) { std::env::var_os(RECORD_ENV).map(PathBuf::from) } else { None };
        std::thread::spawn(move || worker.run(&done, record_to));
        Self { core, first: Mutex::new(Some(first)) }
    }
}

impl Drop for CodexChat {
    fn drop(&mut self) {
        self.core.shut_down();
    }
}

impl ChatSession for CodexChat {
    fn snapshot(&self) -> Result<Vec<ChatItem>, String> {
        let first = lock(&self.first).take();
        if let Some(first) = first {
            match first.recv_timeout(FIRST_SYNC_TIMEOUT) {
                Ok(Ok(())) => {}
                Ok(Err(e)) => return Err(e),
                Err(_) => return Err("il server non risponde".to_string()),
            }
        }
        Ok(lock(&self.core.state).items())
    }

    fn ready_to_send(&self) -> bool {
        self.core.rpc().is_ok() && lock(&self.core.state).thread().is_some()
    }

    fn send(&self, command: ChatCommand) -> Result<(), String> {
        match command {
            ChatCommand::Send { text } => self.core.send_turn(&text, &[]),
            ChatCommand::Interrupt => self.core.interrupt(),
            ChatCommand::ReplyPermission { id, decision } => self.core.reply(&id, decision),
            ChatCommand::ReplyQuestion { id, reply } => self.core.reply_question(&id, &reply),
        }
    }

    /// Le immagini arrivano a Codex come file locali (`localImage`) se il
    /// modello le accetta; il resto resta come percorsi nel testo.
    fn send_message(&self, message: OutgoingMessage) -> Result<(), String> {
        let native = !message.attachments.is_empty() && self.core.accepts_images();
        let (images, others): (Vec<_>, Vec<_>) =
            message.attachments.iter().partition(|attachment| native && attachment.mime.starts_with("image/"));
        let lines: Vec<&str> = others.iter().map(|attachment| attachment.line.as_str()).collect();
        let text = compose(&message.text, &lines);
        let paths: Vec<String> =
            images.iter().map(|attachment| attachment.host_path.to_string_lossy().into_owned()).collect();
        self.core.send_turn(&text, &paths)
    }

    fn set_model(&self, model: &str) -> Result<(), String> {
        self.core.change(json!({ "model": model }))
    }

    fn set_effort(&self, effort: Effort) -> Result<(), String> {
        self.core.change(json!({ "effort": effort.as_str() }))
    }

    fn set_mode(&self, mode: PermissionMode) -> Result<(), String> {
        let (approval, sandbox) = mode_policy(mode).ok_or(BYPASS_AT_LAUNCH)?;
        if mode == PermissionMode::AcceptEdits {
            self.core.check_sandbox()?;
        }
        self.core.change(json!({ "approvalPolicy": approval, "sandboxPolicy": sandbox }))
    }

    /// Codex non manda frame dagli hook alla chat: la sorgente e' il server.
    fn on_frame(&self, _frame: &Value) {}

    /// Ferma la lettura; il server resta (e' del terminale, non della chat).
    fn close(&self) {
        self.core.shut_down();
    }
}

impl Core {
    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Chiude la chat: la lettura finisce. Idempotente.
    fn shut_down(&self) {
        self.closed.store(true, Ordering::SeqCst);
        if let Some(rpc) = lock(&self.rpc).clone() {
            rpc.close();
        }
    }

    /// Applica una modifica allo stato e invia gli eventi all'hub col lock in
    /// mano: e' cio' che ne mantiene l'ordine fra thread diversi.
    fn update<R>(&self, change: impl FnOnce(&mut Conversation) -> (R, Vec<ChatEvent>)) -> R {
        let mut state = lock(&self.state);
        let (result, events) = change(&mut state);
        events.into_iter().for_each(|event| self.sink.emit(event));
        result
    }

    fn emit(&self, change: impl FnOnce(&mut Conversation) -> Vec<ChatEvent>) {
        self.update(|state| ((), change(state)));
    }

    fn rpc(&self) -> Result<Arc<Rpc>, String> {
        lock(&self.rpc).clone().ok_or_else(|| NOT_CONNECTED.to_string())
    }

    // --- il thread di lettura ---

    /// Connette, legge e riconnette finche' la chat non si chiude o il server
    /// non finisce. L'esito del primo collegamento va a `snapshot`.
    fn run(&self, done: &Sender<Result<(), String>>, record_to: Option<PathBuf>) {
        let mut first = true;
        let mut delay = RETRY_MIN;
        let first_deadline = Instant::now() + FIRST_CONNECT_BUDGET;
        while !self.is_closed() {
            match self.connect(record_to.clone()) {
                Ok((rpc, incoming)) => {
                    *lock(&self.rpc) = Some(Arc::clone(&rpc));
                    // La sottoscrizione e' di una connessione.
                    self.subscribed.store(false, Ordering::SeqCst);
                    if std::mem::take(&mut first) {
                        let _ = done.send(Ok(()));
                    }
                    delay = RETRY_MIN;
                    let outcome = self.pump(&rpc, &incoming);
                    *lock(&self.rpc) = None;
                    rpc.close();
                    if outcome == Pumped::Closed {
                        return;
                    }
                    // Anche le richieste: quelle ancora aperte il server le rimanda a chi si ricollega.
                    self.emit(Conversation::drop_requests);
                }
                // La prima connessione si ritenta finche' il tempo non e' scaduto; non serve
                // se il server e' finito o rifiuta il token. Il motivo include lo stderr del server.
                Err(e) if first && self.first_failure_is_final(&e, first_deadline) => {
                    let _ = done.send(Err(self.server.explain(e)));
                    return;
                }
                Err(_) => {}
            }
            if let Some(reason) = self.server.exit_reason() {
                self.update(|_| ((), vec![ChatEvent::Closed { reason: Some(reason) }]));
                return;
            }
            self.pause(delay);
            delay = (delay * 2).min(RETRY_MAX);
        }
    }

    /// La prima connessione non si ritenta piu': il server e' finito, rifiuta il
    /// token (ritentare non serve) o il tempo e' scaduto.
    fn first_failure_is_final(&self, error: &str, deadline: Instant) -> bool {
        is_refused(error) || self.server.exit_reason().is_some() || Instant::now() >= deadline
    }

    fn connect(&self, record_to: Option<PathBuf>) -> Result<(Arc<Rpc>, Receiver<Incoming>), String> {
        self.server.wait_ready(READY_TIMEOUT)?;
        let (rpc, incoming) = Rpc::connect(&self.server.endpoint(), record_to)?;
        let opened = rpc
            .call("initialize", initialize_params(), CALL_TIMEOUT)
            .map_err(|e| e.to_string())
            .and_then(|_| rpc.notify("initialized"));
        if let Err(e) = opened {
            rpc.close();
            return Err(e);
        }
        Ok((rpc, incoming))
    }

    /// Attende `delay`, uscendo appena la chat si chiude.
    fn pause(&self, delay: Duration) {
        let until = Instant::now() + delay;
        while !self.is_closed() && Instant::now() < until {
            std::thread::sleep(PAUSE_STEP);
        }
    }

    /// Legge i messaggi del server finche' la connessione dura.
    fn pump(&self, rpc: &Rpc, incoming: &Receiver<Incoming>) -> Pumped {
        let mut next_tick = Instant::now();
        loop {
            if self.is_closed() {
                return Pumped::Closed;
            }
            if Instant::now() >= next_tick {
                self.tick(rpc);
                next_tick = Instant::now() + TICK;
            }
            let wait = next_tick.saturating_duration_since(Instant::now());
            match incoming.recv_timeout(wait) {
                Ok(Incoming::Notification { method, params }) => self.on_notification(&method, &params),
                Ok(Incoming::Request { id, method, params }) => {
                    self.emit(|state| state.apply_request(&id, &method, &params));
                }
                Ok(Incoming::Closed(_)) | Err(RecvTimeoutError::Disconnected) => return Pumped::Lost,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn on_notification(&self, method: &str, params: &Value) {
        // Il TUI ha aperto un thread (all'avvio, o con `/new`, `/fork`, `/resume`).
        if method == "thread/started" {
            if let Some(candidate) = params.get("thread").and_then(candidate_of) {
                self.adopt(&candidate);
            }
            return;
        }
        self.emit(|state| state.apply_notification(method, params));
    }

    /// Passo periodico: scopre il thread da seguire o vi si sottoscrive.
    fn tick(&self, rpc: &Rpc) {
        let thread = lock(&self.state).thread().map(str::to_string);
        match thread {
            None => self.discover(rpc),
            Some(thread) if !self.subscribed.load(Ordering::SeqCst) => self.subscribe(rpc, &thread),
            Some(_) => {}
        }
    }

    /// Cerca fra i thread gia' caricati nel server (la chat puo' aprirsi dopo il TUI).
    fn discover(&self, rpc: &Rpc) {
        let Ok(listed) = rpc.call("thread/loaded/list", json!({}), CALL_TIMEOUT) else { return };
        let ids: Vec<&str> = listed
            .get("data")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .filter(|id| is_safe_id(id))
            .take(MAX_CANDIDATES)
            .collect();
        let candidates: Vec<Candidate> = ids
            .into_iter()
            .filter_map(|id| {
                let read = rpc.call("thread/read", json!({ "threadId": id }), CALL_TIMEOUT).ok()?;
                candidate_of(read.get("thread")?)
            })
            .collect();
        let requested = self.server.requested_thread();
        if let Some(chosen) = pick_thread(&candidates, requested.as_deref()) {
            self.adopt(chosen);
        }
    }

    /// Segue il thread `candidate`; se e' un altro, la conversazione riparte vuota.
    fn adopt(&self, candidate: &Candidate) {
        let switched = self.update(|state| {
            let switched = state.follow(&candidate.id, candidate.cwd.as_deref());
            let events = if switched {
                vec![
                    ChatEvent::Snapshot { items: state.items() },
                    ChatEvent::UsageUpdated { usage: Default::default() },
                ]
            } else {
                Vec::new()
            };
            (switched, events)
        });
        if switched {
            self.subscribed.store(false, Ordering::SeqCst);
        }
    }

    /// Si sottoscrive al thread e ne legge la storia. Senza un messaggio il
    /// server non ha un rollout e risponde `no rollout found`: si riprova al
    /// passo dopo.
    fn subscribe(&self, rpc: &Rpc, thread: &str) {
        let params = json!({ "threadId": thread, "excludeTurns": true });
        let resumed = match rpc.call("thread/resume", params, CALL_TIMEOUT) {
            Ok(resumed) => resumed,
            Err(e) => {
                // Senza rollout e' normale; un rifiuto vero del server (un protocollo
                // cambiato) riportato piu' volte di fila chiude la chat col motivo.
                if !e.is_remote_with(NO_ROLLOUT) {
                    log::debug!("chat: sottoscrizione al thread non riuscita: {e}");
                    if matches!(e, RpcError::Remote { .. }) {
                        self.subscription_failed("La conversazione non si riesce a riprendere", &e);
                    }
                }
                return;
            }
        };
        let cwd = str_of(&resumed, "cwd").map(str::to_string);
        let turns = match self.read_turns(rpc, thread) {
            Ok(turns) => {
                self.history_failures.store(0, Ordering::SeqCst);
                turns
            }
            Err(e) => return self.subscription_failed("La cronologia della conversazione non si riesce a leggere", &e),
        };
        let history = history_from_turns(&turns, cwd.as_deref().or(lock(&self.state).cwd()));
        self.update(|state| {
            if let Some(cwd) = &cwd {
                state.follow(thread, Some(cwd.as_str()));
            }
            state.reset(history.items, history.active_turn);
            ((), vec![ChatEvent::Snapshot { items: state.items() }])
        });
        self.subscribed.store(true, Ordering::SeqCst);
        self.apply_settings(rpc, thread);
    }

    /// I turni del thread, dal piu' vecchio: `thread/turns/list`, o
    /// `thread/read` con i turni se il server rifiuta il metodo. Se la
    /// connessione cade o il server non risponde, l'altro metodo non aiuta.
    fn read_turns(&self, rpc: &Rpc, thread: &str) -> Result<Vec<Value>, RpcError> {
        let limit = self.history_limit.load(Ordering::SeqCst);
        let list = json!({ "threadId": thread, "itemsView": "full", "sortDirection": "desc", "limit": limit });
        match rpc.call("thread/turns/list", list, HISTORY_TIMEOUT) {
            Ok(reply) => return Ok(turns_from_list(&reply)),
            Err(e @ (RpcError::Closed(_) | RpcError::Timeout)) => return Err(e),
            Err(RpcError::Remote { .. }) => {}
        }
        let params = json!({ "threadId": thread, "includeTurns": true });
        rpc.call("thread/read", params, HISTORY_TIMEOUT).map(|read| turns_from_read(&read))
    }

    /// La sottoscrizione al thread (ripresa o storia) e' fallita. Se la risposta
    /// superava il limite di un messaggio, al tentativo dopo (la connessione e'
    /// caduta) se ne chiede meta' della storia; dopo `HISTORY_ATTEMPTS` fallimenti
    /// di fila la chat si chiude dicendo perche' (invece di riconnettersi per
    /// sempre e restare vuota): e' il caso di un protocollo che non si capisce piu'.
    fn subscription_failed(&self, what: &str, error: &RpcError) {
        log::debug!("chat: {what}: {error}");
        if matches!(error, RpcError::Closed(reason) if is_too_big(reason)) {
            let limit = self.history_limit.load(Ordering::SeqCst);
            self.history_limit.store((limit / 2).max(1), Ordering::SeqCst);
        }
        if self.history_failures.fetch_add(1, Ordering::SeqCst) + 1 >= HISTORY_ATTEMPTS {
            let reason = format!("{what}: {error}");
            self.update(|_| ((), vec![ChatEvent::Closed { reason: Some(reason) }]));
            self.shut_down();
        }
    }

    /// Cio' che la chat ha scelto prima che il thread esistesse.
    fn apply_settings(&self, rpc: &Rpc, thread: &str) {
        let mut params = lock(&self.settings).clone();
        if params.is_empty() {
            return;
        }
        params.insert("threadId".to_string(), json!(thread));
        let _ = rpc.call("thread/settings/update", Value::Object(params), CALL_TIMEOUT);
    }

    // --- comandi ---

    fn new_client_id(&self) -> String {
        let n = self.sent.fetch_add(1, Ordering::SeqCst);
        format!("{CLIENT_ID_PREFIX}{:x}-{n}", self.started_at)
    }

    /// Un messaggio dell'utente: nuovo turno, o correzione del turno in corso.
    fn send_turn(&self, text: &str, images: &[String]) -> Result<(), String> {
        let rpc = self.rpc()?;
        let (thread, turn) = {
            let state = lock(&self.state);
            (state.thread().map(str::to_string), state.active_turn().map(str::to_string))
        };
        let thread = thread.ok_or(NO_SESSION)?;
        let mut input = Vec::new();
        if !text.trim().is_empty() {
            input.push(text_input(text));
        }
        input.extend(images.iter().map(|path| image_input(path)));
        let client_id = self.new_client_id();
        // Il messaggio compare subito; quello del server (stesso `clientId`) lo sostituira'.
        let shown = if text.trim().is_empty() { IMAGE_PLACEHOLDER } else { text };
        let local = self.update(|state| state.sent_from_chat(&client_id, shown));
        let sent = self.start_or_steer(&rpc, &thread, turn.as_deref(), &client_id, input);
        if sent.is_err() {
            self.emit(|state| state.unsent(&local));
        }
        sent
    }

    fn start_or_steer(
        &self,
        rpc: &Rpc,
        thread: &str,
        turn: Option<&str>,
        client_id: &str,
        input: Vec<Value>,
    ) -> Result<(), String> {
        if let Some(turn) = turn {
            let steer = json!({
                "threadId": thread, "expectedTurnId": turn, "clientUserMessageId": client_id, "input": input.clone(),
            });
            match rpc.call("turn/steer", steer, CALL_TIMEOUT) {
                Ok(_) => return Ok(()),
                // Il turno e' finito nel frattempo: se ne avvia uno nuovo.
                Err(RpcError::Remote { .. }) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        let mut params = lock(&self.settings).clone();
        params.insert("threadId".to_string(), json!(thread));
        params.insert("clientUserMessageId".to_string(), json!(client_id));
        params.insert("input".to_string(), Value::Array(input));
        rpc.call("turn/start", Value::Object(params), CALL_TIMEOUT).map(|_| ()).map_err(|e| e.to_string())
    }

    fn interrupt(&self) -> Result<(), String> {
        let (thread, turn) = {
            let state = lock(&self.state);
            (state.thread().map(str::to_string), state.active_turn().map(str::to_string))
        };
        // Nessun turno in corso: niente da fermare.
        let (Some(thread), Some(turn)) = (thread, turn) else { return Ok(()) };
        match self.rpc()?.call("turn/interrupt", json!({ "threadId": thread, "turnId": turn }), CALL_TIMEOUT) {
            Ok(_) => Ok(()),
            Err(e) if e.is_remote_with(NO_ACTIVE_TURN) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// La risposta dell'utente a una richiesta di permesso del server.
    fn reply(&self, card: &str, decision: PermissionDecision) -> Result<(), String> {
        self.respond(card, |request| request.decided(decision), |state| state.answered(card, decision))
    }

    /// La risposta dell'utente a una domanda del server.
    fn reply_question(&self, card: &str, reply: &QuestionReply) -> Result<(), String> {
        self.respond(card, |request| request.replied(reply), |state| state.question_answered(card, reply))
    }

    /// Scrive la risposta alla richiesta di `card` e chiude la scheda con il lock dello stato in
    /// mano: la conferma del server (`serverRequest/resolved`) trova la scheda gia' risposta.
    fn respond(
        &self,
        card: &str,
        result: impl FnOnce(&PendingRequest) -> Option<Value>,
        answered: impl FnOnce(&mut Conversation) -> Vec<ChatEvent>,
    ) -> Result<(), String> {
        let rpc = self.rpc()?;
        self.update(|state| {
            let pending = state.pending_request(card);
            let Some((request, result)) = pending.and_then(|request| result(&request).map(|result| (request, result)))
            else {
                return (Err(NOT_ANSWERABLE.to_string()), Vec::new());
            };
            match rpc.respond(&request.rpc_id, result) {
                Ok(()) => (Ok(()), answered(state)),
                Err(e) => (Err(e), Vec::new()),
            }
        })
    }

    /// Cambia un'impostazione della sessione (modello, ragionamento, modalita'):
    /// `thread/settings/update` la applica subito al thread, quindi anche al
    /// prossimo messaggio scritto nel terminale. Si ricorda anche per i
    /// messaggi della chat e per un thread che ancora non c'e'.
    fn change(&self, patch: Value) -> Result<(), String> {
        let Value::Object(patch) = patch else { return Ok(()) };
        lock(&self.settings).extend(patch.clone());
        let thread = lock(&self.state).thread().map(str::to_string);
        let (Some(thread), Ok(rpc)) = (thread, self.rpc()) else { return Ok(()) };
        let mut params = patch;
        params.insert("threadId".to_string(), json!(thread));
        rpc.call("thread/settings/update", Value::Object(params), CALL_TIMEOUT)
            .map(|_| ())
            .map_err(|e| format!("{NOT_APPLIED} ({e})"))
    }

    /// «Accetta modifiche» scrive nella cartella: su Windows serve il sandbox di Codex.
    fn check_sandbox(&self) -> Result<(), String> {
        if !cfg!(windows) {
            return Ok(());
        }
        let ready = self
            .rpc()?
            .call("windowsSandbox/readiness", Value::Null, CALL_TIMEOUT)
            .ok()
            .and_then(|reply| str_of(&reply, "status").map(|status| status == "ready"));
        // Se non si riesce a saperlo non si blocca: la scelta resta all'utente.
        if ready == Some(false) {
            return Err(SANDBOX_MISSING.to_string());
        }
        Ok(())
    }

    /// Il modello in uso accetta immagini? Si legge l'elenco del server una
    /// volta; se non si sa, si assume di si'.
    fn accepts_images(&self) -> bool {
        let Ok(rpc) = self.rpc() else { return true };
        let mut cache = lock(&self.models);
        if cache.is_none() {
            let reply = rpc.call("model/list", json!({}), CALL_TIMEOUT).ok();
            *cache = reply.map(|reply| parse_model_list(&reply));
        }
        let Some(models) = cache.as_ref() else { return true };
        let chosen = lock(&self.settings).get("model").and_then(Value::as_str).map(str::to_string);
        let current = match chosen {
            Some(name) => models.iter().find(|model| model.option.id == name),
            None => models.iter().find(|model| model.is_default),
        };
        current.is_none_or(|model| model.images)
    }
}
