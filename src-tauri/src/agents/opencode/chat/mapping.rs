//! Dagli eventi in diretta del server agli elementi della chat. Logica pura:
//! `Conversation` tiene la lista della sessione e, per ogni evento, dice cosa
//! inoltrare all'hub (upsert idempotenti con id stabili, testo in streaming come
//! `AppendText`). Gli eventi che non conosce li ignora: il server e' sperimentale.

use super::tools::{diffs_for, error_text, input_text, output_text, title_for};
use super::wire::{session_of, str_of, strings_of, text_of, value_of, WireEvent};
use crate::chat::{
    ChatEvent, ChatItem, ChatOrigin, ChatUsage, NoticeLevel, PermissionDecision, PermissionState, ToolStatus,
    TurnOutcome, MAX_ITEMS,
};
use serde_json::Value;
use std::collections::VecDeque;

/// Byte di testo tenuti per elemento (l'hub ne mostra di meno).
const MAX_TEXT_KEEP: usize = 256 * 1024;
/// Messaggi scritti dalla chat e non ancora tornati dal server.
const MAX_SENT: usize = 8;
/// Output di uno strumento rimasto in corso quando il turno e' finito male.
const INTERRUPTED: &str = "Interrotto";
const NOTICE_FAILED: &str = "L'agente si e' fermato per un errore";
const NOTICE_RETRY: &str = "Nuovo tentativo in corso";
const NOTICE_COMPACTION: &str = "Compattazione del contesto in corso";
const QUESTION_IN_TERMINAL: &str = "L'agente ha una domanda: rispondi nel terminale";

/// Id degli elementi che il server identifica con una chiave propria.
pub(super) const PERMISSION_PREFIX: &str = "permission:";

/// Un blocco di testo che cresce a flusso.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Text,
    Reasoning,
}

impl Block {
    fn prefix(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Reasoning => "reasoning",
        }
    }

    fn item(self, id: &str, text: String, streaming: bool) -> ChatItem {
        let id = id.to_string();
        match self {
            Self::Text => ChatItem::Assistant { id, text, streaming, truncated: false },
            Self::Reasoning => ChatItem::Reasoning { id, text, streaming, truncated: false },
        }
    }
}

/// La conversazione di una sessione, ricostruita dagli eventi.
pub(super) struct Conversation {
    session: String,
    items: Vec<ChatItem>,
    /// Per gli id inventati quando il server non ne manda.
    seq: u64,
    turn: u64,
    turn_open: bool,
    /// Il blocco di testo e di ragionamento in corso, se il server non dice a quale parte appartiene un delta.
    text: Option<String>,
    reasoning: Option<String>,
    last_tool: Option<String>,
    usage: Option<ChatUsage>,
    /// Messaggi scritti dalla chat e non ancora tornati dal server: (id provvisorio, testo).
    sent: VecDeque<(String, String)>,
}

impl Conversation {
    pub fn new(session: &str) -> Self {
        Self {
            session: session.to_string(),
            items: Vec::new(),
            seq: 0,
            turn: 0,
            turn_open: false,
            text: None,
            reasoning: None,
            last_tool: None,
            usage: None,
            sent: VecDeque::new(),
        }
    }

    pub fn items(&self) -> Vec<ChatItem> {
        self.items.clone()
    }

    /// Rimpiazza la conversazione con la storia letta dal server (apertura e riconnessione).
    pub fn reset(&mut self, mut items: Vec<ChatItem>) {
        let excess = items.len().saturating_sub(MAX_ITEMS);
        items.drain(..excess);
        self.items = items;
        self.text = None;
        self.reasoning = None;
        self.last_tool = None;
        self.usage = None;
        self.sent.clear();
    }

    /// Un messaggio scritto nella chat: compare subito, con un id provvisorio
    /// che l'evento del server sostituira' (se non arriva, resta).
    pub fn sent_from_chat(&mut self, text: &str) -> (String, Vec<ChatEvent>) {
        self.seq += 1;
        let id = format!("user:local:{}", self.seq);
        self.sent.push_back((id.clone(), text.to_string()));
        if self.sent.len() > MAX_SENT {
            self.sent.pop_front();
        }
        let item =
            ChatItem::User { id: id.clone(), text: text.to_string(), origin: ChatOrigin::Chat, truncated: false };
        (id, vec![self.store(item)])
    }

    /// Il messaggio provvisorio non e' stato consegnato: via.
    pub fn unsent(&mut self, id: &str) -> Vec<ChatEvent> {
        self.sent.retain(|(sent_id, _)| sent_id != id);
        self.remove(id)
    }

