//! Le richieste del server a cui risponde l'utente: la scheda di ognuna, la risposta da scrivere
//! e quando si chiudono. Una richiesta vive finche' qualcuno risponde (la chat, o il terminale:
//! `serverRequest/resolved`), il turno cambia o la connessione cade; una ancora aperta il server
//! la rimanda a chi si ricollega.

use super::super::approvals::{self, Approval, Consent};
use super::super::questions::{self, Asking, ReplyShape};
use super::super::wire::{request_key, str_of};
use super::{Conversation, PERMISSION_PREFIX, QUESTION_PREFIX};
use crate::chat::{
    cut, ChatEvent, ChatItem, NoticeLevel, PermissionDecision, PermissionState, QuestionReply, QuestionRequest,
    QuestionState,
};
use serde_json::Value;

const QUESTION_IN_TERMINAL: &str = "Codex ha una domanda a cui si risponde dal riquadro del terminale";
/// Richieste a cui risponde il programma, non l'utente.
const NOT_FOR_THE_USER: [&str; 4] =
    ["item/tool/call", "account/chatgptAuthTokens/refresh", "attestation/generate", "currentTime/read"];
/// Byte del nome di una richiesta sconosciuta che si mostrano.
const METHOD_MAX_BYTES: usize = 80;

/// Come si risponde a una richiesta.
#[derive(Debug, Clone)]
enum Answer {
    Consent(Consent),
    Reply {
        request: QuestionRequest,
        shape: ReplyShape,
    },
    /// Solo dal terminale.
    InTerminal,
}

/// Una richiesta del server in attesa della risposta dell'utente.
#[derive(Debug, Clone)]
pub(in super::super) struct PendingRequest {
    /// L'`id` JSON-RPC della richiesta: la risposta lo riporta.
    pub rpc_id: Value,
    answer: Answer,
}

impl PendingRequest {
    /// Il risultato per il server di una decisione su un permesso.
    pub fn decided(&self, decision: PermissionDecision) -> Option<Value> {
        match &self.answer {
            Answer::Consent(consent) => Some(consent.result(decision)),
            _ => None,
        }
    }

    /// Il risultato per il server della risposta a una domanda.
    pub fn replied(&self, reply: &QuestionReply) -> Option<Value> {
        match &self.answer {
            Answer::Reply { shape, .. } => shape.result(reply),
            _ => None,
        }
    }
}

/// Cosa mostrare di una domanda che resta al terminale.
fn terminal_prompt(method: &str, params: &Value) -> (String, Vec<String>) {
    let first = params.get("questions").and_then(|questions| questions.get(0));
    let text = match method {
        "item/tool/requestUserInput" => {
            first.and_then(|question| str_of(question, "question").or_else(|| str_of(question, "header")))
        }
        _ => str_of(params, "message"),
    };
    let mut prompt = text.unwrap_or(QUESTION_IN_TERMINAL).to_string();
    if let Some(url) = str_of(params, "url") {
        prompt = format!("{prompt}\n{url}");
    }
    let options = first.and_then(|question| question.get("options")).and_then(Value::as_array);
    let labels = options.into_iter().flatten().filter_map(|option| str_of(option, "label"));
    (prompt, labels.map(str::to_string).collect())
}

impl Conversation {
    /// Applica una richiesta del server (un consenso o una domanda).
    pub fn apply_request(&mut self, id: &Value, method: &str, params: &Value) -> Vec<ChatEvent> {
        if self.is_other_thread(params) || NOT_FOR_THE_USER.contains(&method) {
            return Vec::new();
        }
        match method {
            "item/commandExecution/requestApproval" => self.permission(id, approvals::command(params)),
            "item/fileChange/requestApproval" => {
                let files = self.changed_paths(params);
                self.permission(id, approvals::file_change(params, files))
            }
            "item/permissions/requestApproval" => self.permission(id, approvals::permissions(params)),
            "execCommandApproval" => self.permission(id, approvals::legacy_command(params)),
            "applyPatchApproval" => {
                let approval = approvals::legacy_patch(params, self.cwd.as_deref());
                self.permission(id, approval)
            }
            "item/tool/requestUserInput" => self.question(id, method, params, questions::user_input(params)),
            "mcpServer/elicitation/request" => match questions::tool_call_meta(params) {
                Some(meta) => self.permission(id, approvals::tool_call(params, meta)),
                None => self.question(id, method, params, questions::elicitation(params)),
            },
            _ => self.unknown_request(id, method),
        }
    }

    /// La richiesta aperta dell'elemento `card_id`, se si risponde dalla chat.
    pub fn pending_request(&self, card_id: &str) -> Option<PendingRequest> {
        self.requests.get(card_id).filter(|request| !matches!(request.answer, Answer::InTerminal)).cloned()
    }

