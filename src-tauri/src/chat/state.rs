//! Stato di una chat: la lista ordinata degli elementi di un tab. Logica pura:
//! `apply` riceve un evento della sorgente e restituisce gli eventi, gia'
//! normalizzati, da inoltrare al frontend (vuoto = niente da dire).

use super::limits::{MAX_ITEMS, MAX_TEXT_BYTES};
use super::model::{ChatEvent, ChatItem, ChatSessionUsage, PermissionDecision, PermissionState};
use super::normalize::{cut, is_valid_id, normalize};
use super::question::{QuestionRequest, QuestionState};
use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct ChatState {
    items: Vec<ChatItem>,
    /// Posizione di ogni id in `items`.
    index: HashMap<String, usize>,
    closed: bool,
    usage: Option<ChatSessionUsage>,
}

/// Testo e flag di un elemento che cresce a flusso.
fn streaming_text(item: &mut ChatItem) -> Option<(&mut String, &mut bool)> {
    match item {
        ChatItem::Assistant { text, truncated, .. } | ChatItem::Reasoning { text, truncated, .. } => {
            Some((text, truncated))
        }
        _ => None,
    }
}

fn is_answered_question(item: &ChatItem) -> bool {
    matches!(item, ChatItem::Question { state: QuestionState::Answered { .. }, .. })
}

impl ChatState {
    /// Applica un evento della sorgente; ritorna gli eventi da inoltrare.
    pub fn apply(&mut self, event: ChatEvent) -> Vec<ChatEvent> {
        match event {
            ChatEvent::Snapshot { items } => {
                self.replace_all(items);
                vec![self.snapshot()]
            }
            ChatEvent::Upsert { item } => self.upsert(normalize(item)),
            ChatEvent::AppendText { id, delta } => self.append_text(&id, delta),
            ChatEvent::Remove { id } => self.remove(&id),
            ChatEvent::UsageUpdated { usage } => {
                self.usage = Some(usage);
                vec![ChatEvent::UsageUpdated { usage }]
            }
            // Lo decide l'hub: una sorgente non puo' sbloccare la chat.
            ChatEvent::DialogChanged { .. } => Vec::new(),
            ChatEvent::Closed { reason } => {
                self.closed = true;
                vec![ChatEvent::Closed { reason }]
            }
        }
    }

    /// Lo stato attuale come evento `Snapshot`.
    pub fn snapshot(&self) -> ChatEvent {
        ChatEvent::Snapshot { items: self.items.clone() }
    }

    pub fn usage_update(&self) -> Option<ChatEvent> {
        self.usage.map(|usage| ChatEvent::UsageUpdated { usage })
    }

    /// La sorgente ha chiuso (`Closed` ricevuto).
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Le risposte ammesse della richiesta di permesso `id`, se e' ancora aperta.
    pub fn open_permission(&self, id: &str) -> Option<&[PermissionDecision]> {
        match self.items.get(*self.index.get(id)?)? {
            ChatItem::Permission { options, state: PermissionState::Open, .. } => Some(options),
            _ => None,
        }
    }

    pub fn items(&self) -> &[ChatItem] {
        &self.items
    }

    /// La domanda `id`, se aspetta ancora una risposta dalla chat.
    pub fn open_question(&self, id: &str) -> Option<&QuestionRequest> {
        match self.items.get(*self.index.get(id)?)? {
            ChatItem::Question { request, state: QuestionState::Open, .. } => Some(request),
            _ => None,
        }
    }

    /// Un permesso o una domanda aspetta ancora una risposta dalla chat.
    pub fn has_open_request(&self) -> bool {
        self.items.iter().any(|item| {
            matches!(
                item,
                ChatItem::Permission { state: PermissionState::Open, .. }
                    | ChatItem::Question { state: QuestionState::Open, .. }
            )
        })
    }

    /// Dopo la fine dell'ultimo turno non e' cominciato altro. Una storia riletta puo' non
    /// dire dove finiscono i turni: in quel caso e' `false`.
    pub fn is_at_rest(&self) -> bool {
        let said =
            self.items.iter().rev().find(|item| !matches!(item, ChatItem::Notice { .. } | ChatItem::Todo { .. }));
        matches!(said, Some(ChatItem::TurnEnd { .. }))
    }

    fn replace_all(&mut self, items: Vec<ChatItem>) {
        self.items.clear();
        self.index.clear();
        for item in items.into_iter().map(normalize).filter(|i| is_valid_id(i.id())) {
            match self.index.get(item.id()) {
                // Stesso id: vince l'ultimo, nella posizione del primo.
                Some(&at) => self.items[at] = item,
                None => self.push(item),
            }
        }
        self.drop_oldest();
    }

    fn push(&mut self, item: ChatItem) {
        self.index.insert(item.id().to_string(), self.items.len());
        self.items.push(item);
    }

    /// Scarta i piu' vecchi oltre `MAX_ITEMS`; ritorna gli id scartati.
    fn drop_oldest(&mut self) -> Vec<String> {
        let excess = self.items.len().saturating_sub(MAX_ITEMS);
        if excess == 0 {
            return Vec::new();
        }
        let dropped = self.items.drain(..excess).map(|i| i.id().to_string()).collect();
        self.reindex();
        dropped
    }

    fn reindex(&mut self) {
        self.index = self.items.iter().enumerate().map(|(at, item)| (item.id().to_string(), at)).collect();
    }

    fn upsert(&mut self, item: ChatItem) -> Vec<ChatEvent> {
        if !is_valid_id(item.id()) {
            return Vec::new();
        }
        match self.index.get(item.id()) {
            // Cio' che l'utente ha risposto resta: lo stesso fatto torna anche dalla sorgente, piu' povero.
            Some(&at) if self.items[at] == item || is_answered_question(&self.items[at]) => Vec::new(),
            Some(&at) => {
                self.items[at] = item.clone();
                vec![ChatEvent::Upsert { item }]
            }
            None => {
                self.push(item.clone());
                let removed = self.drop_oldest().into_iter().map(|id| ChatEvent::Remove { id });
                std::iter::once(ChatEvent::Upsert { item }).chain(removed).collect()
            }
        }
    }

    fn append_text(&mut self, id: &str, mut delta: String) -> Vec<ChatEvent> {
        let Some(&at) = self.index.get(id) else { return Vec::new() };
        let item = &mut self.items[at];
        let Some((text, truncated)) = streaming_text(item) else { return Vec::new() };
        if *truncated || delta.is_empty() {
            return Vec::new();
        }
        let room = MAX_TEXT_BYTES.saturating_sub(text.len());
        if cut(&mut delta, room) {
            text.push_str(&delta);
            *truncated = true;
            // Il frontend non puo' ricostruire il taglio da un delta: gli si da' l'elemento intero.
            return vec![ChatEvent::Upsert { item: item.clone() }];
        }
        text.push_str(&delta);
        vec![ChatEvent::AppendText { id: id.to_string(), delta }]
    }

    fn remove(&mut self, id: &str) -> Vec<ChatEvent> {
        let Some(at) = self.index.remove(id) else { return Vec::new() };
        self.items.remove(at);
        self.reindex();
        vec![ChatEvent::Remove { id: id.to_string() }]
    }
}
