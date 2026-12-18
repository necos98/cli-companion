//! Niente di cio' che l'app scrive finisce in un dialogo aperto dell'agente, e la chat torna
//! a scrivere appena quel dialogo e' finito.

use super::*;
use crate::agents::testing::FakeIntegration;
use crate::agents::{ChatContext, Effort, PermissionMode, TerminalInput};
use crate::chat::hub::{AfarError, ChatHub, ChatOutput};
use crate::ipc::NotifyPayload;
use crate::platform::Target;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TAB: &str = "tab-1";
const AGENT: &str = "fake";

struct NoTerminal;

impl TerminalInput for NoTerminal {
    fn write(&self, _: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn write_after(&self, _: Duration, _: Vec<u8>) {}
}

struct Desk {
    hub: ChatHub,
    agent: FakeIntegration,
    told: Arc<Mutex<Vec<bool>>>,
}

impl Desk {
    fn closed() -> Self {
        Self { hub: ChatHub::default(), agent: FakeIntegration::full(AGENT), told: Arc::default() }
    }

    fn new() -> Self {
        let desk = Self::closed();
        desk.open();
        desk
    }

    fn open(&self) {
        let told = Arc::clone(&self.told);
        let output: ChatOutput = Arc::new(move |event| {
            if let ChatEvent::DialogChanged { open } = event {
                told.lock().unwrap().push(open);
            }
        });
        let terminal = Arc::new(NoTerminal);
        let ctx = ChatContext { tab_id: TAB.to_string(), target: Target::Windows, transcript_path: None, terminal };
        self.hub.open(&self.agent, AGENT, ctx, output).unwrap();
    }

    fn told(&self) -> Vec<bool> {
        std::mem::take(&mut *self.told.lock().unwrap())
    }

    fn hook(&self, event: &str, fields: Value) -> NotifyPayload {
        let mut payload = json!({ "event": event, "agent": AGENT, "tab_id": TAB });
        payload.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        let payload: NotifyPayload = serde_json::from_value(payload).unwrap();
        self.hub.note_hook(TAB, &payload);
        payload
    }

    fn call(&self, step: &str, id: &str) {
        self.hook("chat", json!({ "call": call(step, Some(id), id, false) }));
    }

    /// La chiamata `id` comincia e apre il dialogo del suo permesso, che non ne porta l'id.
    fn permission(&self, id: &str) -> NotifyPayload {
        self.call("started", id);
        self.hook("needs-input", json!({ "notification_type": "permission", "call": call("asks", None, id, false) }))
    }

    /// Nessuna strada che scrive nel terminale passa: ne' la chat ne' chi scrive da lontano.
    #[track_caller]
    fn assert_blocked(&self) {
        let dialog = || Err(AfarError::Dialog.to_string());
        let sent = self.agent.chat.received().len();
        assert_eq!(self.hub.send(TAB, "ciao"), dialog());
        assert_eq!(self.hub.set_model(TAB, "m"), dialog());
        assert_eq!(self.hub.set_effort(TAB, Effort::High), dialog());
        assert_eq!(self.hub.set_mode(TAB, PermissionMode::Plan), dialog());
        assert_eq!(self.hub.send_from_afar(TAB, "ciao").err(), Some(AfarError::Dialog));
        assert_eq!(self.agent.chat.received().len(), sent);
    }

