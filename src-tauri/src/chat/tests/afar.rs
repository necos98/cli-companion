//! La chat guidata da lontano: chi aspetta una risposta non tocca il canale del
//! frontend, la riceve una volta sola e un messaggio non puo' finire in un dialogo.

use super::*;
use crate::agents::testing::FakeIntegration;
use crate::agents::{ChatContext, TerminalInput};
use crate::chat::hub::{AfarError, ChatHub, ChatOutput};
use crate::chat::terminal_gate::TerminalGate;
use crate::chat::turns::{TurnReply, TurnWatch, WatchEnd, WatchLimits};
use crate::chat::PermissionPrompt;
use crate::ipc::NotifyPayload;
use crate::platform::Target;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TAB: &str = "tab-1";
const AGENT: &str = "fake";
const LONG: Duration = Duration::from_secs(20);
/// Si aspetta davvero: l'esito arriva da un altro thread, o e' gia' pronto.
const PATIENT: WatchLimits = WatchLimits { reconnect: LONG, total: LONG };
/// Cio' che non e' gia' successo non si aspetta.
const NOW: WatchLimits = WatchLimits { reconnect: Duration::ZERO, total: Duration::ZERO };

struct NoTerminal;

impl TerminalInput for NoTerminal {
    fn write(&self, _: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn write_after(&self, _: Duration, _: Vec<u8>) {}
}

fn ctx() -> ChatContext {
    let terminal = Arc::new(NoTerminal);
    ChatContext { tab_id: TAB.to_string(), target: Target::Windows, transcript_path: None, terminal }
}

#[derive(Clone, Default)]
struct Received(Arc<Mutex<Vec<ChatEvent>>>);

impl Received {
    fn output(&self) -> ChatOutput {
        let events = Arc::clone(&self.0);
        Arc::new(move |event| events.lock().unwrap().push(event))
    }

    fn events(&self) -> Vec<ChatEvent> {
        self.0.lock().unwrap().clone()
    }
}

/// Una chat aperta dal frontend.
struct Desk {
    hub: ChatHub,
    agent: FakeIntegration,
    frontend: Received,
}

impl Desk {
    fn new(history: Vec<ChatItem>) -> Self {
        let desk = Self { hub: ChatHub::default(), agent: FakeIntegration::full(AGENT), frontend: Received::default() };
        *desk.agent.chat.items.lock().unwrap() = history;
        desk.open();
        desk
    }

    fn open(&self) {
        self.hub.open(&self.agent, AGENT, ctx(), self.frontend.output()).unwrap();
    }

    fn send(&self, text: &str) -> TurnWatch {
        self.hub.send_from_afar(TAB, text).unwrap_or_else(|error| panic!("non inviato: {error:?}"))
    }

    fn refused(&self) -> AfarError {
        self.hub.send_from_afar(TAB, "ciao").err().expect("doveva essere rifiutato")
    }

    fn emit(&self, items: Vec<ChatItem>) {
        items.into_iter().for_each(|item| self.agent.chat.emit(upsert(item)));
    }