    /// La chat ha risposto al permesso `card_id`.
    pub fn answered(&mut self, card_id: &str, decision: PermissionDecision) -> Vec<ChatEvent> {
        self.requests.remove(card_id);
        let Some(at) = self.find(card_id) else { return Vec::new() };
        match &mut self.items[at] {
            ChatItem::Permission { state, .. } => *state = PermissionState::Answered { decision },
            _ => return Vec::new(),
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    /// La chat ha risposto alla domanda `card_id`: i segreti non restano nella scheda.
    pub fn question_answered(&mut self, card_id: &str, reply: &QuestionReply) -> Vec<ChatEvent> {
        let Some(PendingRequest { answer: Answer::Reply { request, .. }, .. }) = self.requests.remove(card_id) else {
            return Vec::new();
        };
        let state = QuestionState::answered(&request, reply);
        vec![self.store(ChatItem::Question { id: card_id.to_string(), request, state })]
    }

    /// Il turno e' cambiato o la connessione e' caduta: nessuna richiesta aperta aspetta piu'.
    pub fn drop_requests(&mut self) -> Vec<ChatEvent> {
        self.requests.clear();
        let waiting = |item: &ChatItem| {
            item.is_left_to_terminal()
                || matches!(
                    item,
                    ChatItem::Permission { state: PermissionState::Open, .. }
                        | ChatItem::Question { state: QuestionState::Open, .. }
                )
        };
        let cards: Vec<String> =
            self.items.iter().filter(|item| waiting(item)).map(|item| item.id().to_string()).collect();
        cards.iter().flat_map(|card| self.close_card(card)).collect()
    }

    /// `serverRequest/resolved`: qualcuno ha risposto. Se e' stata la chat la scheda ha gia' la sua risposta.
    pub(super) fn request_resolved(&mut self, params: &Value) -> Vec<ChatEvent> {
        let Some(request_id) = params.get("requestId") else { return Vec::new() };
        let found = self.requests.iter().find(|(_, request)| &request.rpc_id == request_id);
        let Some(card) = found.map(|(card, _)| card.clone()) else { return Vec::new() };
        self.requests.remove(&card);
        self.close_card(&card)
    }

    /// La scheda non aspetta piu': cio' che si poteva rispondere da qui resta da leggere, il
    /// rimando al terminale no.
    fn close_card(&mut self, card: &str) -> Vec<ChatEvent> {
        let Some(at) = self.find(card) else { return Vec::new() };
        if self.items[at].is_left_to_terminal() {
            return self.remove(card);
        }
        if !self.items[at].expire() {
            return Vec::new();
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    fn permission(&mut self, rpc_id: &Value, approval: Approval) -> Vec<ChatEvent> {
        let card = format!("{PERMISSION_PREFIX}{}", request_key(rpc_id));
        let Approval { tool, summary, resources, options, consent } = approval;
        self.requests.insert(card.clone(), PendingRequest { rpc_id: rpc_id.clone(), answer: Answer::Consent(consent) });
        vec![self.store(ChatItem::Permission {
            id: card,
            tool,
            summary,
            resources,
            options,
            state: PermissionState::Open,
        })]
    }

    /// I file che la modifica in attesa tocca, se l'elemento dello strumento e' gia' noto.
    fn changed_paths(&self, params: &Value) -> Vec<String> {
        let Some(item_id) = str_of(params, "itemId") else { return Vec::new() };
        match self.find(&super::tool_id(item_id)).map(|at| &self.items[at]) {
            Some(ChatItem::Tool { diffs, .. }) => diffs.iter().map(|diff| diff.path.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// Una domanda: si risponde qui se si e' letta per intero (`asking`), altrimenti nel terminale.
    fn question(&mut self, rpc_id: &Value, method: &str, params: &Value, asking: Option<Asking>) -> Vec<ChatEvent> {
        let Some(Asking { request, shape }) = asking else {
            let (prompt, choices) = terminal_prompt(method, params);
            return vec![self.ask_in_terminal(rpc_id, prompt, choices)];
        };
        let card = format!("{QUESTION_PREFIX}{}", request_key(rpc_id));
        let answer = Answer::Reply { request: request.clone(), shape };
        self.requests.insert(card.clone(), PendingRequest { rpc_id: rpc_id.clone(), answer });
        vec![self.store(ChatItem::Question { id: card, request, state: QuestionState::Open })]
    }

    fn ask_in_terminal(&mut self, rpc_id: &Value, prompt: String, choices: Vec<String>) -> ChatEvent {
        let card = format!("{QUESTION_PREFIX}{}", request_key(rpc_id));
        self.requests.insert(card.clone(), PendingRequest { rpc_id: rpc_id.clone(), answer: Answer::InTerminal });
        self.store(ChatItem::terminal_question(card, prompt, choices))
    }

    /// Una richiesta di un tipo che la chat non conosce: non si perde e non si approva.
    fn unknown_request(&mut self, rpc_id: &Value, method: &str) -> Vec<ChatEvent> {
        let mut name: String = method.chars().filter(|c| !c.is_control()).collect();
        cut(&mut name, METHOD_MAX_BYTES);
        log::warn!("chat: richiesta di Codex sconosciuta: {name}");
        let notice = ChatItem::Notice {
            id: format!("unknown:{}", request_key(rpc_id)),
            level: NoticeLevel::Warn,
            text: format!("Codex ha mandato una richiesta che la chat non conosce ({name}): non è stata approvata"),
        };
        vec![self.store(notice), self.ask_in_terminal(rpc_id, QUESTION_IN_TERMINAL.to_string(), Vec::new())]
    }
}
