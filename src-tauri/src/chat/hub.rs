//! L'hub delle chat: una per tab, ognuna con la sua sessione dell'agente, il
//! suo stato normalizzato e il canale verso il frontend. Trattiene anche le
//! richieste di permesso degli hook come card, finche' la chat e' in vista, o per
//! chi decide lontano dal PC (`permissions`, `remote`). Non conosce Tauri ne'
//! quale agente c'e' dietro: i comandi gli passano il contratto e la chiusura che
//! inoltra gli eventi, cosi' si prova con un agente finto.

use super::launch_book::LaunchBook;
use super::limits::{MAX_SEND_BYTES, MAX_TRANSCRIPT_HINTS, MAX_TRANSCRIPT_PATH_BYTES};
use super::model::{ChatCommand, ChatEvent, ChatFeatures, PermissionDecision, PermissionState};
use super::outgoing::OutgoingMessage;
use super::permissions::{
    final_state, is_hook_card, permission_card, remote_verdict, verdict_of, PermissionDesk, PermissionPrompt,
};
use super::remote::{HeldOutcome, HeldPermission, RemoteApprover, RemoteDecision, RemoteSlot};
use super::state::ChatState;
use crate::agents::{ChatBridge, ChatContext, ChatSession, ChatSink, Effort, PermissionMode, PermissionVerdict};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Dove l'hub consegna gli eventi di un tab (nell'app, un `Channel`). Non deve bloccare.
pub type ChatOutput = Arc<dyn Fn(ChatEvent) + Send + Sync>;

const KIB: usize = 1024;

/// Stato di un tab condiviso col sink dell'adattatore, che vive su altri thread.
struct Live {
    state: Mutex<ChatState>,
    /// `None` finche' il primo `Snapshot` non e' partito: niente deve precederlo.
    output: Mutex<Option<ChatOutput>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Live {
    fn new() -> Self {
        Self { state: Mutex::default(), output: Mutex::new(None) }
    }

    /// Applica un evento della sorgente e inoltra il risultato. L'inoltro avviene
    /// col lock dello stato in mano: e' quello che mantiene l'ordine fra thread
    /// diversi, e l'invio sul canale non blocca.
    fn dispatch(&self, event: ChatEvent) {
        let mut state = lock(&self.state);
        let events = state.apply(event);
        self.forward(events);
    }

    /// Da chiamare con il lock dello stato in mano.
    fn forward(&self, events: Vec<ChatEvent>) {
        let Some(output) = lock(&self.output).clone() else { return };
        events.into_iter().for_each(|event| output(event));
    }

    /// Il nuovo canale sostituisce il vecchio e riceve subito lo stato attuale.
    fn attach(&self, output: ChatOutput) {
        let state = lock(&self.state);
        *lock(&self.output) = Some(Arc::clone(&output));
        output(state.snapshot());
        if let Some(event) = state.usage_update() {
            output(event);
        }
    }
}

struct ChatTab {
    agent_id: String,
    session: Box<dyn ChatSession>,
    features: ChatFeatures,
    live: Arc<Live>,
}

impl ChatTab {
    /// Avvisa il frontend (se la sorgente non l'ha gia' fatto) e chiude la
    /// sessione. Il `Closed` passa dallo stesso `dispatch` della sorgente, cosi'
    /// ordine e flag di chiusura restano coerenti; nessun lock dell'hub e' in mano.
    fn shut_down(&self) {
        let already_closed = lock(&self.live.state).is_closed();
        if !already_closed {
            self.live.dispatch(ChatEvent::Closed { reason: None });
        }
        self.session.close();
    }
}

/// Il transcript che un hook ha indicato per un tab, con l'agente che l'ha detto.
struct TranscriptHint {
    agent_id: String,
    path: String,
}

/// Le chat aperte, i transcript noti e le richieste di permesso trattenute,
/// per id del tab; e i lanci dei terminali con la chat (`launch`).
#[derive(Default)]
pub struct ChatHub {
    tabs: Mutex<HashMap<String, Arc<ChatTab>>>,
    hints: Mutex<HashMap<String, TranscriptHint>>,
    permissions: PermissionDesk,
    remote: RemoteSlot,
    pub(super) launches: LaunchBook,
}

impl ChatHub {
    /// Apre la chat del tab, o la riaggancia se e' gia' aperta con lo stesso
    /// agente e la sorgente non ha chiuso (altrimenti la vecchia si chiude e se
    /// ne apre una nuova). Il primo evento sul canale e' sempre un `Snapshot`. Chiama
    /// `bridge.open` senza tenere lock dell'hub: puo' bloccare.
    pub fn open(
        &self,
        bridge: &dyn ChatBridge,
        agent_id: &str,
        ctx: ChatContext,
        output: ChatOutput,
    ) -> Result<ChatFeatures, String> {
        let tab_id = ctx.tab_id.clone();
        if let Some(existing) = self.tab(&tab_id) {
            if existing.agent_id == agent_id && !lock(&existing.live.state).is_closed() {
                existing.live.attach(output);
                return Ok(existing.features);
            }
            self.close(&tab_id);
        }
        let tab = Arc::new(open_tab(bridge, agent_id, ctx)?);
        tab.live.attach(output);
        // Due aperture concorrenti dello stesso tab: vince l'ultima, l'altra si chiude.
        let displaced = lock(&self.tabs).insert(tab_id, Arc::clone(&tab));
        if let Some(displaced) = displaced {
            displaced.shut_down();
        }
        Ok(tab.features)
    }

