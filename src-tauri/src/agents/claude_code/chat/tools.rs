//! Le chiamate a strumenti viste dagli hook: quelle in corso (da chiudere se il
//! turno si interrompe) e quelle finite (per non riportarle in corso quando un
//! hook arriva fuori ordine).

use crate::chat::{ChatItem, ToolStatus};
use std::collections::{HashSet, VecDeque};

/// Strumenti in corso ricordati.
const MAX_RUNNING: usize = 128;
/// Id di strumenti finiti ricordati.
const MAX_FINISHED: usize = 512;

/// Un insieme di id limitato: oltre il tetto si dimentica il piu' vecchio.
#[derive(Default)]
struct RecentIds {
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl RecentIds {
    fn insert(&mut self, id: &str) {
        if !self.set.insert(id.to_string()) {
            return;
        }
        self.order.push_back(id.to_string());
        if self.order.len() > MAX_FINISHED {
            if let Some(oldest) = self.order.pop_front() {
                self.set.remove(&oldest);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct ToolTracker {
    running: VecDeque<ChatItem>,
    finished: RecentIds,
}

impl ToolTracker {
    pub fn is_finished(&self, item_id: &str) -> bool {
        self.finished.set.contains(item_id)
    }

    /// Ricorda `item` (uno strumento) come in corso.
    pub fn start(&mut self, item: ChatItem) {
        self.running.retain(|running| running.id() != item.id());
        self.running.push_back(item);
        if self.running.len() > MAX_RUNNING {
            self.running.pop_front();
        }
    }

    /// Lo strumento `item_id` e' finito (bene o male).
    pub fn finish(&mut self, item_id: &str) {
        self.running.retain(|item| item.id() != item_id);
        self.finished.insert(item_id);
    }

    /// Ricorda gli strumenti di una storia letta dal transcript.
    pub fn seed(&mut self, items: &[ChatItem]) {
        for item in items {
            if let ChatItem::Tool { id, status, .. } = item {
                match status {
                    ToolStatus::Done | ToolStatus::Error => self.finished.insert(id),
                    ToolStatus::Pending | ToolStatus::Running => self.start(item.clone()),
                }
            }
        }
    }

    /// Chiude come errore, con `reason`, gli strumenti ancora in corso. Un hook
    /// che arrivasse dopo li corregge: non si segnano finiti.
    pub fn settle(&mut self, reason: &str) -> Vec<ChatItem> {
        self.running
            .drain(..)
            .map(|mut item| {
                if let ChatItem::Tool { status, output, .. } = &mut item {
                    *status = ToolStatus::Error;
                    *output = Some(reason.to_string());
                }
                item
            })
            .collect()
    }
}
