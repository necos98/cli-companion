//! Chi osserva una chat senza esserne il destinatario: aspetta la risposta finale del
//! turno aperto da un messaggio. Il canale verso il frontend non cambia.
//!
//! Chi emette gli eventi aggiorna soltanto un posto in memoria (`TurnWatchers::see`), col
//! lock dello stato in mano: non aspetta mai chi osserva, che legge il risultato quando
//! vuole, dal suo thread (`TurnWatch::wait`). Un osservatore fermo non costa nulla e non
//! accumula eventi. Si toglie da solo quando il `TurnWatch` cade o si annulla.

use super::model::{ChatEvent, ChatItem, TurnOutcome};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Cosa resta di un turno finito: mai ragionamento, strumenti o file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnReply {
    pub outcome: TurnOutcome,
    /// L'ultimo messaggio dell'agente; `None` se non ha scritto nulla.
    pub text: Option<String>,
}

/// Com'e' finita l'attesa di una risposta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchEnd {
    Finished(TurnReply),
    /// La chat si e' chiusa, o non se ne sa piu' nulla da troppo tempo.
    Lost,
    Cancelled,
}

/// Quanto aspettare.
#[derive(Debug, Clone, Copy)]
pub struct WatchLimits {
    /// Perche' una chat chiusa torni.
    pub reconnect: Duration,
    /// In tutto.
    pub total: Duration,
}

/// Riconosce nella conversazione il turno del messaggio inviato (puro). Gli id degli
/// elementi non bastano: dopo una riconnessione la sorgente li rifa'.
#[derive(Debug)]
struct Tracker {
    /// Il messaggio, con gli spazi ridotti a uno.
    text: String,
    /// Messaggi uguali gia' presenti prima dell'invio.
    before: usize,
    /// Il messaggio e' comparso nella conversazione.
    seen: bool,
    /// Fini di turno che non riguardano il messaggio.
    known_turns: HashSet<String>,
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_turn_end(item: &ChatItem) -> bool {
    matches!(item, ChatItem::TurnEnd { .. })
}

fn turn_ids(items: &[ChatItem]) -> HashSet<String> {
    items.iter().filter(|item| is_turn_end(item)).map(|item| item.id().to_string()).collect()
}

impl Tracker {
    fn new(text: &str, items: &[ChatItem]) -> Self {
        let mut tracker = Self { text: squeezed(text), before: 0, seen: false, known_turns: turn_ids(items) };
        tracker.before = tracker.count(items);
        tracker
    }

    fn is_mine(&self, item: &ChatItem) -> bool {
        matches!(item, ChatItem::User { text, .. } if squeezed(text) == self.text)
    }

    fn count(&self, items: &[ChatItem]) -> usize {
        items.iter().filter(|item| self.is_mine(item)).count()
    }

    /// Un evento gia' applicato a `items`. `Some` = il turno del messaggio e' finito.
    fn see(&mut self, items: &[ChatItem], event: &ChatEvent) -> Option<TurnReply> {
        match event {
            ChatEvent::Snapshot { .. } => self.realign(items),
            ChatEvent::Upsert { item: ChatItem::TurnEnd { id, .. } } if !self.known_turns.contains(id) => {
                let end = items.iter().rposition(|item| item.id() == id)?;
                self.reply(items, end)
            }
            ChatEvent::Upsert { item } if !self.seen && self.is_mine(item) => {
                self.seen = self.count(items) > self.before;
                None
            }
            _ => None,
        }
    }

    /// La sorgente ha riscritto la conversazione: si ritrova il messaggio e, se il turno
    /// e' finito nel frattempo, la sua risposta.
    fn realign(&mut self, items: &[ChatItem]) -> Option<TurnReply> {
        self.seen = self.seen || self.count(items) > self.before;
        self.known_turns = turn_ids(items);
        let sent = items.iter().rposition(|item| self.is_mine(item)).filter(|_| self.seen)?;
        let end = items[sent..].iter().position(is_turn_end)?;
        self.reply(items, sent + end)
    }

    /// La risposta del turno che finisce in `items[end]`: l'ultimo testo dell'agente dopo
    /// il messaggio, o dopo la fine del turno precedente.
    fn reply(&self, items: &[ChatItem], end: usize) -> Option<TurnReply> {
        let ChatItem::TurnEnd { outcome, .. } = &items[end] else { return None };
        let turn = &items[..end];
        let sent = turn.iter().rposition(|item| self.is_mine(item)).filter(|_| self.seen);
        let start = sent.or_else(|| turn.iter().rposition(is_turn_end)).map_or(0, |at| at + 1);
        let text = turn[start..].iter().rev().find_map(|item| match item {
            ChatItem::Assistant { text, .. } if !text.trim().is_empty() => Some(text.clone()),
            _ => None,
        });
        Some(TurnReply { outcome: *outcome, text })
    }
}

struct Progress {
    tracker: Tracker,
    end: Option<WatchEnd>,
    closed: bool,
}

struct Slot {
    progress: Mutex<Progress>,
    changed: Condvar,
}

impl Slot {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Il primo esito vale, gli altri si ignorano.
    fn finish(&self, end: WatchEnd) {
        self.progress().end.get_or_insert(end);
        self.changed.notify_all();
    }

