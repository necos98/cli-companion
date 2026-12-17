//! Dalle notifiche e richieste in diretta del server di Codex agli elementi
//! della chat. Logica pura: `Conversation` tiene la lista del thread seguito e,
//! per ogni messaggio, dice cosa inoltrare all'hub (upsert idempotenti con id
//! stabili, testo in streaming come `AppendText`). Quello che non conosce lo
//! ignora: il protocollo e' sperimentale.
//!
//! Gli id sono quelli di Codex (`item.id`), con un prefisso per tipo; i turni
//! sono `turn:<id>`, le richieste del server `permission:<id>` e
//! `question:<id>`. Un `Upsert` ripetuto sostituisce, come richiede il contratto.

use super::items::{chat_item, file_diffs, readable_command, reasoning_id, text_id, tool_id};
use super::wire::{card_options, offered_decisions, request_key, str_of, thread_of, ApprovalKind};
use crate::chat::{
    ChatEvent, ChatItem, ChatOrigin, ChatSessionUsage, ChatUsage, NoticeLevel, PermissionDecision, PermissionState,
    TodoEntry, TodoStatus, ToolStatus, TurnOutcome, MAX_ITEMS, MAX_TODO_ITEMS,
};
use serde_json::Value;
use std::collections::HashMap;

/// Byte di testo tenuti per elemento (l'hub ne mostra di meno).
const MAX_TEXT_KEEP: usize = 256 * 1024;
/// Oltre questa quantita' l'output di un comando non si aggiorna a ogni pezzo
/// (ogni aggiornamento rimanda l'elemento intero): arriva intero alla fine.
const MAX_LIVE_OUTPUT: usize = 8 * 1024;
/// Avvisi diversi ricordati per non ripeterli a ogni turno.
const MAX_SEEN_WARNINGS: usize = 32;
/// Output di uno strumento rimasto in corso quando il turno e' finito male.
const INTERRUPTED: &str = "Interrotto";
const PERMISSION_PREFIX: &str = "permission:";
const QUESTION_PREFIX: &str = "question:";
const QUESTION_IN_TERMINAL: &str = "Codex ha una domanda: rispondi nel terminale";
const PERMISSIONS_IN_TERMINAL: &str = "Codex chiede permessi aggiuntivi: rispondi nel terminale";
const APPROVAL_IN_TERMINAL: &str = "Codex chiede un'approvazione: rispondi nel terminale";
const FILE_CHANGES: &str = "Modifiche ai file";
const COMMAND_TOOL: &str = "exec_command";
const PATCH_TOOL: &str = "apply_patch";

/// L'id dell'anteprima di un messaggio scritto dalla chat, finche' il server
/// non lo restituisce con lo stesso `clientId`.
pub(super) fn local_user_id(client_id: &str) -> String {
    format!("user:local:{client_id}")
}

/// Una richiesta del server in attesa della risposta dell'utente.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PendingRequest {
    /// L'`id` JSON-RPC della richiesta: la risposta lo riporta.
    pub rpc_id: Value,
    /// `Some` per un permesso a cui la chat sa rispondere; `None` per una domanda (si risponde nel terminale).
    pub kind: Option<ApprovalKind>,
}

/// Le parti di un ragionamento viste finora (il riassunto ha piu' parti).
#[derive(Debug, Default)]
struct ReasoningParts {
    last_index: Option<i64>,
    /// Sono arrivati delta del riassunto: il testo grezzo non serve.
    summary: bool,
}

/// La conversazione del thread seguito, ricostruita dagli eventi.
#[derive(Debug, Default)]
pub(super) struct Conversation {
    thread: Option<String>,
    cwd: Option<String>,
    items: Vec<ChatItem>,
    /// Il turno attivo (serve a `turn/steer` e `turn/interrupt`).
    turn: Option<String>,
    usage: Option<ChatUsage>,
    /// Token (ingresso, uscita) del thread all'inizio del turno, per ricavare quelli del turno.
    usage_base: Option<(u64, u64)>,
    /// Richieste del server aperte, per id dell'elemento.
    requests: HashMap<String, PendingRequest>,
    reasoning: HashMap<String, ReasoningParts>,
    seen_warnings: Vec<String>,
    /// Per gli id inventati quando il server non ne manda.
    seq: u64,
}

