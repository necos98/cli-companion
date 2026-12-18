//! Le richieste degli hook trattenute dalla chat: permessi e domande. Un hook che
//! chiede qualcosa all'utente aspetta la risposta dell'app: se la chat del tab e' in
//! vista, la richiesta diventa una card e l'hook aspetta la risposta; altrimenti si
//! rilascia subito, senza decisione, e l'agente chiede nel suo terminale. Un permesso,
//! con qualcuno che puo' decidere lontano dal PC (`remote`) e la finestra non in primo
//! piano, si trattiene anche senza card, finche' la finestra torna davanti. Qui ci sono
//! le viste dei tab, le attese e la loro risposta; la card la pubblica l'hub.

use super::limits::{MAX_CHAT_VIEWS, MAX_HELD_REQUESTS};
use super::permissions::CARD_PREFIX;
use super::question::{question_card_id, QuestionReply};
use crate::agents::PermissionVerdict;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Ogni quanto l'attesa controlla se l'hook o la chat se ne sono andati.
const CHECK_EVERY: Duration = Duration::from_millis(250);

/// Dove consegnare la risposta a un hook: ogni genere di richiesta ha la sua.
pub(super) enum AnswerTo {
    Permission(SyncSender<PermissionVerdict>),
    Question(SyncSender<QuestionReply>),
}

/// La risposta a un genere di richiesta trattenuta.
pub(super) trait HeldAnswer: Sized {
    fn slot(sender: SyncSender<Self>) -> AnswerTo;
    /// Dove consegnarla, se l'hook in attesa aspetta proprio questo genere.
    fn sender(slot: &AnswerTo) -> Option<&SyncSender<Self>>;
}

impl HeldAnswer for PermissionVerdict {
    fn slot(sender: SyncSender<Self>) -> AnswerTo {
        AnswerTo::Permission(sender)
    }

    fn sender(slot: &AnswerTo) -> Option<&SyncSender<Self>> {
        match slot {
            AnswerTo::Permission(sender) => Some(sender),
            AnswerTo::Question(_) => None,
        }
    }
}

impl HeldAnswer for QuestionReply {
    fn slot(sender: SyncSender<Self>) -> AnswerTo {
        AnswerTo::Question(sender)
    }

    fn sender(slot: &AnswerTo) -> Option<&SyncSender<Self>> {
        match slot {
            AnswerTo::Question(sender) => Some(sender),
            AnswerTo::Permission(_) => None,
        }
    }
}

/// Un hook in attesa: il tab e dove consegnare la risposta.
struct Waiter {
    tab_id: String,
    /// La richiesta e' una card nella chat in vista.
    card: bool,
    answer: AnswerTo,
}

#[derive(Default)]
struct Desk {
    /// La finestra dell'app non e' in primo piano. Finche' non si sa, e' davanti:
    /// nessuna richiesta senza card si trattiene.
    in_background: bool,
    /// Tab che mostrano la chat (vista scelta dall'utente).
    chat_visible: HashSet<String>,
    /// Hook in attesa, per id della card.
    waiting: HashMap<String, Waiter>,
    /// Card di domande tenute da un hook (id -> tab), finche' non ne e' pubblicato lo
    /// stato finale: fra la risposta e la card chiusa non passano alla sessione.
    questions: HashMap<String, String>,
    next: u64,
}

impl Desk {
    /// Rilascia gli hook mostrati nella chat del tab: chiudere il canale li sveglia
    /// senza decisione. Chi aspetta solo una risposta da lontano non dipende dalla chat.
    fn release_cards(&mut self, tab_id: &str) {
        self.waiting.retain(|_, waiter| waiter.tab_id != tab_id || !waiter.card);
    }

    fn number(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Mette in attesa la richiesta `id`, se c'e' posto e non c'e' gia'.
    fn hold<A: HeldAnswer>(&mut self, tab_id: &str, id: String, card: bool) -> Option<Pending<A>> {
        if self.waiting.len() >= MAX_HELD_REQUESTS || self.waiting.contains_key(&id) {
            return None;
        }
        let (answer, receiver) = sync_channel(1);
        self.waiting.insert(id.clone(), Waiter { tab_id: tab_id.to_string(), card, answer: A::slot(answer) });
        Some(Pending { id, card, answer: receiver })
    }

    fn hold_permission(&mut self, tab_id: &str, card: bool) -> Option<Pending<PermissionVerdict>> {
        let id = format!("{CARD_PREFIX}{}", self.number());
        self.hold(tab_id, id, card)
    }

    /// L'hook in attesa della card `id`, se e' del tab.
    fn waiter(&self, tab_id: &str, id: &str) -> Option<&Waiter> {
        self.waiting.get(id).filter(|waiter| waiter.tab_id == tab_id)
    }
}

/// Le viste dei tab e gli hook in attesa di una risposta dalla chat.
#[derive(Default)]
pub(super) struct HeldDesk(Mutex<Desk>);

/// Una richiesta registrata: l'id della sua card e da dove arriva la risposta.
pub(super) struct Pending<A> {
    pub id: String,
    /// Va mostrata come card nella chat.
    pub card: bool,
    answer: Receiver<A>,
}

impl HeldDesk {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// L'utente ha scelto la vista del tab. Lasciare la chat rilascia le
    /// richieste in attesa: l'agente le mostra nel terminale.
    pub fn set_chat_visible(&self, tab_id: &str, visible: bool) {
        let mut desk = self.desk();
        if !visible {
            desk.chat_visible.remove(tab_id);
            desk.release_cards(tab_id);
            return;
        }
        if desk.chat_visible.len() >= MAX_CHAT_VIEWS && !desk.chat_visible.contains(tab_id) {
            // Pieno: un tab dimenticato torna a chiedere nel terminale, come senza chat.
            desk.chat_visible.clear();
        }
        desk.chat_visible.insert(tab_id.to_string());
    }