    fn hook(&self, event: &str, wait: Option<&str>) {
        let payload = json!({ "event": event, "agent": AGENT, "tab_id": TAB, "notification_type": wait });
        let payload: NotifyPayload = serde_json::from_value(payload).unwrap();
        self.hub.note_hook(TAB, &payload);
    }
}

fn user(id: &str, text: &str) -> ChatItem {
    ChatItem::User { id: id.into(), text: text.into(), origin: ChatOrigin::Chat, truncated: false }
}

fn reasoning(id: &str) -> ChatItem {
    ChatItem::Reasoning { id: id.into(), text: "penso".into(), streaming: false, truncated: false }
}

fn turn_end(id: &str, outcome: TurnOutcome) -> ChatItem {
    ChatItem::TurnEnd { id: id.into(), outcome, usage: None }
}

fn done(text: &str) -> WatchEnd {
    WatchEnd::Finished(TurnReply { outcome: TurnOutcome::Ok, text: Some(text.into()) })
}

#[test]
fn only_the_final_text_of_the_turn_comes_back() {
    let desk = Desk::new(vec![user("u0", "prima"), assistant("a0", "vecchia"), turn_end("t0", TurnOutcome::Ok)]);
    let watch = desk.send("fai  questo\n");
    desk.emit(vec![user("u1", "fai questo"), assistant("a1", "comincio"), reasoning("r1")]);
    desk.emit(vec![assistant("a2", "fat")]);
    desk.agent.chat.emit(append("a2", "to"));
    assert_eq!(desk.hub.watched_turns(), 1);
    desk.emit(vec![reasoning("r2"), turn_end("t1", TurnOutcome::Ok), turn_end("t1", TurnOutcome::Ok)]);
    assert_eq!(watch.wait(PATIENT), done("fatto"));
    assert_eq!(watch.wait(NOW), WatchEnd::Lost, "una volta sola");
    drop(watch);
    assert_eq!(desk.hub.watched_turns(), 0);
}

#[test]
fn a_failed_or_silent_turn_is_reported_without_an_old_text() {
    let desk = Desk::new(vec![assistant("a0", "vecchia"), turn_end("t0", TurnOutcome::Ok)]);
    let watch = desk.send("vai");
    desk.emit(vec![user("u1", "vai"), reasoning("r1"), turn_end("t1", TurnOutcome::Failed)]);
    let failed = WatchEnd::Finished(TurnReply { outcome: TurnOutcome::Failed, text: None });
    assert_eq!(watch.wait(PATIENT), failed);
}

#[test]
fn a_reconnection_with_new_ids_gives_the_reply_exactly_once() {
    let desk = Desk::new(Vec::new());
    let watch = desk.send("continua");
    desk.emit(vec![user("local:1", "continua")]);
    // La sorgente torna con la conversazione riscritta: il turno e' ancora aperto...
    desk.agent.chat.emit(ChatEvent::Snapshot { items: vec![user("h1", "continua"), assistant("h2", "quasi")] });
    assert_eq!(watch.wait(NOW), WatchEnd::Lost, "non c'e' ancora una risposta");
    // ...e poi finito, con altri id ancora.
    let finished = vec![user("k1", "continua"), assistant("k2", "ecco"), turn_end("k3", TurnOutcome::Ok)];
    desk.agent.chat.emit(ChatEvent::Snapshot { items: finished.clone() });
    desk.agent.chat.emit(ChatEvent::Snapshot { items: finished });
    assert_eq!(watch.wait(PATIENT), done("ecco"));
    assert_eq!(watch.wait(NOW), WatchEnd::Lost);
}

#[test]
fn the_reply_to_an_equal_older_message_is_not_mistaken_for_the_new_one() {
    let history = vec![user("u0", "continua"), assistant("a0", "vecchia"), turn_end("t0", TurnOutcome::Ok)];
    let desk = Desk::new(history.clone());
    let watch = desk.send("continua");
    desk.agent.chat.emit(ChatEvent::Snapshot { items: history });
    assert_eq!(watch.wait(NOW), WatchEnd::Lost);
    desk.emit(vec![user("u1", "continua"), assistant("a1", "nuova"), turn_end("t1", TurnOutcome::Ok)]);
    assert_eq!(watch.wait(PATIENT), done("nuova"));
}

#[test]
fn the_frontend_receives_the_same_events_with_or_without_a_watcher_that_never_reads() {
    let turn = || {
        vec![user("u1", "vai"), assistant("a1", "uno"), reasoning("r1"), notice("n1"), turn_end("t1", TurnOutcome::Ok)]
    };
    let (watched, plain) = (Desk::new(Vec::new()), Desk::new(Vec::new()));
    let never_read = watched.send("vai");
    watched.emit(turn());
    plain.emit(turn());
    assert_eq!(watched.frontend.events(), plain.frontend.events());
    assert_eq!(watched.frontend.events().len(), 1 + turn().len());
    drop(never_read);
}

#[test]
fn a_second_frontend_channel_does_not_disturb_who_waits() {
    let desk = Desk::new(Vec::new());
    let watch = desk.send("vai");
    desk.emit(vec![user("u1", "vai")]);
    desk.open();
    desk.emit(vec![assistant("a1", "ok"), turn_end("t1", TurnOutcome::Ok)]);
    assert_eq!(watch.wait(PATIENT), done("ok"));
    assert_eq!(desk.agent.chat.open_count(), 1);
}

#[test]
fn a_chat_reopened_after_closing_still_gives_the_reply_but_a_closed_one_is_lost() {
    let desk = Desk::new(Vec::new());
    let watch = desk.send("vai");
    desk.emit(vec![user("u1", "vai")]);
    desk.hub.close(TAB);
    *desk.agent.chat.items.lock().unwrap() = vec![user("h1", "vai")];
    desk.open();
    desk.emit(vec![assistant("a1", "ok"), turn_end("t1", TurnOutcome::Ok)]);
    assert_eq!(watch.wait(PATIENT), done("ok"));
    drop(watch);

    let watch = desk.send("ancora");
    desk.hub.close(TAB);
    assert_eq!(watch.wait(WatchLimits { reconnect: Duration::ZERO, total: LONG }), WatchEnd::Lost);
}

#[test]
fn the_end_of_the_terminal_ends_the_wait_at_once() {
    let desk = Desk::new(Vec::new());
    let watch = desk.send("vai");
    desk.hub.forget_tab(TAB);
    assert_eq!(watch.wait(PATIENT), WatchEnd::Lost);
    assert_eq!((desk.hub.watched_turns(), desk.hub.remembered_terminals()), (0, 0));
}

#[test]
fn cancelling_wakes_who_waits_and_leaves_no_watcher() {
    let desk = Desk::new(Vec::new());
    let watch = desk.send("vai");
    let cancel = watch.canceller();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(move || watch.wait(PATIENT));
        cancel.cancel();
        assert_eq!(waiting.join().unwrap(), WatchEnd::Cancelled);
    });
    assert_eq!(desk.hub.watched_turns(), 0);
    // Annullare non toglie un'attesa cominciata dopo.
    let _next = desk.send("altro");
    cancel.cancel();
    assert_eq!(desk.hub.watched_turns(), 1);
}