    /// Invia un messaggio dell'utente all'agente.
    pub fn send(&self, tab_id: &str, text: &str) -> Result<(), String> {
        self.send_message(tab_id, OutgoingMessage::text(text))
    }

    /// Wait for the new session before claiming attachments or sending input.
    pub fn wait_to_send(&self, tab_id: &str) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if self.live_tab(tab_id)?.session.ready_to_send() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("La sessione non è ancora pronta. Riprova tra qualche secondo.".to_string());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// fase 4a: chat. Invia un messaggio con i suoi allegati (gia' nella
    /// cartella della sessione): il testo puo' mancare se c'e' almeno un allegato.
    pub fn send_message(&self, tab_id: &str, message: OutgoingMessage) -> Result<(), String> {
        if message.text.trim().is_empty() && message.attachments.is_empty() {
            return Err("Il messaggio e' vuoto".to_string());
        }
        if message.text.len() > MAX_SEND_BYTES {
            return Err(format!("Il messaggio e' troppo lungo (massimo {} KiB)", MAX_SEND_BYTES / KIB));
        }
        let tab = self.live_tab(tab_id)?;
        tab.session.send_message(message).map_err(|e| format!("invio del messaggio non riuscito: {e}"))
    }

    /// fase 4a: chat. Cambia il modello della sessione (gia' validato dal chiamante).
    pub fn set_model(&self, tab_id: &str, model: &str) -> Result<(), String> {
        let tab = self.live_tab(tab_id)?;
        tab.session.set_model(model).map_err(|e| format!("cambio di modello non riuscito: {e}"))
    }

    /// fase 4a: chat. Cambia il ragionamento della sessione (gia' validato dal chiamante).
    pub fn set_effort(&self, tab_id: &str, effort: Effort) -> Result<(), String> {
        let tab = self.live_tab(tab_id)?;
        tab.session.set_effort(effort).map_err(|e| format!("cambio di ragionamento non riuscito: {e}"))
    }

    /// fase 4a: chat. Cambia la modalita' di permesso della sessione.
    pub fn set_mode(&self, tab_id: &str, mode: PermissionMode) -> Result<(), String> {
        let tab = self.live_tab(tab_id)?;
        tab.session.set_mode(mode).map_err(|e| format!("cambio di modalità non riuscito: {e}"))
    }

    /// L'agente della chat aperta del tab, se la sorgente non e' finita.
    pub fn agent_of(&self, tab_id: &str) -> Option<String> {
        self.live_tab(tab_id).ok().map(|tab| tab.agent_id.clone())
    }

    /// Interrompe il turno in corso, se l'agente lo permette.
    pub fn interrupt(&self, tab_id: &str) -> Result<(), String> {
        let tab = self.live_tab(tab_id)?;
        if !tab.features.interrupt {
            return Err("L'agente non permette di interrompere dalla chat".to_string());
        }
        run(&tab, ChatCommand::Interrupt, "interruzione")
    }

    /// Risponde a una richiesta di permesso ancora aperta, con una delle risposte che offre.
    pub fn reply_permission(&self, tab_id: &str, id: &str, decision: PermissionDecision) -> Result<(), String> {
        let tab = self.live_tab(tab_id)?;
        if !tab.features.permission_reply {
            return Err("L'agente non permette di rispondere ai permessi dalla chat".to_string());
        }
        {
            let state = lock(&tab.live.state);
            let options = state.open_permission(id).ok_or("Richiesta di permesso non trovata o gia' risposta")?;
            if !options.contains(&decision) {
                return Err("Risposta non prevista da questa richiesta di permesso".to_string());
            }
        }
        if is_hook_card(id) {
            if !self.permissions.answer(tab_id, id, verdict_of(decision)?) {
                return Err("La richiesta di permesso non e' piu' in attesa".to_string());
            }
            return Ok(());
        }
        run(&tab, ChatCommand::ReplyPermission { id: id.to_string(), decision }, "risposta al permesso")
    }

