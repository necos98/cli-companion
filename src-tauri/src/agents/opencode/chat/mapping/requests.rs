//! Le richieste del server a cui risponde l'utente, permessi e domande (i moduli): la scheda di
//! ognuna e quando si chiude. Una richiesta vive finche' un client qualsiasi risponde o la
//! annulla (`permission.replied`, `form.replied`, `form.cancelled`) o il turno finisce.

use super::super::forms::OpenForm;
use super::super::wire::{str_of, strings_of, value_of};
use super::Conversation;
use crate::chat::{
    cut, ChatEvent, ChatItem, NoticeLevel, PermissionDecision, PermissionState, QuestionReply, QuestionState,
};
use serde_json::Value;

/// Id delle schede dei permessi: il resto e' la chiave del server.
pub(in super::super) const PERMISSION_PREFIX: &str = "permission:";
const QUESTION_PREFIX: &str = "question:";
const QUESTION_IN_TERMINAL: &str = "OpenCode ha una domanda a cui si risponde dal riquadro del terminale";
/// Byte del nome di una richiesta sconosciuta che si mostrano.
const KIND_MAX_BYTES: usize = 80;

fn card_of(form: &Value) -> Option<String> {
    str_of(form, &["id", "formID", "requestID"]).map(|key| format!("{QUESTION_PREFIX}{key}"))
}

fn parse_decision(word: &str) -> Option<PermissionDecision> {
    match word.to_ascii_lowercase().as_str() {
        "once" => Some(PermissionDecision::Once),
        "always" => Some(PermissionDecision::Always),
        "reject" | "deny" => Some(PermissionDecision::Reject),
        _ => None,
    }
}

impl Conversation {
    /// Nessun permesso e nessuna domanda aspettano piu' una risposta.
    pub fn close_requests(&mut self) -> Vec<ChatEvent> {
        self.forms.clear();
        let mut events = Vec::new();
        for item in &mut self.items {
            if item.expire() {
                events.push(ChatEvent::Upsert { item: item.clone() });
            } else if item.is_left_to_terminal() {
                events.push(ChatEvent::Remove { id: item.id().to_string() });
            }
        }
        self.items.retain(|item| !item.is_left_to_terminal());
        events
    }

    pub(super) fn permission_asked(&mut self, data: &Value) -> Vec<ChatEvent> {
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
    pub(super) fn permission_replied(&mut self, data: &Value) -> Vec<ChatEvent> {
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

    /// Il server sa ricevere le risposte ai moduli? Se no restano al terminale.
    pub fn set_forms_supported(&mut self, supported: bool) {
        self.forms_supported = supported;
    }

    /// Il modulo della scheda `card`, se si risponde dalla chat.
    pub fn open_form(&self, card: &str) -> Option<OpenForm> {
        self.forms.get(card).cloned()
    }

    /// `form.created`: si risponde qui se si e' letto per intero, altrimenti nel terminale.
    pub(super) fn form_created(&mut self, data: &Value) -> Vec<ChatEvent> {
        let form = data.get("form").filter(|form| form.is_object()).unwrap_or(data);
        let card = card_of(form).unwrap_or_else(|| self.invented_id("question"));
        if let Some(open) = OpenForm::read(form).filter(|_| self.forms_supported) {
            let request = open.request.clone();
            self.forms.insert(card.clone(), open);
            return vec![self.store(ChatItem::Question { id: card, request, state: QuestionState::Open })];
        }
        self.forms.remove(&card);
        vec![self.leave_to_terminal(card, form)]
    }

    fn leave_to_terminal(&mut self, card: String, form: &Value) -> ChatEvent {
        let field = form.get("fields").and_then(|fields| fields.get(0));
        let title = str_of(form, &["title", "message"]);
        let mut prompt = title
            .or_else(|| field.and_then(|field| str_of(field, &["title", "label"])))
            .unwrap_or_else(|| QUESTION_IN_TERMINAL.to_string());
        if let Some(url) = field.and_then(|field| str_of(field, &["url"])) {
            prompt = format!("{prompt}\n{url}");
        }
        let choices = strings_of(field.and_then(|field| value_of(field, &["options", "choices"])));
        self.store(ChatItem::terminal_question(card, prompt, choices))
    }

    /// `form.replied` / `form.cancelled`: qualcuno ha chiuso il modulo. Se e' stata la chat la
    /// scheda ha gia' la sua risposta. Le risposte che l'evento porta non si leggono.
    pub(super) fn form_settled(&mut self, data: &Value) -> Vec<ChatEvent> {
        card_of(data).map(|card| self.form_closed(&card)).unwrap_or_default()
    }

    /// La scheda non aspetta piu': cio' che si poteva rispondere da qui resta da leggere, il
    /// rimando al terminale no.
    pub fn form_closed(&mut self, card: &str) -> Vec<ChatEvent> {
        self.forms.remove(card);
        let Some(at) = self.find(card) else { return Vec::new() };
        if self.items[at].is_left_to_terminal() {
            return self.remove(card);
        }
        if !self.items[at].expire() {
            return Vec::new();
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    /// Il server ha accettato la risposta della chat a `form`: i segreti non restano nella
    /// scheda. La scheda puo' essersi gia' chiusa, se l'evento e' arrivato prima dell'esito.
    pub fn form_answered(&mut self, card: &str, form: &OpenForm, reply: &QuestionReply) -> Vec<ChatEvent> {
        self.forms.remove(card);
        if self.find(card).is_none() {
            return Vec::new();
        }
        let state = QuestionState::answered(&form.request, reply);
        vec![self.store(ChatItem::Question { id: card.to_string(), request: form.request.clone(), state })]
    }

    /// Il server non riceve risposte ai moduli: questo e i prossimi passano al terminale.
    pub fn form_to_terminal(&mut self, card: &str) -> Vec<ChatEvent> {
        self.forms_supported = false;
        self.forms.remove(card);
        let Some(at) = self.find(card) else { return Vec::new() };
        match &mut self.items[at] {
            ChatItem::Question { state, .. } if *state == QuestionState::Open => *state = QuestionState::InTerminal,
            _ => return Vec::new(),
        }
        vec![ChatEvent::Upsert { item: self.items[at].clone() }]
    }

    /// Una richiesta di un tipo che la chat non conosce: non si perde e non si approva.
    pub(super) fn unknown_request(&mut self, kind: &str, data: &Value) -> Vec<ChatEvent> {
        let mut name: String = kind.chars().filter(|c| !c.is_control()).collect();
        cut(&mut name, KIND_MAX_BYTES);
        log::warn!("chat: richiesta di OpenCode sconosciuta: {name}");
        let card = card_of(data).unwrap_or_else(|| self.invented_id("question"));
        let notice = ChatItem::Notice {
            id: format!("unknown:{card}"),
            level: NoticeLevel::Warn,
            text: format!("OpenCode ha mandato una richiesta che la chat non conosce ({name}): non è stata approvata"),
        };
        let question = ChatItem::terminal_question(card, QUESTION_IN_TERMINAL.to_string(), Vec::new());
        vec![self.store(notice), self.store(question)]
    }
}