    #[track_caller]
    fn assert_free(&self) {
        assert_eq!(self.hub.send(TAB, "ciao"), Ok(()));
        assert!(self.hub.send_from_afar(TAB, "ciao").is_ok());
    }
}

fn call(step: &str, id: Option<&str>, print: &str, detached: bool) -> Value {
    json!({ "step": step, "id": id, "print": print, "detached": detached })
}

fn turn_end() -> ChatEvent {
    upsert(ChatItem::TurnEnd { id: "t1".into(), outcome: TurnOutcome::Ok, usage: None })
}

#[test]
fn an_open_card_stops_every_write_until_it_is_answered() {
    let desk = Desk::new();
    let card = |state| upsert(permission("p1", &[PermissionDecision::Once, PermissionDecision::Reject], state));
    desk.agent.chat.emit(card(PermissionState::Open));
    desk.assert_blocked();
    desk.agent.chat.emit(card(PermissionState::Expired));
    desk.assert_free();
}

#[test]
fn a_dialog_in_the_terminal_ends_only_with_its_own_outcome() {
    let desk = Desk::new();
    desk.call("started", "parallelo");
    desk.permission("c1");
    desk.assert_blocked();

    // Uno strumento in parallelo finisce, l'agente scrive, un messaggio va in coda.
    desk.call("ended", "parallelo");
    desk.agent.chat.emit(upsert(assistant("a1", "intanto")));
    desk.hook("chat", json!({ "chat": { "k": "prompt" } }));
    desk.assert_blocked();

    // L'utente ha risposto nel terminale: il turno continua e si scrive di nuovo.
    desk.call("ended", "c1");
    desk.assert_free();
    assert_eq!(desk.told(), [true, false]);
}

#[test]
fn an_answer_given_by_the_app_frees_the_chat_at_once() {
    let desk = Desk::new();
    let request = desk.permission("c1");
    desk.assert_blocked();
    desk.hub.dialog_answered(TAB, request.call.as_ref());
    desk.assert_free();
}

#[test]
fn a_refusal_no_hook_reports_is_found_in_the_history() {
    let desk = Desk::new();
    assert!(!desk.hub.typed_in_terminal(TAB), "nessun dialogo, niente da cercare");
    desk.permission("c1");
    assert!(desk.hub.typed_in_terminal(TAB));
    assert!(!desk.hub.typed_in_terminal(TAB), "si sta gia' cercando");
    assert!(desk.hub.check_outcomes(TAB), "una freccia non e' una risposta");
    desk.assert_blocked();

    desk.agent.chat.outcomes.lock().unwrap().push("c1".into());
    assert!(!desk.hub.check_outcomes(TAB));
    assert_eq!(desk.told(), [true, false]);
    desk.assert_free();
}

#[test]
fn the_search_for_an_outcome_gives_up_and_a_new_key_starts_it_again() {
    let desk = Desk::new();
    desk.permission("c1");
    assert!(desk.hub.typed_in_terminal(TAB));
    let searches = (0..20).take_while(|_| desk.hub.check_outcomes(TAB)).count();
    assert!((1..19).contains(&searches), "{searches}");
    desk.assert_blocked();
    assert!(desk.hub.typed_in_terminal(TAB));
}

#[test]
fn a_chat_opened_on_a_dialog_knows_it_and_one_opened_after_the_refusal_is_free() {
    let desk = Desk::closed();
    desk.permission("c1");
    desk.open();
    assert_eq!(desk.told(), [true]);
    desk.assert_blocked();

    desk.hub.close(TAB);
    desk.agent.chat.outcomes.lock().unwrap().push("c1".into());
    desk.open();
    assert_eq!(desk.told().last(), Some(&false));
    desk.assert_free();
}

#[test]
fn the_dialog_of_a_background_agent_outlives_the_turn() {
    let desk = Desk::new();
    let asks = || {
        let mark = call("asks", None, "sub", true);
        desk.hook("needs-input", json!({ "notification_type": "permission", "call": mark }));
    };
    desk.hook("chat", json!({ "call": call("started", Some("a1/c1"), "sub", true) }));
    asks();
    desk.agent.chat.emit(turn_end());
    desk.hook("finished", json!({ "background_work": 1 }));
    desk.hook("session-start", json!({ "source": "compact" }));
    desk.assert_blocked();
    desk.hook("chat", json!({ "call": call("ended", Some("a1/c1"), "sub", true) }));
    desk.assert_free();

    for (event, fields) in
        [("finished", json!({ "background_work": 0 })), ("session-end", json!({})), ("session-start", json!({}))]
    {
        asks();
        desk.assert_blocked();
        desk.hook(event, fields);
        desk.assert_free();
    }
}

#[test]
fn an_agent_that_does_not_read_messages_from_the_terminal_keeps_receiving_them() {
    let desk = Desk::closed();
    desk.agent.chat.features.lock().unwrap().types_in_terminal = false;
    desk.open();
    desk.permission("c1");
    desk.agent.chat.emit(upsert(permission("p1", &[PermissionDecision::Once], PermissionState::Open)));
    desk.assert_free();
    assert!(desk.told().is_empty());
}

#[test]
fn a_source_cannot_free_the_chat_and_a_closed_terminal_is_forgotten() {
    let desk = Desk::new();
    desk.permission("c1");
    desk.agent.chat.emit(ChatEvent::DialogChanged { open: false });
    desk.assert_blocked();
    assert_eq!(desk.told(), [true]);
    desk.hub.forget_tab(TAB);
    assert_eq!(desk.hub.remembered_terminals(), 0);
}
