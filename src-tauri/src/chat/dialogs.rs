//! I dialoghi su cui l'agente di un tab aspetta l'utente. Logica pura. Un dialogo si apre
//! quando un hook dice che una chiamata chiede qualcosa, e finisce solo con una prova che
//! riguarda lui: l'esito di quella chiamata, la risposta data dall'app, la fine del turno o
//! della sessione. Un tasto, un altro strumento che finisce o il tempo non provano nulla.

use crate::agents::{ToolCallMark, ToolCallStep, WaitKind};
use std::collections::VecDeque;

/// Dialoghi seguiti uno per uno: gli altri contano insieme, come quelli senza chiamata.
const MAX_ASKING: usize = 32;
/// Chiamate cominciate che si ricordano: le piu' vecchie non chiederanno piu' nulla.
const MAX_STARTED: usize = 64;
/// Byte dell'id e dell'impronta di una chiamata.
const MAX_MARK_BYTES: usize = 256;

struct Call {
    id: Option<String>,
    print: String,
    detached: bool,
}

impl Call {
    fn has_id(&self, id: &str) -> bool {
        self.id.as_deref() == Some(id)
    }
}

#[derive(Default)]
pub(super) struct OpenDialogs {
    /// Le chiamate che aspettano l'utente.
    asking: Vec<Call>,
    /// L'agente aspetta, ma non si sa per quale chiamata.
    unnamed: bool,
    /// Le chiamate cominciate: danno l'id a chi chiede un permesso senza portarlo.
    started: VecDeque<Call>,
}

fn is_bounded(mark: &ToolCallMark) -> bool {
    mark.print.len() <= MAX_MARK_BYTES && mark.id.as_ref().is_none_or(|id| id.len() <= MAX_MARK_BYTES)
}

impl OpenDialogs {
    pub fn any(&self) -> bool {
        self.unnamed || !self.asking.is_empty()
    }

    /// Niente da ricordare.
    pub fn is_empty(&self) -> bool {
        !self.any() && self.started.is_empty()
    }

    /// Gli id delle chiamate che aspettano: di queste si puo' cercare l'esito altrove.
    pub fn asking_ids(&self) -> Vec<String> {
        self.asking.iter().filter_map(|call| call.id.clone()).collect()
    }

    /// Cio' che un hook della chat dice di una chiamata.
    pub fn see(&mut self, mark: &ToolCallMark) {
        let Some(id) = mark.id.as_deref().filter(|_| is_bounded(mark)) else { return };
        match mark.step {
            ToolCallStep::Started => self.start(id, mark),
            ToolCallStep::Ended => self.end(id, &mark.print),
            ToolCallStep::Asks => {}
        }
    }

    fn start(&mut self, id: &str, mark: &ToolCallMark) {
        if self.asking.iter().any(|call| call.has_id(id)) {
            return;
        }
        // Gli hook arrivano da thread diversi: la richiesta puo' precedere l'inizio.
        if let Some(call) = self.asking.iter_mut().find(|call| call.id.is_none() && call.print == mark.print) {
            call.id = Some(id.to_string());
            return;
        }
        if self.started.len() >= MAX_STARTED {
            self.started.pop_front();
        }
        self.started.push_back(Call { id: Some(id.to_string()), print: mark.print.clone(), detached: mark.detached });
    }

    fn end(&mut self, id: &str, print: &str) {
        self.started.retain(|call| !call.has_id(id));
        if !self.ended(id) {
            self.close_one(|call| call.id.is_none() && call.print == print);
        }
    }

    /// La chiamata `id` ha avuto un esito. `false` = non aspettava nulla.
    pub fn ended(&mut self, id: &str) -> bool {
        self.close_one(|call| call.has_id(id))
    }

    fn close_one(&mut self, which: impl Fn(&Call) -> bool) -> bool {
        let at = self.asking.iter().position(which);
        at.map(|at| self.asking.remove(at)).is_some()
    }

    /// L'agente aspetta l'utente per `kind`, con la chiamata se l'hook la dice.
    pub fn ask(&mut self, mark: Option<&ToolCallMark>, kind: Option<WaitKind>) {
        match mark.filter(|mark| is_bounded(mark)) {
            Some(mark) => self.ask_for(mark),
            // L'avviso di un permesso ripete quello della chiamata che gia' aspetta.
            None if kind == Some(WaitKind::Permission) && !self.asking.is_empty() => {}
            None => self.unnamed = true,
        }
    }

    fn ask_for(&mut self, mark: &ToolCallMark) {
        let started = self.started.iter().rposition(|call| match &mark.id {
            Some(id) => call.has_id(id),
            None => call.print == mark.print,
        });
        let id = mark.id.clone().or(started.and_then(|at| self.started.remove(at)).and_then(|call| call.id));
        let full = self.asking.len() >= MAX_ASKING;
        let known = self.asking.iter_mut().find(|call| match (&call.id, &id) {
            (Some(known), Some(id)) => known == id,
            _ => call.print == mark.print,
        });
        match known {
            Some(call) => call.id = call.id.take().or(id),
            None if full => self.unnamed = true,
            None => self.asking.push(Call { id, print: mark.print.clone(), detached: mark.detached }),
        }
    }