    /// Applica un evento del server; restituisce cio' che l'hub deve sapere.
    pub fn apply(&mut self, event: &WireEvent) -> Vec<ChatEvent> {
        let data = &event.data;
        if session_of(data).is_some_and(|session| session != self.session) {
            return Vec::new();
        }
        match event.kind.as_str() {
            "session.execution.started" => self.start_turn(),
            "session.execution.succeeded" => self.finish_turn(TurnOutcome::Ok),
            "session.execution.interrupted" => self.finish_turn(TurnOutcome::Interrupted),
            "session.execution.failed" => self.fail_turn(data),
            "session.text.delta" => self.delta(Block::Text, data),
            "session.text.ended" => self.end_block(Block::Text, data),
            "session.reasoning.delta" => self.delta(Block::Reasoning, data),
            "session.reasoning.ended" => self.end_block(Block::Reasoning, data),
            "session.tool.called" => self.tool_called(data),
            "session.tool.progress" => self.tool_progress(data),
            "session.tool.success" => self.tool_done(data, true),
            "session.tool.failed" => self.tool_done(data, false),
            "permission.asked" => self.permission_asked(data),
            "permission.replied" => self.permission_replied(data),
            "session.usage.updated" => self.update_usage(data),
            "session.inbox.enqueued" => self.inbox(data),
            "session.retry.scheduled" => self.notice(NoticeLevel::Warn, error_text(data).as_deref(), NOTICE_RETRY),
            "session.compaction.started" => self.notice(NoticeLevel::Info, None, NOTICE_COMPACTION),
            "form.created" => self.question(data),
            _ => Vec::new(),
        }
    }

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
        format!("{prefix}:{}:{}", self.turn, self.seq)
    }

    // --- turni ---

    fn start_turn(&mut self) -> Vec<ChatEvent> {
        self.turn += 1;
        self.turn_open = true;
        self.usage = None;
        Vec::new()
    }

    fn finish_turn(&mut self, outcome: TurnOutcome) -> Vec<ChatEvent> {
        let mut events = self.settle(outcome);
        if !self.turn_open {
            self.turn += 1;
        }
        self.turn_open = false;
        let usage = self.usage.take();
        events.push(self.store(ChatItem::TurnEnd { id: format!("turn:{}", self.turn), outcome, usage }));
        events
    }

    fn fail_turn(&mut self, data: &Value) -> Vec<ChatEvent> {
        let mut events = self.notice(NoticeLevel::Error, error_text(data).as_deref(), NOTICE_FAILED);
        events.extend(self.finish_turn(TurnOutcome::Failed));
        events
    }

    /// Chiude cio' che il turno lascia aperto: testo in streaming, strumenti in
    /// corso, permessi in attesa, domande (si rispondono nel terminale).
    fn settle(&mut self, outcome: TurnOutcome) -> Vec<ChatEvent> {
        self.text = None;
        self.reasoning = None;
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
        for id in questions {
            events.extend(self.remove(&id));
        }
        events
    }

    fn notice(&mut self, level: NoticeLevel, detail: Option<&str>, fallback: &str) -> Vec<ChatEvent> {
        let text = detail.map_or_else(|| fallback.to_string(), |d| format!("{fallback}: {d}"));
        let id = self.invented_id("notice");
        vec![self.store(ChatItem::Notice { id, level, text })]
    }

    // --- testo e ragionamento ---

    fn slot(&mut self, block: Block) -> &mut Option<String> {
        match block {
            Block::Text => &mut self.text,
            Block::Reasoning => &mut self.reasoning,
        }
    }

    /// L'id del blocco a cui appartiene un evento: la parte che il server
    /// indica, altrimenti il blocco in corso, altrimenti uno nuovo.
    fn block_id(&mut self, block: Block, data: &Value) -> String {
        let explicit = str_of(data, &["partID", "partId", "blockID", "contentID", "textID", "reasoningID"])
            .map(|key| format!("{}:{key}", block.prefix()));
        let id = match explicit.or_else(|| self.slot(block).clone()) {
            Some(id) => id,
            None => self.invented_id(block.prefix()),
        };
        *self.slot(block) = Some(id.clone());
        id
    }

    fn delta(&mut self, block: Block, data: &Value) -> Vec<ChatEvent> {
        let Some(delta) = str_of(data, &["delta", "text", "content"]) else { return Vec::new() };
        let id = self.block_id(block, data);
        let Some(at) = self.find(&id) else {
            let item = block.item(&id, delta, true);
            return vec![self.store(item)];
        };
        match &mut self.items[at] {
            ChatItem::Assistant { text, .. } | ChatItem::Reasoning { text, .. } => {
                if text.len() + delta.len() > MAX_TEXT_KEEP {
                    return Vec::new();
                }
                text.push_str(&delta);
                vec![ChatEvent::AppendText { id, delta }]
            }
            _ => Vec::new(),
        }
    }

    fn end_block(&mut self, block: Block, data: &Value) -> Vec<ChatEvent> {
        let full = str_of(data, &["text", "content"]);
        let id = self.block_id(block, data);
        *self.slot(block) = None;
        let Some(at) = self.find(&id) else {
            return match full {
                Some(text) => {
                    let item = block.item(&id, text, false);
                    vec![self.store(item)]
                }
                None => Vec::new(),
            };
        };
        match &mut self.items[at] {
            ChatItem::Assistant { text, streaming, .. } | ChatItem::Reasoning { text, streaming, .. } => {
                if let Some(full) = full {
                    *text = full;
                }
                *streaming = false;
            }
            _ => return Vec::new(),
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    /// Il testo che precede uno strumento e' finito, anche se il server non lo dice.
    fn close_blocks(&mut self) -> Vec<ChatEvent> {
        let open: Vec<String> = [self.text.take(), self.reasoning.take()].into_iter().flatten().collect();
        let mut events = Vec::new();
        for id in open {
            let Some(at) = self.find(&id) else { continue };
            if let ChatItem::Assistant { streaming, .. } | ChatItem::Reasoning { streaming, .. } = &mut self.items[at] {
                if *streaming {
                    *streaming = false;
                    events.push(ChatEvent::Upsert { item: self.items[at].clone() });
                }
            }
        }
        events
    }

    // --- strumenti ---

    /// L'id dell'elemento dello strumento: la chiave del server, o l'ultimo
    /// strumento visto se il server non la manda (con `create` ne nasce uno).
    fn tool_id(&mut self, data: &Value, create: bool) -> String {
        let key = str_of(data, &["callID", "callId", "toolCallID", "toolCallId", "id"]);
        let id = match (key, create, self.last_tool.clone()) {
            (Some(key), _, _) => format!("tool:{key}"),
            (None, false, Some(last)) => last,
            (None, _, _) => self.invented_id("tool"),
        };
        self.last_tool = Some(id.clone());
        id
    }

    fn tool_called(&mut self, data: &Value) -> Vec<ChatEvent> {
        let mut events = self.close_blocks();
        let id = self.tool_id(data, true);
        let name = str_of(data, &["name", "tool", "toolName"]).unwrap_or_else(|| "tool".to_string());
        let input = value_of(data, &["input", "args", "arguments"]).cloned().unwrap_or(Value::Null);
        events.push(self.store(ChatItem::Tool {
            id,
            name,
            title: title_for(&input),
            input: input_text(&input),
            status: ToolStatus::Running,
            output: None,
            diffs: Vec::new(),
            truncated: false,
        }));
        events
    }

    fn tool_progress(&mut self, data: &Value) -> Vec<ChatEvent> {
        let id = self.tool_id(data, false);
        let Some(at) = self.find(&id) else { return Vec::new() };
        let Some(partial) = output_text(data) else { return Vec::new() };
        match &mut self.items[at] {
            ChatItem::Tool { output, .. } => *output = Some(partial),
            _ => return Vec::new(),
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    fn tool_done(&mut self, data: &Value, ok: bool) -> Vec<ChatEvent> {
        let id = self.tool_id(data, false);
        let known = self.find(&id).map(|at| self.items[at].clone());
        let (name, input_raw, title, earlier) = match known {
            Some(ChatItem::Tool { name, input, title, output, .. }) => (name, input, title, output),
            _ => (
                str_of(data, &["name", "tool", "toolName"]).unwrap_or_else(|| "tool".to_string()),
                String::new(),
                None,
                None,
            ),
        };
        let input: Value = serde_json::from_str(&input_raw).unwrap_or(Value::String(input_raw.clone()));
        let (status, output, diffs) = if ok {
            (ToolStatus::Done, output_text(data).or(earlier), diffs_for(&name, &input, data))
        } else {
            (ToolStatus::Error, error_text(data).or_else(|| output_text(data)).or(earlier), Vec::new())
        };
        vec![self.store(ChatItem::Tool { id, name, title, input: input_raw, status, output, diffs, truncated: false })]
    }

    // --- permessi, domande, consumi, messaggi ---

    fn permission_asked(&mut self, data: &Value) -> Vec<ChatEvent> {
        let Some(request) = str_of(data, &["id", "requestID", "permissionID"]) else { return Vec::new() };
        let resources = strings_of(value_of(data, &["resources", "patterns"]));
        let tool = str_of(data, &["action", "permission", "tool"]).unwrap_or_else(|| "permesso".to_string());
        let summary = if resources.is_empty() { tool.clone() } else { resources.join(" ") };
        vec![self.store(ChatItem::Permission {
            id: format!("{PERMISSION_PREFIX}{request}"),
            tool,
            summary,
            resources,
            options: vec![PermissionDecision::Once, PermissionDecision::Always, PermissionDecision::Reject],
            state: PermissionState::Open,
        })]
    }

    /// Qualunque client puo' rispondere: la card si chiude con la risposta
    /// data, da qui o dal terminale.
    fn permission_replied(&mut self, data: &Value) -> Vec<ChatEvent> {
        let Some(request) = str_of(data, &["requestID", "permissionID", "id"]) else { return Vec::new() };
        let Some(at) = self.find(&format!("{PERMISSION_PREFIX}{request}")) else { return Vec::new() };
        let decision = str_of(data, &["decision", "reply"]).as_deref().and_then(parse_decision);
        match &mut self.items[at] {
            ChatItem::Permission { state, .. } => {
                *state = decision.map_or(PermissionState::Expired, |decision| PermissionState::Answered { decision });
            }
            _ => return Vec::new(),
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    fn update_usage(&mut self, data: &Value) -> Vec<ChatEvent> {
        if let Some(usage) = usage_of(data) {
            self.usage = Some(usage);
        }
        Vec::new()
    }

    fn inbox(&mut self, data: &Value) -> Vec<ChatEvent> {
        let Some(text) = value_of(data, &["text", "prompt", "message", "content", "input"]).and_then(text_of) else {
            return Vec::new();
        };
        let id = match str_of(data, &["messageID", "messageId", "id", "inboxID"]) {
            Some(key) => format!("user:{key}"),
            None => self.invented_id("user"),
        };
        let mut events = Vec::new();
        let mut origin = ChatOrigin::Terminal;
        if let Some(at) = self.sent.iter().position(|(_, sent)| sent.trim() == text.trim()) {
            origin = ChatOrigin::Chat;
            if let Some((local, _)) = self.sent.remove(at) {
                events.extend(self.remove(&local));
            }
        }
        events.push(self.store(ChatItem::User { id, text, origin, truncated: false }));
        events
    }

    fn question(&mut self, data: &Value) -> Vec<ChatEvent> {
        let form = data.get("form").filter(|f| f.is_object()).unwrap_or(data);
        let field = form.get("fields").and_then(|fields| fields.get(0));
        let id = match str_of(form, &["id", "formID"]) {
            Some(key) => format!("question:{key}"),
            None => self.invented_id("question"),
        };
        let prompt = str_of(form, &["title", "message"])
            .or_else(|| field.and_then(|f| str_of(f, &["title", "label"])))
            .unwrap_or_else(|| QUESTION_IN_TERMINAL.to_string());
        let choices = strings_of(field.and_then(|f| value_of(f, &["options", "choices"])));
        vec![self.store(ChatItem::terminal_question(id, prompt, choices))]
    }
}

fn parse_decision(word: &str) -> Option<PermissionDecision> {
    match word.to_ascii_lowercase().as_str() {
        "once" => Some(PermissionDecision::Once),
        "always" => Some(PermissionDecision::Always),
        "reject" | "deny" => Some(PermissionDecision::Reject),
        _ => None,
    }
}

fn token_count(scope: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|key| scope.get(*key)?.as_u64())
}

/// I token di un turno: nel contenuto dell'evento o in `tokens`/`usage`.
fn usage_of(data: &Value) -> Option<ChatUsage> {
    [Some(data), data.get("tokens"), data.get("usage")].into_iter().flatten().find_map(|scope| {
        let input = token_count(scope, &["input", "inputTokens", "input_tokens"]);
        let output = token_count(scope, &["output", "outputTokens", "output_tokens"]);
        (input.is_some() || output.is_some())
            .then(|| ChatUsage { input_tokens: input.unwrap_or(0), output_tokens: output.unwrap_or(0) })
    })
}