    /// L'utente ha scelto la vista del tab: solo con la chat in vista le
    /// richieste di permesso diventano card. Passare al terminale rilascia
    /// quelle in attesa, che l'agente mostra nel suo dialogo.
    pub fn set_chat_visible(&self, tab_id: &str, visible: bool) {
        self.permissions.set_chat_visible(tab_id, visible);
    }

    /// Registra chi puo' decidere i permessi lontano dal PC.
    pub fn set_remote_approver(&self, approver: Arc<dyn RemoteApprover>) {
        self.remote.set(approver);
    }

    /// Chi decideva da lontano non puo' piu' farlo: le richieste che solo lui vedeva
    /// passano al terminale.
    pub fn remote_approver_left(&self) {
        self.permissions.release_without_card();
    }

    /// La finestra dell'app e' passata in primo piano, o non lo e' piu'.
    pub fn set_foreground(&self, foreground: bool) {
        self.permissions.set_foreground(foreground);
    }

    /// La risposta di chi decide da lontano alla richiesta trattenuta `id` del tab.
    /// `false` = gia' decisa altrove, rilasciata o scaduta: non e' stato fatto nulla.
    pub fn decide_remotely(&self, tab_id: &str, id: &str, decision: RemoteDecision) -> bool {
        self.permissions.answer(tab_id, id, remote_verdict(decision))
    }

    /// Una richiesta di permesso di un hook del tab. Se la chat del tab e'
    /// aperta per lo stesso agente, risponde ai permessi ed e' in vista, la
    /// mostra come card e aspetta il clic (al massimo `timeout`). Se qualcuno puo'
    /// decidere da lontano la riceve anche lui, e con la finestra non in primo piano
    /// la si trattiene pure senza card: vince la prima risposta. Altrimenti risponde
    /// subito. `None` = nessuna decisione: l'agente chiede nel suo terminale.
    /// `abandoned()` = l'hook non aspetta piu'. Blocca: da chiamare fuori dal main
    /// thread, senza lock dell'hub in mano.
    pub fn ask_permission(
        &self,
        tab_id: &str,
        agent_id: &str,
        prompt: &PermissionPrompt,
        timeout: Duration,
        abandoned: &dyn Fn() -> bool,
    ) -> Option<PermissionVerdict> {
        let chat = self.live_tab(tab_id).ok().filter(|tab| tab.agent_id == agent_id && tab.features.permission_reply);
        let remote = self.remote.available();
        let as_card = chat.as_ref().and_then(|_| self.permissions.enqueue(tab_id));
        let pending = as_card.or_else(|| remote.as_ref().and_then(|_| self.permissions.enqueue_unseen(tab_id)))?;
        let id = pending.id.clone();
        let card = chat.filter(|_| pending.card);
        let show = |state| {
            if let Some(tab) = &card {
                tab.live.dispatch(ChatEvent::Upsert { item: permission_card(&id, prompt, state) });
            }
        };
        let started = Instant::now();
        show(PermissionState::Open);
        if let Some(remote) = &remote {
            remote.held(&HeldPermission {
                id: id.clone(),
                tab_id: tab_id.to_string(),
                agent_id: agent_id.to_string(),
                prompt: prompt.clone(),
                expires_in: timeout,
            });
            // Chi decideva da lontano puo' essersene andato prima che la richiesta fosse in attesa.
            if !remote.available() {
                self.permissions.release_without_card();
            }
        }
        let chat_gone = || card.as_ref().is_some_and(|tab| !self.is_current(tab_id, tab));
        let verdict = self.permissions.wait(pending, timeout, &|| abandoned() || chat_gone());
        let hook_gone = abandoned();
        show(final_state(verdict.as_ref(), hook_gone));
        if let Some(remote) = &remote {
            remote.settled(&id, HeldOutcome::of(verdict.as_ref(), hook_gone, started.elapsed() >= timeout));
        }
        verdict
    }

    /// Chiude la chat del tab (idempotente). Se la sorgente non ha gia' chiuso,
    /// il frontend riceve un `Closed`.
    pub fn close(&self, tab_id: &str) {
        let tab = lock(&self.tabs).remove(tab_id);
        if let Some(tab) = tab {
            tab.shut_down();
        }
        self.permissions.release_cards(tab_id);
    }