    /// L'app ha dato all'agente la risposta alla richiesta portata da `mark`.
    pub fn answered(&mut self, mark: Option<&ToolCallMark>) {
        match mark.filter(|mark| is_bounded(mark)) {
            Some(mark) => {
                self.close_one(|call| match &mark.id {
                    Some(id) => call.has_id(id),
                    None => call.print == mark.print,
                });
            }
            None => self.unnamed = false,
        }
    }

    /// Il turno e' finito, o l'agente aspetta un messaggio: restano solo i dialoghi di chi
    /// lavora oltre il turno.
    pub fn turn_over(&mut self) {
        self.unnamed = false;
        self.asking.retain(|call| call.detached);
        self.started.retain(|call| call.detached);
    }

    /// La sessione e' finita, o nessun lavoro e' rimasto in corso.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(step: ToolCallStep, id: Option<&str>, print: &str) -> ToolCallMark {
        ToolCallMark { step, id: id.map(str::to_string), print: print.to_string(), detached: false }
    }

    fn started(id: &str, print: &str) -> ToolCallMark {
        mark(ToolCallStep::Started, Some(id), print)
    }

    fn asks(dialogs: &mut OpenDialogs, id: Option<&str>, print: &str) {
        dialogs.ask(Some(&mark(ToolCallStep::Asks, id, print)), Some(WaitKind::Permission));
    }

    fn ended(id: &str, print: &str) -> ToolCallMark {
        mark(ToolCallStep::Ended, Some(id), print)
    }

    #[test]
    fn the_request_takes_the_id_of_the_call_even_out_of_order() {
        for start_first in [true, false] {
            let mut dialogs = OpenDialogs::default();
            if start_first {
                dialogs.see(&started("c1", "p"));
            }
            asks(&mut dialogs, None, "p");
            if !start_first {
                dialogs.see(&started("c1", "p"));
            }
            assert_eq!(dialogs.asking_ids(), ["c1"], "{start_first}");
            dialogs.see(&ended("c2", "p"));
            assert!(dialogs.any(), "una chiamata uguale, ma un'altra");
            dialogs.see(&ended("c1", "p"));
            assert!(dialogs.is_empty());
        }
    }

    #[test]
    fn two_equal_calls_are_two_dialogs_and_a_question_told_twice_is_one() {
        let mut dialogs = OpenDialogs::default();
        dialogs.see(&started("c1", "p"));
        dialogs.see(&started("c2", "p"));
        asks(&mut dialogs, None, "p");
        asks(&mut dialogs, None, "p");
        dialogs.see(&ended("c1", "p"));
        assert_eq!(dialogs.asking_ids(), ["c2"]);
        dialogs.clear();

        // La domanda porta l'id; il permesso dello stesso strumento no, e l'inizio arriva tardi.
        asks(&mut dialogs, Some("q1"), "q");
        dialogs.see(&started("q1", "q"));
        asks(&mut dialogs, None, "q");
        dialogs.see(&ended("q1", "con le risposte"));
        assert!(dialogs.is_empty());
    }

    #[test]
    fn without_a_start_the_outcome_still_closes_the_dialog() {
        let mut dialogs = OpenDialogs::default();
        asks(&mut dialogs, None, "p");
        dialogs.see(&ended("c1", "altro"));
        assert!(dialogs.any());
        dialogs.see(&ended("c1", "p"));
        assert!(!dialogs.any());
    }

    #[test]
    fn a_late_notice_repeats_the_permission_but_another_wait_does_not() {
        let mut dialogs = OpenDialogs::default();
        asks(&mut dialogs, Some("c1"), "p");
        dialogs.ask(None, Some(WaitKind::Permission));
        dialogs.see(&ended("c1", "p"));
        assert!(!dialogs.any());

        asks(&mut dialogs, Some("c1"), "p");
        dialogs.ask(None, Some(WaitKind::Question));
        dialogs.see(&ended("c1", "p"));
        assert!(dialogs.any(), "il modulo aspetta ancora");
        dialogs.answered(None);
        assert!(!dialogs.any());
    }

    #[test]
    fn memory_is_bounded_and_what_does_not_fit_still_blocks() {
        let mut dialogs = OpenDialogs::default();
        for n in 0..MAX_STARTED + 5 {
            dialogs.see(&started(&format!("s{n}"), "p"));
        }
        assert_eq!(dialogs.started.len(), MAX_STARTED);
        for n in 0..MAX_ASKING + 5 {
            asks(&mut dialogs, Some(&format!("a{n}")), "q");
        }
        assert_eq!(dialogs.asking.len(), MAX_ASKING);
        for n in 0..MAX_ASKING + 5 {
            dialogs.see(&ended(&format!("a{n}"), "q"));
        }
        assert!(dialogs.any(), "di quelli in piu' non si sa l'esito");
        dialogs.turn_over();
        assert!(dialogs.is_empty());

        asks(&mut dialogs, Some(&"x".repeat(MAX_MARK_BYTES + 1)), "p");
        assert!(dialogs.any() && dialogs.asking.is_empty());
    }
}
