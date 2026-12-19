//! La conversazione in memoria. Ogni cambiamento ha un numero e parte verso l'interfaccia
//! nell'ordine in cui avviene; nulla finisce su disco o nei log.

use super::events::{
    AssistantActionState, AssistantChange, AssistantEvent, AssistantItem, AssistantPhase, AssistantProblem,
    AssistantRequest, AssistantRequestState,
};
use super::lock;
use std::collections::VecDeque;
use std::sync::Mutex;

/// Elementi ricordati.
const ITEMS_MAX: usize = 300;
/// Caratteri di una risposta: oltre, il resto si perde.
const ANSWER_MAX: usize = 20_000;

type Publish = Box<dyn Fn(&AssistantEvent) + Send + Sync>;

#[derive(Default)]
struct State {
    seq: u64,
    next_id: u64,
    phase: AssistantPhase,
    items: VecDeque<AssistantItem>,
}

pub struct Journal {
    state: Mutex<State>,
    publish: Publish,
}

/// Uno scambio gia' concluso, per ricordarlo a una sessione nuova.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exchange {
    pub question: String,
    pub answer: String,
}

impl Journal {
    pub fn new(publish: Publish) -> Self {
        Self { state: Mutex::default(), publish }
    }

    pub fn snapshot(&self) -> (u64, AssistantPhase, Vec<AssistantItem>) {
        let state = lock(&self.state);
        (state.seq, state.phase, state.items.iter().cloned().collect())
    }

    /// Ricomincia da capo.
    pub fn reset(&self, enabled: bool) {
        let state = &mut *lock(&self.state);
        state.items.clear();
        state.phase = AssistantPhase::Idle;
        self.emit(state, AssistantChange::Reset { enabled });
    }

    pub fn phase(&self, phase: AssistantPhase) {
        let state = &mut *lock(&self.state);
        if state.phase != phase {
            state.phase = phase;
            self.emit(state, AssistantChange::Phase { phase });
        }
    }

    pub fn user(&self, text: &str) {
        self.add(|id| AssistantItem::User { id, text: text.to_string() });
    }

    pub fn start_answer(&self) -> String {
        self.add(|id| AssistantItem::Answer { id, text: String::new(), streaming: true })
    }

    pub fn write(&self, answer: &str, delta: &str) {
        let state = &mut *lock(&self.state);
        let Some(AssistantItem::Answer { text, .. }) = state.items.iter_mut().find(|item| item.id() == answer) else {
            return;
        };
        let room = ANSWER_MAX.saturating_sub(text.chars().count());
        let delta: String = delta.chars().take(room).collect();
        if !delta.is_empty() {
            text.push_str(&delta);
            self.emit(state, AssistantChange::Text { id: answer.to_string(), delta });
        }
    }

    pub fn end_answer(&self, answer: &str) {
        self.change(answer, |item| {
            if let AssistantItem::Answer { streaming, .. } = item {
                *streaming = false;
            }
        });
    }

    pub fn start_action(&self, label: &str) -> String {
        let state = AssistantActionState::Running;
        self.add(|id| AssistantItem::Action { id, label: label.to_string(), state, detail: None })
    }

    pub fn end_action(&self, action: &str, ended: AssistantActionState, about: Option<String>) {
        self.change(action, |item| {
            if let AssistantItem::Action { state, detail, .. } = item {
                *state = ended;
                *detail = about;
            }
        });
    }

    pub fn ask(&self, request: AssistantRequest, expires_at: i64, announced: bool) -> String {
        let state = AssistantRequestState::Open;
        self.add(|id| AssistantItem::Request { id, request, state, outcome: None, expires_at, announced })
    }

    /// Segna com'e' finita una richiesta e la restituisce, se e' ancora nella conversazione.
    pub fn settle_request(
        &self,
        id: &str,
        settled: AssistantRequestState,
        told: Option<String>,
    ) -> Option<AssistantRequest> {
        let mut found = None;
        self.change(id, |item| {
            if let AssistantItem::Request { request, state, outcome, .. } = item {
                *state = settled;
                *outcome = told;
                found = Some(request.clone());
            }
        });
        found
    }

    pub fn interrupted(&self) {
        self.add(|id| AssistantItem::Interrupted { id });
    }

    pub fn problem(&self, problem: AssistantProblem, text: String) {
        self.add(|id| AssistantItem::Problem { id, problem, text });
    }

    pub fn ends_with_problem(&self) -> bool {
        matches!(lock(&self.state).items.back(), Some(AssistantItem::Problem { .. }))
    }

