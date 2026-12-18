//! I messaggi da inviare, in ordine. La coda e' limitata: con la rete assente a
//! lungo si perdono i piu' vecchi, mai la memoria.

use super::keyboard::Keyboard;
use super::message::Message;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

const OUTBOX_MAX: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub chat_id: i64,
    pub message: Message,
    pub keyboard: Option<Keyboard>,
    /// Il messaggio gia' inviato di cui prendere il posto.
    pub replaces: Option<i64>,
    /// Chi lo manda vuole sapere com'e' andata la consegna.
    pub receipt: Option<String>,
}

impl Outgoing {
    pub fn new(chat_id: i64, message: Message) -> Self {
        Self { chat_id, message, keyboard: None, replaces: None, receipt: None }
    }

    pub fn with_keyboard(self, keyboard: Keyboard) -> Self {
        Self { keyboard: Some(keyboard), ..self }
    }

    pub fn with_receipt(self, receipt: String) -> Self {
        Self { receipt: Some(receipt), ..self }
    }
}

#[derive(Default)]
struct Queue {
    items: VecDeque<Outgoing>,
    closed: bool,
}

#[derive(Default)]
pub struct Outbox {
    queue: Mutex<Queue>,
    changed: Condvar,
}

impl Outbox {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, chat_id: i64, message: Message) {
        self.post(Outgoing::new(chat_id, message));
    }

    pub fn post(&self, outgoing: Outgoing) {
        let mut queue = self.queue();
        if queue.closed {
            return;
        }
        if queue.items.len() >= OUTBOX_MAX {
            queue.items.pop_front();
            log::warn!("telegram: troppi messaggi in attesa, scartato il più vecchio");
        }
        queue.items.push_back(outgoing);
        drop(queue);
        self.changed.notify_one();
    }

    /// Il prossimo messaggio, aspettandolo; `None` quando la coda e' chiusa.
    pub fn next(&self) -> Option<Outgoing> {
        let empty = |queue: &mut Queue| queue.items.is_empty() && !queue.closed;
        let mut queue = self.changed.wait_while(self.queue(), empty).unwrap_or_else(PoisonError::into_inner);
        if queue.closed {
            None
        } else {
            queue.items.pop_front()
        }
    }

    /// Toglie dalla coda il messaggio con questa ricevuta. `false`: non c'e', o e' gia' in consegna.
    pub fn withdraw(&self, receipt: &str) -> bool {
        let mut queue = self.queue();
        let before = queue.items.len();
        queue.items.retain(|item| item.receipt.as_deref() != Some(receipt));
        queue.items.len() < before
    }

    /// Scarta cio' che resta e sveglia chi aspetta.
    pub fn close(&self) {
        let mut queue = self.queue();
        queue.closed = true;
        queue.items.clear();
        drop(queue);
        self.changed.notify_all();
    }

    /// Il prossimo messaggio, se arriva entro `max`.
    #[cfg(test)]
    pub fn next_within(&self, max: std::time::Duration) -> Option<Outgoing> {
        let empty = |queue: &mut Queue| queue.items.is_empty();
        self.changed.wait_timeout_while(self.queue(), max, empty).unwrap().0.items.pop_front()
    }

    #[cfg(test)]
    pub fn drain(&self) -> Vec<Outgoing> {
        self.queue().items.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(n: usize) -> Message {
        Message::new().text(&n.to_string())
    }

    #[test]
    fn messages_leave_in_order_and_the_oldest_give_way() {
        let outbox = Outbox::default();
        (0..OUTBOX_MAX + 2).for_each(|n| outbox.push(1, text(n)));
        assert_eq!(outbox.next().unwrap().message, text(2));
        assert_eq!(outbox.next().unwrap().message, text(3));
        assert_eq!(outbox.drain().len(), OUTBOX_MAX - 2);
    }

    #[test]
    fn only_a_message_still_waiting_can_be_withdrawn() {
        let outbox = Outbox::default();
        outbox.post(Outgoing::new(1, text(1)).with_receipt("a".into()));
        outbox.post(Outgoing::new(1, text(2)).with_receipt("b".into()));
        assert!(outbox.withdraw("b") && !outbox.withdraw("b"));
        assert_eq!(outbox.next().unwrap().message, text(1));
        assert!(!outbox.withdraw("a"), "gia' in consegna");
    }

    #[test]
    fn closing_wakes_the_reader_and_refuses_new_messages() {
        let outbox = Outbox::default();
        std::thread::scope(|scope| {
            let reader = scope.spawn(|| outbox.next());
            outbox.close();
            assert_eq!(reader.join().unwrap(), None);
        });
        outbox.push(1, text(1));
        assert_eq!(outbox.next(), None);
    }
}