    /// Il tab non c'e' piu': si dimentica la vista e si rilasciano le attese.
    pub fn forget_tab(&self, tab_id: &str) {
        let mut desk = self.desk();
        desk.chat_visible.remove(tab_id);
        desk.waiting.retain(|_, waiter| waiter.tab_id != tab_id);
    }

    /// La chat del tab si e' chiusa: le sue card si rilasciano, la vista resta.
    pub fn release_cards(&self, tab_id: &str) {
        self.desk().release_cards(tab_id);
    }

    pub fn release_all(&self) {
        self.desk().waiting.clear();
    }

    /// La finestra dell'app e' passata in primo piano, o non lo e' piu'. Chi torna al
    /// PC non deve restare fermo: le richieste senza card passano al terminale.
    pub fn set_foreground(&self, foreground: bool) {
        let mut desk = self.desk();
        desk.in_background = !foreground;
        if foreground {
            desk.waiting.retain(|_, waiter| waiter.card);
        }
    }

    /// Nessuno puo' piu' decidere da lontano: restano solo le richieste con una card.
    pub fn release_without_card(&self) {
        self.desk().waiting.retain(|_, waiter| waiter.card);
    }

    /// Registra un permesso del tab come card, solo se la sua chat e' in vista e
    /// c'e' posto; `None` = la card non la vedrebbe nessuno.
    pub fn enqueue(&self, tab_id: &str) -> Option<Pending<PermissionVerdict>> {
        let mut desk = self.desk();
        if !desk.chat_visible.contains(tab_id) {
            return None;
        }
        desk.hold_permission(tab_id, true)
    }

    /// Registra un permesso che solo chi e' lontano dal PC puo' vedere: mai con la
    /// finestra in primo piano, dove l'utente aspetterebbe il dialogo del terminale.
    pub fn enqueue_unseen(&self, tab_id: &str) -> Option<Pending<PermissionVerdict>> {
        let mut desk = self.desk();
        if !desk.in_background {
            return None;
        }
        desk.hold_permission(tab_id, false)
    }

    /// Registra una domanda del tab come card, alle stesse condizioni di `enqueue`.
    /// La card prende l'id della chiamata dell'agente, se ne ha una.
    pub fn enqueue_question(&self, tab_id: &str, call: Option<&str>) -> Option<Pending<QuestionReply>> {
        let mut desk = self.desk();
        if !desk.chat_visible.contains(tab_id) {
            return None;
        }
        let id = match call {
            Some(call) => question_card_id(call),
            None => question_card_id(&format!("hook:{}", desk.number())),
        };
        if desk.questions.contains_key(&id) {
            return None;
        }
        let pending = desk.hold(tab_id, id.clone(), true)?;
        desk.questions.insert(id, tab_id.to_string());
        Some(pending)
    }

    /// La card della domanda `id` ha il suo stato finale: l'hook non c'entra piu'.
    pub fn question_closed(&self, id: &str) {
        self.desk().questions.remove(id);
    }

    /// Una richiesta del tab aspetta una risposta.
    pub fn is_waiting(&self, tab_id: &str) -> bool {
        self.desk().waiting.values().any(|waiter| waiter.tab_id == tab_id)
    }

    /// La domanda `id` del tab e' di un hook, che aspetta o ha appena smesso.
    pub fn holds_question(&self, tab_id: &str, id: &str) -> bool {
        self.desk().questions.get(id).is_some_and(|tab| tab == tab_id)
    }

    /// Rilascia senza risposta l'hook della card `id` del tab: l'agente chiede nel suo
    /// terminale. `false` = non aspettava piu'.
    pub fn release(&self, tab_id: &str, id: &str) -> bool {
        let mut desk = self.desk();
        desk.waiter(tab_id, id).is_some() && desk.waiting.remove(id).is_some()
    }

    /// Consegna la risposta all'hook in attesa della card `id` del tab.
    /// `false` = non c'e' piu' (gia' risposta, rilasciata o scaduta).
    pub fn answer<A: HeldAnswer>(&self, tab_id: &str, id: &str, answer: A) -> bool {
        let mut desk = self.desk();
        if desk.waiter(tab_id, id).and_then(|waiter| A::sender(&waiter.answer)).is_none() {
            return false;
        }
        let waiter = desk.waiting.remove(id);
        // Il canale ha un posto e riceve una sola risposta: l'invio non blocca.
        waiter.as_ref().and_then(|w| A::sender(&w.answer)).is_some_and(|sender| sender.try_send(answer).is_ok())
    }

    /// Aspetta la risposta della card per al massimo `timeout`, smettendo
    /// prima se `gone()` (l'hook o la chat non ci sono piu') o se la richiesta
    /// viene rilasciata. Alla fine la richiesta non e' piu' in attesa.
    pub fn wait<A: HeldAnswer>(&self, pending: Pending<A>, timeout: Duration, gone: &dyn Fn() -> bool) -> Option<A> {
        let deadline = Instant::now() + timeout;
        let answer = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match pending.answer.recv_timeout(left.min(CHECK_EVERY)) {
                Ok(answer) => break Some(answer),
                Err(RecvTimeoutError::Disconnected) => break None,
                Err(RecvTimeoutError::Timeout) if left.is_zero() || gone() => break None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        self.desk().waiting.remove(&pending.id);
        // Una risposta arrivata mentre l'attesa finiva vale comunque.
        answer.or_else(|| pending.answer.try_recv().ok())
    }
}