#[test]
fn a_refused_message_leaves_no_watcher_and_a_second_one_waits_its_turn() {
    let desk = Desk::new(Vec::new());
    *desk.agent.chat.send_error.lock().unwrap() = Some("occupato".into());
    assert!(matches!(desk.refused(), AfarError::Unavailable(reason) if reason.contains("occupato")));
    assert_eq!((desk.hub.watched_turns(), desk.hub.remembered_terminals()), (0, 0));

    *desk.agent.chat.send_error.lock().unwrap() = None;
    let _first = desk.send("uno");
    assert_eq!(desk.refused(), AfarError::Busy);
    assert_eq!(desk.agent.chat.received().len(), 1);
}

#[test]
fn nothing_is_written_while_the_agent_waits_for_an_answer() {
    let desk = Desk::new(Vec::new());
    for wait in ["permission", "question", "other"] {
        desk.hook("needs-input", Some(wait));
        assert_eq!(desk.refused(), AfarError::Dialog, "{wait}");
    }
    assert!(desk.agent.chat.received().is_empty());
    // Solo cio' che esclude un dialogo aperto sblocca: un frame della chat no.
    desk.hook("chat", None);
    assert_eq!(desk.refused(), AfarError::Dialog);
    for (event, wait) in [("finished", None), ("needs-input", Some("idle")), ("session-start", None)] {
        desk.hook("needs-input", Some("permission"));
        desk.hook(event, wait);
        drop(desk.send("ciao"));
    }
    desk.hook("needs-input", Some("permission"));
    desk.emit(vec![turn_end("t1", TurnOutcome::Interrupted)]);
    drop(desk.send("ciao"));
}

#[test]
fn an_open_permission_card_refuses_the_message_whoever_published_it() {
    let desk = Desk::new(Vec::new());
    let options = [PermissionDecision::Once, PermissionDecision::Reject];
    desk.emit(vec![permission("p1", &options, PermissionState::Open)]);
    assert_eq!(desk.refused(), AfarError::Dialog);
    desk.emit(vec![permission("p1", &options, PermissionState::Expired)]);
    drop(desk.send("ciao"));

    // Trattenuta dall'hub: si prova a scrivere mentre l'hook aspetta.
    desk.hub.set_chat_visible(TAB, true);
    let prompt = PermissionPrompt { tool: "Bash".into(), summary: "ls".into(), complete: true };
    let tried = Mutex::new(None);
    let abandoned = || {
        tried.lock().unwrap().get_or_insert_with(|| desk.refused());
        true
    };
    assert_eq!(desk.hub.ask_permission(TAB, AGENT, &prompt, LONG, &abandoned), None);
    assert_eq!(*tried.lock().unwrap(), Some(AfarError::Dialog));
}

#[test]
fn a_permission_waits_for_the_writes_already_started() {
    let gate = Arc::new(TerminalGate::default());
    let paste = gate.enter(TAB).unwrap();
    let submit = gate.writing(TAB);
    drop(paste);
    // Il permesso chiesto adesso ferma i prossimi messaggi e aspetta l'Invio di questo.
    gate.set_dialog(TAB, true);
    assert!(gate.enter(TAB).is_none());
    assert!(!gate.settle(TAB, Duration::ZERO));
    std::thread::scope(|scope| {
        let hook = scope.spawn(|| gate.settle(TAB, LONG));
        drop(submit);
        assert!(hook.join().unwrap());
    });
    gate.set_dialog(TAB, false);
    assert_eq!(gate.remembered(), 0);
}

#[test]
fn a_chat_nobody_shows_can_be_driven_and_then_shown() {
    let (hub, agent) = (ChatHub::default(), FakeIntegration::full(AGENT));
    hub.open_unattended(&agent, AGENT, ctx()).unwrap();
    hub.open_unattended(&agent, AGENT, ctx()).unwrap();
    let watch = hub.send_from_afar(TAB, "vai").unwrap_or_else(|e| panic!("{e:?}"));
    agent.chat.emit(upsert(user("u1", "vai")));
    assert!(!hub.is_at_rest(TAB));

    let frontend = Received::default();
    hub.open(&agent, AGENT, ctx(), frontend.output()).unwrap();
    assert_eq!(frontend.events(), [ChatEvent::Snapshot { items: vec![user("u1", "vai")] }]);
    agent.chat.emit(upsert(turn_end("t1", TurnOutcome::Interrupted)));
    assert!(matches!(watch.wait(PATIENT), WatchEnd::Finished(reply) if reply.outcome == TurnOutcome::Interrupted));
    assert!(hub.is_at_rest(TAB));
    assert_eq!(agent.chat.open_count(), 1);

    // Con il canale del frontend agganciato, aprirla di nuovo non glielo toglie.
    hub.open_unattended(&agent, AGENT, ctx()).unwrap();
    agent.chat.emit(upsert(notice("n1")));
    assert_eq!(frontend.events().last(), Some(&upsert(notice("n1"))));

    agent.chat.emit(ChatEvent::Closed { reason: None });
    assert!(hub.open_unattended(&agent, AGENT, ctx()).is_err(), "una chat finita la riapre l'app");
}