impl Conversation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> Vec<ChatItem> {
        self.items.clone()
    }

    pub fn thread(&self) -> Option<&str> {
        self.thread.as_deref()
    }

    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// Il turno attivo, se c'e'.
    pub fn active_turn(&self) -> Option<&str> {
        self.turn.as_deref()
    }

    /// Segue il thread `thread` (di cartella `cwd`). Se e' un altro thread
    /// (il terminale ne ha aperto uno nuovo) la conversazione riparte vuota e
    /// restituisce `true`; per lo stesso thread aggiorna solo la cartella.
    pub fn follow(&mut self, thread: &str, cwd: Option<&str>) -> bool {
        if let Some(cwd) = cwd {
            self.cwd = Some(cwd.to_string());
        }
        if self.thread.as_deref() == Some(thread) {
            return false;
        }
        self.thread = Some(thread.to_string());
        self.reset(Vec::new(), None);
        true
    }

    /// Rimpiazza la conversazione con la storia letta dal server (apertura e
    /// riconnessione); `active_turn` e' il turno ancora in corso.
    pub fn reset(&mut self, mut items: Vec<ChatItem>, active_turn: Option<String>) {
        let excess = items.len().saturating_sub(MAX_ITEMS);
        items.drain(..excess);
        self.items = items;
        self.turn = active_turn;
        self.usage = None;
        self.usage_base = None;
        self.requests.clear();
        self.reasoning.clear();
    }

    /// Un messaggio scritto nella chat compare subito, con un id provvisorio
    /// che l'elemento del server (stesso `clientId`) sostituira'.
    pub fn sent_from_chat(&mut self, client_id: &str, text: &str) -> (String, Vec<ChatEvent>) {
        let id = local_user_id(client_id);
        let text = text.to_string();
        let item = ChatItem::User { id: id.clone(), text, origin: ChatOrigin::Chat, truncated: false };
        (id, vec![self.store(item)])
    }

    /// Il messaggio provvisorio non e' stato consegnato: via.
    pub fn unsent(&mut self, local_id: &str) -> Vec<ChatEvent> {
        self.remove(local_id)
    }

    /// Applica una notifica del server; restituisce cio' che l'hub deve sapere.
    pub fn apply_notification(&mut self, method: &str, params: &Value) -> Vec<ChatEvent> {
        // Un avviso puo' non appartenere a nessun thread.
        if method == "warning" {
            return if self.is_other_thread(params) { Vec::new() } else { self.warning(params) };
        }
        let Some(thread) = thread_of(params) else { return Vec::new() };
        if self.thread.as_deref() != Some(thread) {
            return Vec::new();
        }
        match method {
            "turn/started" => self.turn_started(params),
            "turn/completed" => self.turn_completed(params),
            "item/started" => self.item(params, true),
            "item/completed" => self.item(params, false),
            "item/agentMessage/delta" => self.agent_delta(params),
            "item/reasoning/summaryTextDelta" => self.reasoning_delta(params, false),
            "item/reasoning/textDelta" => self.reasoning_delta(params, true),
            "item/commandExecution/outputDelta" => self.command_output(params),
            "item/fileChange/patchUpdated" => self.patch_updated(params),
            "turn/plan/updated" => self.plan_updated(params),
            "thread/tokenUsage/updated" => self.usage_updated(params),
            "serverRequest/resolved" => self.request_resolved(params),
            "error" => self.error(params),
            "model/rerouted" => self.rerouted(params),
            "thread/compacted" => self.compacted(params),
            _ => Vec::new(),
        }
    }

    /// Applica una richiesta del server (un'approvazione o una domanda).
    pub fn apply_request(&mut self, id: &Value, method: &str, params: &Value) -> Vec<ChatEvent> {
        if self.is_other_thread(params) {
            return Vec::new();
        }
        match method {
            "item/commandExecution/requestApproval" => self.approval(id, params, ApprovalKind::Command),
            "item/fileChange/requestApproval" => self.approval(id, params, ApprovalKind::FileChange),
            "item/permissions/requestApproval"
            | "item/tool/requestUserInput"
            | "mcpServer/elicitation/request"
            | "applyPatchApproval"
            | "execCommandApproval" => self.question(id, method, params),
            _ => Vec::new(),
        }
    }

    /// La richiesta aperta dell'elemento `card_id`, se la chat sa rispondere.
    pub fn pending_request(&self, card_id: &str) -> Option<PendingRequest> {
        self.requests.get(card_id).filter(|request| request.kind.is_some()).cloned()
    }

    /// La chat ha risposto al permesso `card_id`.
    pub fn answered(&mut self, card_id: &str, decision: PermissionDecision) -> Vec<ChatEvent> {
        self.requests.remove(card_id);
        self.set_permission_state(card_id, PermissionState::Answered { decision })
    }

    /// Le richieste di un'altra connessione non valgono piu' (riconnessione).
    pub fn forget_requests(&mut self) {
        self.requests.clear();
    }

    fn is_other_thread(&self, params: &Value) -> bool {
        thread_of(params).is_some_and(|thread| self.thread.as_deref() != Some(thread))
    }

    // --- elementi ---

    fn find(&self, id: &str) -> Option<usize> {
        self.items.iter().rposition(|item| item.id() == id)
    }

    /// Inserisce in coda o sostituisce sul posto.
    fn store(&mut self, item: ChatItem) -> ChatEvent {
        match self.find(item.id()) {
            Some(at) => self.items[at] = item.clone(),
            None => {
                self.items.push(item.clone());
                if self.items.len() > MAX_ITEMS {
                    self.items.remove(0);
                }
            }
        }
        ChatEvent::Upsert { item }
    }

    fn remove(&mut self, id: &str) -> Vec<ChatEvent> {
        let Some(at) = self.find(id) else { return Vec::new() };
        self.items.remove(at);
        vec![ChatEvent::Remove { id: id.to_string() }]
    }

    /// Un id nuovo per un elemento di cui il server non da' la chiave.
    fn invented_id(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}:{}", self.seq)
    }

    /// Uno strumento: se la nuova versione non ha output, resta quello gia'
    /// raccolto dai pezzi in streaming.
    fn store_tool(&mut self, mut item: ChatItem) -> ChatEvent {
        if let ChatItem::Tool { id, output, .. } = &mut item {
            if output.is_none() {
                if let Some(ChatItem::Tool { output: earlier, .. }) = self.find(id).map(|at| &self.items[at]) {
                    *output = earlier.clone();
                }
            }
        }
        self.store(item)
    }

    fn set_permission_state(&mut self, card_id: &str, state: PermissionState) -> Vec<ChatEvent> {
        let Some(at) = self.find(card_id) else { return Vec::new() };
        match &mut self.items[at] {
            ChatItem::Permission { state: current, .. } => *current = state,
            _ => return Vec::new(),
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    // --- turni ---

    fn turn_started(&mut self, params: &Value) -> Vec<ChatEvent> {
        self.turn = params.get("turn").and_then(|turn| str_of(turn, "id")).map(str::to_string);
        self.usage = None;
        self.usage_base = None;
        Vec::new()
    }

    fn turn_completed(&mut self, params: &Value) -> Vec<ChatEvent> {
        let turn = params.get("turn");
        let outcome = match turn.and_then(|turn| str_of(turn, "status")) {
            Some("interrupted") => TurnOutcome::Interrupted,
            Some("failed") => TurnOutcome::Failed,
            _ => TurnOutcome::Ok,
        };
        let turn_id = match turn.and_then(|turn| str_of(turn, "id")).map(str::to_string).or_else(|| self.turn.clone()) {
            Some(id) => id,
            None => self.invented_id("turn"),
        };
        let mut events = self.settle(outcome);
        if outcome == TurnOutcome::Ok {
            // Il nuovo tentativo e' andato a buon fine: l'avviso non serve piu'.
            events.extend(self.remove(&format!("retry:{turn_id}")));
        }
        if outcome == TurnOutcome::Failed {
            if let Some(message) = turn.and_then(|turn| turn.get("error")).and_then(|error| str_of(error, "message")) {
                let notice = ChatItem::Notice {
                    id: format!("error:{turn_id}"),
                    level: NoticeLevel::Error,
                    text: message.to_string(),
                };
                events.push(self.store(notice));
            }
        }
        self.turn = None;
        let usage = self.usage.take();
        self.usage_base = None;
        events.push(self.store(ChatItem::TurnEnd { id: format!("turn:{turn_id}"), outcome, usage }));
        events
    }

    /// Chiude cio' che il turno lascia aperto: testo in streaming, strumenti in
    /// corso, permessi in attesa, domande (si rispondono nel terminale).
    fn settle(&mut self, outcome: TurnOutcome) -> Vec<ChatEvent> {
        self.reasoning.clear();
        let mut events = Vec::new();
        let mut questions = Vec::new();
        for item in &mut self.items {
            let changed = match item {
                ChatItem::Assistant { streaming, .. } | ChatItem::Reasoning { streaming, .. } if *streaming => {
                    *streaming = false;
                    true
                }
                ChatItem::Tool { status, output, .. }
                    if matches!(status, ToolStatus::Running | ToolStatus::Pending) =>
                {
                    if outcome == TurnOutcome::Ok {
                        *status = ToolStatus::Done;
                    } else {
                        *status = ToolStatus::Error;
                        output.get_or_insert_with(|| INTERRUPTED.to_string());
                    }
                    true
                }
                ChatItem::Permission { state, .. } if *state == PermissionState::Open => {
                    *state = PermissionState::Expired;
                    true
                }
                ChatItem::Question { id, .. } => {
                    questions.push(id.clone());
                    false
                }
                _ => false,
            };
            if changed {
                events.push(ChatEvent::Upsert { item: item.clone() });
            }
        }
        self.requests.clear();
        for id in questions {
            events.extend(self.remove(&id));
        }
        events
    }

    // --- elementi in diretta ---

    /// `item/started` e `item/completed`: l'elemento intero.
    fn item(&mut self, params: &Value, started: bool) -> Vec<ChatEvent> {
        let Some(item) = params.get("item") else { return Vec::new() };
        let kind = str_of(item, "type").unwrap_or_default();
        let item_id = str_of(item, "id").unwrap_or_default();
        let mut events = Vec::new();
        if kind == "userMessage" {
            // Il messaggio scritto dalla chat torna con il suo `clientId`: l'anteprima si toglie.
            if let Some(client) = str_of(item, "clientId") {
                events.extend(self.remove(&local_user_id(client)));
            }
        }
        if kind == "reasoning" && !started {
            self.reasoning.remove(item_id);
        }
        match chat_item(item, started, self.cwd.as_deref()) {
            Some(built @ ChatItem::Tool { .. }) => events.push(self.store_tool(built)),
            Some(built) => events.push(self.store(built)),
            // Un messaggio o un ragionamento finito senza testo non ha nulla da mostrare.
            None if !started => {
                events.extend(self.remove(&text_id(item_id)));
                events.extend(self.remove(&reasoning_id(item_id)));
            }
            None => {}
        }
        events
    }

    /// Testo che cresce: nasce al primo pezzo e poi si accoda finche' e' in streaming.
    fn stream_text(&mut self, id: String, delta: &str, reasoning: bool) -> Vec<ChatEvent> {
        let Some(at) = self.find(&id) else {
            let text = delta.to_string();
            let item = if reasoning {
                ChatItem::Reasoning { id, text, streaming: true, truncated: false }
            } else {
                ChatItem::Assistant { id, text, streaming: true, truncated: false }
            };
            return vec![self.store(item)];
        };
        match &mut self.items[at] {
            ChatItem::Assistant { text, streaming: true, .. } | ChatItem::Reasoning { text, streaming: true, .. } => {
                if text.len() + delta.len() > MAX_TEXT_KEEP {
                    return Vec::new();
                }
                text.push_str(delta);
                vec![ChatEvent::AppendText { id, delta: delta.to_string() }]
            }
            _ => Vec::new(),
        }
    }

    fn agent_delta(&mut self, params: &Value) -> Vec<ChatEvent> {
        let (Some(item_id), Some(delta)) = (str_of(params, "itemId"), str_of(params, "delta")) else {
            return Vec::new();
        };
        self.stream_text(text_id(item_id), delta, false)
    }

    /// Il riassunto del ragionamento (`raw` = false) o il testo grezzo (solo se non c'e' un riassunto).
    fn reasoning_delta(&mut self, params: &Value, raw: bool) -> Vec<ChatEvent> {
        let (Some(item_id), Some(delta)) = (str_of(params, "itemId"), str_of(params, "delta")) else {
            return Vec::new();
        };
        let index_key = if raw { "contentIndex" } else { "summaryIndex" };
        let index = params.get(index_key).and_then(Value::as_i64).unwrap_or(0);
        let parts = self.reasoning.entry(item_id.to_string()).or_default();
        if raw && parts.summary {
            return Vec::new();
        }
        parts.summary |= !raw;
        // Una parte nuova del riassunto va a capo con una riga vuota.
        let new_part = parts.last_index.is_some_and(|last| last != index);
        parts.last_index = Some(index);
        let text = if new_part { format!("\n\n{delta}") } else { delta.to_string() };
        self.stream_text(reasoning_id(item_id), &text, true)
    }

    fn command_output(&mut self, params: &Value) -> Vec<ChatEvent> {
        let (Some(item_id), Some(delta)) = (str_of(params, "itemId"), str_of(params, "delta")) else {
            return Vec::new();
        };
        let Some(at) = self.find(&tool_id(item_id)) else { return Vec::new() };
        match &mut self.items[at] {
            ChatItem::Tool { output, status: ToolStatus::Running, .. } => {
                let text = output.get_or_insert_with(String::new);
                if text.len() + delta.len() > MAX_LIVE_OUTPUT {
                    return Vec::new();
                }
                text.push_str(delta);
            }
            _ => return Vec::new(),
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    fn patch_updated(&mut self, params: &Value) -> Vec<ChatEvent> {
        let Some(item_id) = str_of(params, "itemId") else { return Vec::new() };
        let Some(at) = self.find(&tool_id(item_id)) else { return Vec::new() };
        let updated = file_diffs(params.get("changes"), self.cwd.as_deref());
        match &mut self.items[at] {
            ChatItem::Tool { diffs, .. } if !updated.is_empty() => *diffs = updated,
            _ => return Vec::new(),
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    fn plan_updated(&mut self, params: &Value) -> Vec<ChatEvent> {
        let steps = params.get("plan").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let items: Vec<TodoEntry> = steps
            .iter()
            .filter_map(|step| {
                let status = match str_of(step, "status") {
                    Some("completed") => TodoStatus::Done,
                    Some("inProgress") => TodoStatus::InProgress,
                    _ => TodoStatus::Pending,
                };
                Some(TodoEntry { text: str_of(step, "step")?.to_string(), status })
            })
            .take(MAX_TODO_ITEMS)
            .collect();
        if items.is_empty() {
            return Vec::new();
        }
        let turn = str_of(params, "turnId").map(str::to_string).or_else(|| self.turn.clone()).unwrap_or_default();
        vec![self.store(ChatItem::Todo { id: format!("todo:{turn}"), items })]
    }

    /// I token del turno: la differenza fra il totale del thread e quello all'inizio del turno.
    fn usage_updated(&mut self, params: &Value) -> Vec<ChatEvent> {
        let Some(usage) = params.get("tokenUsage") else { return Vec::new() };
        let count = |scope: &str, key: &str| usage.get(scope).and_then(|scope| scope.get(key)).and_then(Value::as_u64);
        let session = ChatSessionUsage {
            input_tokens: count("total", "inputTokens"),
            output_tokens: count("total", "outputTokens"),
            context_tokens: count("last", "totalTokens"),
            context_window: usage.get("modelContextWindow").and_then(Value::as_u64).filter(|window| *window > 0),
        };
        let events = if session.input_tokens.is_some()
            || session.output_tokens.is_some()
            || session.context_tokens.is_some()
            || session.context_window.is_some()
        {
            vec![ChatEvent::UsageUpdated { usage: session }]
        } else {
            Vec::new()
        };
        let (Some(total_in), Some(total_out)) = (session.input_tokens, session.output_tokens) else {
            return events;
        };
        // Il primo aggiornamento del turno dice anche quanto era il totale prima:
        // `last` e' quello dell'ultima richiesta al modello.
        let last_in = count("last", "inputTokens").unwrap_or(0);
        let last_out = count("last", "outputTokens").unwrap_or(0);
        let before = (total_in.saturating_sub(last_in), total_out.saturating_sub(last_out));
        let base = *self.usage_base.get_or_insert(before);
        self.usage = Some(ChatUsage {
            input_tokens: total_in.saturating_sub(base.0),
            output_tokens: total_out.saturating_sub(base.1),
        });
        events
    }

    // --- avvisi ---

    fn warning(&mut self, params: &Value) -> Vec<ChatEvent> {
        let Some(message) = str_of(params, "message") else { return Vec::new() };
        if self.seen_warnings.iter().any(|seen| seen == message) {
            return Vec::new();
        }
        if self.seen_warnings.len() >= MAX_SEEN_WARNINGS {
            self.seen_warnings.remove(0);
        }
        self.seen_warnings.push(message.to_string());
        let id = self.invented_id("warning");
        vec![self.store(ChatItem::Notice { id, level: NoticeLevel::Warn, text: message.to_string() })]
    }

    /// Un errore: se il server riprova e' un avviso (uno solo per turno, che
    /// si aggiorna), altrimenti l'errore del turno.
    fn error(&mut self, params: &Value) -> Vec<ChatEvent> {
        let error = params.get("error");
        let message = error.and_then(|error| str_of(error, "message")).unwrap_or("Errore di Codex");
        let turn = str_of(params, "turnId").unwrap_or("turn");
        if params.get("willRetry").and_then(Value::as_bool).unwrap_or(false) {
            let text = message.to_string();
            return vec![self.store(ChatItem::Notice { id: format!("retry:{turn}"), level: NoticeLevel::Warn, text })];
        }
        let details = error.and_then(|error| str_of(error, "additionalDetails")).filter(|d| !message.contains(d));
        let text = details.map_or_else(|| message.to_string(), |details| format!("{message}: {details}"));
        vec![self.store(ChatItem::Notice { id: format!("error:{turn}"), level: NoticeLevel::Error, text })]
    }

    fn rerouted(&mut self, params: &Value) -> Vec<ChatEvent> {
        let (Some(from), Some(to)) = (str_of(params, "fromModel"), str_of(params, "toModel")) else {
            return Vec::new();
        };
        let id = self.invented_id("rerouted");
        vec![self.store(ChatItem::Notice {
            id,
            level: NoticeLevel::Info,
            text: format!("Codex ha cambiato modello: da {from} a {to}"),
        })]
    }

    fn compacted(&mut self, params: &Value) -> Vec<ChatEvent> {
        let turn = str_of(params, "turnId").unwrap_or("turn");
        let text = "Contesto compattato".to_string();
        vec![self.store(ChatItem::Notice { id: format!("compacted:{turn}"), level: NoticeLevel::Info, text })]
    }

    // --- richieste del server ---

    fn approval(&mut self, rpc_id: &Value, params: &Value, kind: ApprovalKind) -> Vec<ChatEvent> {
        let card = format!("{PERMISSION_PREFIX}{}", request_key(rpc_id));
        let offered = offered_decisions(params);
        let reason = str_of(params, "reason");
        let (tool, summary, resources) = match kind {
            ApprovalKind::Command => {
                let command = readable_command(params).unwrap_or_default();
                let summary = match reason {
                    Some(reason) => format!("{command}\n{reason}"),
                    None => command,
                };
                let resources: Vec<String> = str_of(params, "cwd").map(str::to_string).into_iter().collect();
                (COMMAND_TOOL, summary, resources)
            }
            ApprovalKind::FileChange => {
                let mut resources = self.changed_paths(params);
                resources.extend(str_of(params, "grantRoot").map(str::to_string));
                (PATCH_TOOL, reason.unwrap_or(FILE_CHANGES).to_string(), resources)
            }
        };
        self.requests.insert(card.clone(), PendingRequest { rpc_id: rpc_id.clone(), kind: Some(kind) });
        vec![self.store(ChatItem::Permission {
            id: card,
            tool: tool.to_string(),
            summary,
            resources,
            options: card_options(kind, offered.as_deref()),
            state: PermissionState::Open,
        })]
    }

    /// I file che la modifica in attesa tocca, se l'elemento dello strumento e' gia' noto.
    fn changed_paths(&self, params: &Value) -> Vec<String> {
        let Some(item_id) = str_of(params, "itemId") else { return Vec::new() };
        match self.find(&tool_id(item_id)).map(|at| &self.items[at]) {
            Some(ChatItem::Tool { diffs, .. }) => diffs.iter().map(|diff| diff.path.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// Una richiesta a cui la chat non risponde: una domanda, da rispondere nel terminale.
    fn question(&mut self, rpc_id: &Value, method: &str, params: &Value) -> Vec<ChatEvent> {
        let card = format!("{QUESTION_PREFIX}{}", request_key(rpc_id));
        let first = params.get("questions").and_then(|questions| questions.get(0));
        let prompt = match method {
            "item/tool/requestUserInput" => {
                first.and_then(|question| str_of(question, "question").or_else(|| str_of(question, "header")))
            }
            "mcpServer/elicitation/request" => str_of(params, "message"),
            _ => str_of(params, "reason"),
        };
        let fallback = match method {
            "item/tool/requestUserInput" | "mcpServer/elicitation/request" => QUESTION_IN_TERMINAL,
            "item/permissions/requestApproval" => PERMISSIONS_IN_TERMINAL,
            _ => APPROVAL_IN_TERMINAL,
        };
        let choices: Vec<String> = first
            .and_then(|question| question.get("options"))
            .and_then(Value::as_array)
            .map(|options| options.iter().filter_map(|option| str_of(option, "label")).map(str::to_string).collect())
            .unwrap_or_default();
        self.requests.insert(card.clone(), PendingRequest { rpc_id: rpc_id.clone(), kind: None });
        vec![self.store(ChatItem::Question { id: card, prompt: prompt.unwrap_or(fallback).to_string(), choices })]
    }

    /// `serverRequest/resolved`: qualcuno ha risposto (la chat, o il terminale).
    fn request_resolved(&mut self, params: &Value) -> Vec<ChatEvent> {
        let Some(request_id) = params.get("requestId") else { return Vec::new() };
        let found = self.requests.iter().find(|(_, request)| &request.rpc_id == request_id);
        let Some(card) = found.map(|(card, _)| card.clone()) else { return Vec::new() };
        self.requests.remove(&card);
        if card.starts_with(QUESTION_PREFIX) {
            return self.remove(&card);
        }
        // Se la chat ha risposto la card e' gia' `Answered`: resta com'e'.
        let open = self
            .find(&card)
            .is_some_and(|at| matches!(self.items[at], ChatItem::Permission { state: PermissionState::Open, .. }));
        if open {
            self.set_permission_state(&card, PermissionState::InTerminal)
        } else {
            Vec::new()
        }
    }
}
