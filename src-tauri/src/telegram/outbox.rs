//! I messaggi da inviare, in ordine. La coda e' limitata: con la rete assente a
//! lungo si perdono i piu' vecchi, mai la memoria.

use super::message::Message;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

const OUTBOX_MAX: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub chat_id: i64,
    pub message: Message,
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
        let mut queue = self.queue();
        if queue.closed {
            return;
        }
        if queue.items.len() >= OUTBOX_MAX {
            queue.items.pop_front();
            log::warn!("telegram: troppi messaggi in attesa, scartato il più vecchio");
        }
        queue.items.push_back(Outgoing { chat_id, message });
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

    /// Scarta cio' che resta e sveglia chi aspetta.
    pub fn close(&self) {
        let mut queue = self.queue();
        queue.closed = true;
        queue.items.clear();
        drop(queue);
        self.changed.notify_all();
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