    /// Si riprova: il problema in fondo alla conversazione non c'e' piu'.
    pub fn drop_last_problem(&self) {
        let state = &mut *lock(&self.state);
        if matches!(state.items.back(), Some(AssistantItem::Problem { .. })) {
            if let Some(problem) = state.items.pop_back() {
                self.emit(state, AssistantChange::Dropped { id: problem.id().to_string() });
            }
        }
    }

    /// Gli scambi conclusi prima dell'ultima domanda, dal piu' vecchio.
    pub fn exchanges(&self) -> Vec<Exchange> {
        let mut exchanges: Vec<Exchange> = Vec::new();
        for item in &lock(&self.state).items {
            match item {
                AssistantItem::User { text, .. } => {
                    exchanges.push(Exchange { question: text.clone(), answer: String::new() });
                }
                AssistantItem::Answer { text, .. } => {
                    if let Some(last) = exchanges.last_mut() {
                        if !last.answer.is_empty() {
                            last.answer.push(' ');
                        }
                        last.answer.push_str(text);
                    }
                }
                _ => {}
            }
        }
        exchanges.pop();
        exchanges
    }

    fn add(&self, item: impl FnOnce(String) -> AssistantItem) -> String {
        let state = &mut *lock(&self.state);
        state.next_id += 1;
        let id = state.next_id.to_string();
        let item = item(id.clone());
        state.items.push_back(item.clone());
        self.emit(state, AssistantChange::Item { item });
        if state.items.len() > ITEMS_MAX {
            if let Some(oldest) = state.items.pop_front() {
                self.emit(state, AssistantChange::Dropped { id: oldest.id().to_string() });
            }
        }
        id
    }

    /// Cambia un elemento, se c'e' ancora e cambia davvero.
    fn change(&self, id: &str, edit: impl FnOnce(&mut AssistantItem)) {
        let state = &mut *lock(&self.state);
        let Some(item) = state.items.iter_mut().find(|item| item.id() == id) else { return };
        let before = item.clone();
        edit(item);
        if *item != before {
            let item = item.clone();
            self.emit(state, AssistantChange::Item { item });
        }
    }

    /// Sotto il lock: gli eventi arrivano nell'ordine dei loro numeri.
    fn emit(&self, state: &mut State, change: AssistantChange) {
        state.seq += 1;
        (self.publish)(&AssistantEvent { seq: state.seq, change });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn journal() -> (Journal, Arc<Mutex<Vec<AssistantEvent>>>) {
        let events: Arc<Mutex<Vec<AssistantEvent>>> = Arc::default();
        let sink = events.clone();
        (Journal::new(Box::new(move |event| sink.lock().unwrap().push(event.clone()))), events)
    }

    #[test]
    fn every_change_has_the_next_number_and_the_view_tells_the_last_one() {
        let (journal, events) = journal();
        journal.user("Ciao");
        let answer = journal.start_answer();
        journal.write(&answer, "Ec");
        journal.write(&answer, "co");
        journal.end_answer(&answer);
        // Niente di nuovo, nessun evento.
        journal.end_answer(&answer);
        journal.write(&answer, "");
        let seqs: Vec<u64> = events.lock().unwrap().iter().map(|event| event.seq).collect();
        assert_eq!(seqs, [1, 2, 3, 4, 5]);
        let (seq, _, items) = journal.snapshot();
        assert_eq!(seq, 5);
        assert_eq!(items[1], AssistantItem::Answer { id: answer, text: "Ecco".into(), streaming: false });
    }

    #[test]
    fn the_conversation_is_bounded() {
        let (journal, events) = journal();
        for _ in 0..=ITEMS_MAX {
            journal.interrupted();
        }
        assert_eq!(journal.snapshot().2.len(), ITEMS_MAX);
        let last = events.lock().unwrap().last().unwrap().change.clone();
        assert_eq!(last, AssistantChange::Dropped { id: "1".into() });

        let answer = journal.start_answer();
        journal.write(&answer, &"è".repeat(ANSWER_MAX + 5));
        journal.write(&answer, "altro");
        let Some(AssistantItem::Answer { text, .. }) = journal.snapshot().2.pop() else { panic!("risposta") };
        assert_eq!(text.chars().count(), ANSWER_MAX);
    }

    #[test]
    fn the_exchanges_leave_out_the_question_in_progress() {
        let (journal, _) = journal();
        journal.user("Prima");
        for text in ["Guardo.", "Fatto."] {
            let answer = journal.start_answer();
            journal.write(&answer, text);
        }
        journal.user("Seconda");
        assert_eq!(journal.exchanges(), [Exchange { question: "Prima".into(), answer: "Guardo. Fatto.".into() }]);
    }
}