    fn set_closed(&self, closed: bool) {
        self.progress().closed = closed;
        self.changed.notify_all();
    }
}

/// Gli osservatori dei tab: al piu' uno per tab.
#[derive(Default)]
pub(super) struct TurnWatchers(Mutex<HashMap<String, Arc<Slot>>>);

impl TurnWatchers {
    fn slots(&self) -> MutexGuard<'_, HashMap<String, Arc<Slot>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn slot(&self, tab_id: &str) -> Option<Arc<Slot>> {
        self.slots().get(tab_id).cloned()
    }

    /// Aspetta la risposta a `text`, che sta per essere inviato nella conversazione
    /// `items`. `None`: per il tab se ne aspetta gia' una.
    pub fn watch(self: &Arc<Self>, tab_id: &str, text: &str, items: &[ChatItem]) -> Option<TurnWatch> {
        let mut slots = self.slots();
        if slots.contains_key(tab_id) {
            return None;
        }
        let progress = Progress { tracker: Tracker::new(text, items), end: None, closed: false };
        let slot = Arc::new(Slot { progress: Mutex::new(progress), changed: Condvar::new() });
        slots.insert(tab_id.to_string(), Arc::clone(&slot));
        Some(TurnWatch(Registration { tab_id: tab_id.to_string(), slot, watchers: Arc::clone(self) }))
    }

    /// Eventi gia' applicati e inoltrati. Non blocca.
    pub fn see(&self, tab_id: &str, items: &[ChatItem], events: &[ChatEvent]) {
        let Some(slot) = self.slot(tab_id) else { return };
        for event in events {
            match event {
                ChatEvent::Closed { .. } => slot.set_closed(true),
                ChatEvent::Snapshot { .. } => slot.set_closed(false),
                _ => {}
            }
            let reply = slot.progress().tracker.see(items, event);
            if let Some(reply) = reply {
                slot.finish(WatchEnd::Finished(reply));
            }
        }
    }

    /// La chat del tab e' di nuovo aperta.
    pub fn reopened(&self, tab_id: &str) {
        if let Some(slot) = self.slot(tab_id) {
            slot.set_closed(false);
        }
    }

    /// Il terminale del tab e' finito: non arrivera' piu' nulla.
    pub fn forget(&self, tab_id: &str) {
        let slot = self.slots().remove(tab_id);
        if let Some(slot) = slot {
            slot.finish(WatchEnd::Lost);
        }
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.slots().len()
    }
}

#[derive(Clone)]
struct Registration {
    tab_id: String,
    slot: Arc<Slot>,
    watchers: Arc<TurnWatchers>,
}

impl Registration {
    fn remove(&self) {
        let mut slots = self.watchers.slots();
        if slots.get(&self.tab_id).is_some_and(|slot| Arc::ptr_eq(slot, &self.slot)) {
            slots.remove(&self.tab_id);
        }
    }
}

/// L'attesa di una risposta. Lasciarla cadere toglie l'osservatore.
pub struct TurnWatch(Registration);

impl Drop for TurnWatch {
    fn drop(&mut self) {
        self.0.remove();
    }
}

impl TurnWatch {
    /// Blocca finche' il turno finisce, l'attesa viene annullata o scadono i limiti.
    pub fn wait(&self, limits: WatchLimits) -> WatchEnd {
        let started = Instant::now();
        let mut closed_since: Option<Instant> = None;
        let mut progress = self.0.slot.progress();
        loop {
            if let Some(end) = progress.end.take() {
                return end;
            }
            let now = Instant::now();
            let mut left = limits.total.saturating_sub(now - started);
            closed_since = progress.closed.then(|| closed_since.unwrap_or(now));
            if let Some(since) = closed_since {
                left = left.min(limits.reconnect.saturating_sub(now - since));
            }
            if left.is_zero() {
                return WatchEnd::Lost;
            }
            progress = self.0.slot.changed.wait_timeout(progress, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Per annullare l'attesa da un altro thread.
    pub fn canceller(&self) -> WatchCancel {
        WatchCancel(self.0.clone())
    }
}

pub struct WatchCancel(Registration);

impl WatchCancel {
    /// Sveglia chi aspetta e toglie subito l'osservatore.
    pub fn cancel(&self) {
        self.0.remove();
        self.0.slot.finish(WatchEnd::Cancelled);
    }
}