    /// Il terminale del tab e' finito: chiude la chat e dimentica transcript e vista.
    pub fn forget_tab(&self, tab_id: &str) {
        self.close(tab_id);
        lock(&self.hints).remove(tab_id);
        self.permissions.forget_tab(tab_id);
    }

    /// Ricorda l'ultimo transcript indicato da un hook del tab (sostituisce il
    /// precedente). Non lo valida: lo fa l'adattatore quando lo legge. Un path
    /// vuoto o enorme si ignora.
    pub fn remember_transcript(&self, tab_id: &str, agent_id: &str, path: &str) {
        if path.is_empty() || path.len() > MAX_TRANSCRIPT_PATH_BYTES {
            return;
        }
        let mut hints = lock(&self.hints);
        if hints.len() >= MAX_TRANSCRIPT_HINTS && !hints.contains_key(tab_id) {
            hints.clear();
        }
        hints.insert(tab_id.to_string(), TranscriptHint { agent_id: agent_id.to_string(), path: path.to_string() });
    }

    /// Il transcript ricordato per il tab, se l'ha indicato lo stesso agente.
    pub fn transcript_hint(&self, tab_id: &str, agent_id: &str) -> Option<String> {
        let hints = lock(&self.hints);
        hints.get(tab_id).filter(|hint| hint.agent_id == agent_id).map(|hint| hint.path.clone())
    }

    /// Consegna un frame di un hook alla chat aperta del tab, se e' dello stesso
    /// agente e la sorgente non ha chiuso; altrimenti lo scarta. Chiama la
    /// sessione senza lock dell'hub.
    pub fn frame(&self, tab_id: &str, agent_id: &str, frame: &Value) {
        let Some(tab) = self.tab(tab_id) else { return };
        if tab.agent_id == agent_id && !lock(&tab.live.state).is_closed() {
            tab.session.on_frame(frame);
        }
    }

    /// Consegna il transcript indicato da un hook alla chat aperta del tab, se e'
    /// dello stesso agente e la sorgente non ha chiuso: l'adattatore puo'
    /// rileggerlo (es. la chat si e' aperta prima di conoscere il path).
    pub fn transcript(&self, tab_id: &str, agent_id: &str, path: &str) {
        let Some(tab) = self.tab(tab_id) else { return };
        if tab.agent_id == agent_id && !lock(&tab.live.state).is_closed() {
            tab.session.on_transcript(path);
        }
    }

    /// Chiude tutte le chat (uscita dall'app).
    pub fn close_all(&self) {
        let tabs: Vec<_> = lock(&self.tabs).drain().map(|(_, tab)| tab).collect();
        tabs.iter().for_each(|tab| tab.shut_down());
        self.permissions.release_all();
    }

    fn tab(&self, tab_id: &str) -> Option<Arc<ChatTab>> {
        lock(&self.tabs).get(tab_id).cloned()
    }

    /// `tab` e' ancora la chat aperta del tab e la sorgente non ha chiuso.
    fn is_current(&self, tab_id: &str, tab: &Arc<ChatTab>) -> bool {
        self.tab(tab_id).is_some_and(|now| Arc::ptr_eq(&now, tab)) && !lock(&tab.live.state).is_closed()
    }

    /// La chat del tab, se esiste e la sorgente non e' finita.
    fn live_tab(&self, tab_id: &str) -> Result<Arc<ChatTab>, String> {
        let tab = self.tab(tab_id).ok_or("Nessuna chat aperta per questo tab")?;
        if lock(&tab.live.state).is_closed() {
            return Err("La sessione dell'agente e' terminata".to_string());
        }
        Ok(tab)
    }
}

fn run(tab: &ChatTab, command: ChatCommand, what: &str) -> Result<(), String> {
    tab.session.send(command).map_err(|e| format!("{what} non riuscito: {e}"))
}

/// Apre la sorgente e ne allinea lo stato: la sessione e' la fonte di verita'
/// del primo `Snapshot`.
fn open_tab(bridge: &dyn ChatBridge, agent_id: &str, ctx: ChatContext) -> Result<ChatTab, String> {
    let live = Arc::new(Live::new());
    let sink = {
        let live = Arc::clone(&live);
        ChatSink::new(move |event| live.dispatch(event))
    };
    let session = bridge.open(ctx, sink).map_err(|e| format!("Impossibile aprire la chat: {e}"))?;
    let items = match session.snapshot() {
        Ok(items) => items,
        Err(e) => {
            session.close();
            return Err(format!("Impossibile leggere la conversazione: {e}"));
        }
    };
    live.dispatch(ChatEvent::Snapshot { items });
    Ok(ChatTab { agent_id: agent_id.to_string(), session, features: bridge.features(), live })
}
