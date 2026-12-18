use super::*;
use crate::agents::testing::FakeIntegration;
use crate::agents::{ChatContext, TerminalInput};
use crate::chat::hub::{ChatHub, ChatOutput};
use crate::chat::limits::{MAX_SEND_BYTES, MAX_TRANSCRIPT_HINTS, MAX_TRANSCRIPT_PATH_BYTES};
use crate::platform::Target;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use PermissionDecision::{Always, Once, Reject};

const TAB: &str = "tab-1";
const AGENT: &str = "fake";

/// Raccoglie gli eventi consegnati al "frontend".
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

/// Terminale che non scrive da nessuna parte: l'hub non lo usa.
struct NoTerminal;

impl TerminalInput for NoTerminal {
    fn write(&self, _: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn write_after(&self, _: Duration, _: Vec<u8>) {}
}

fn ctx(tab: &str) -> ChatContext {
    ChatContext {
        tab_id: tab.to_string(),
        target: Target::Windows,
        transcript_path: None,
        terminal: Arc::new(NoTerminal),
    }
}

fn fake() -> FakeIntegration {
    FakeIntegration::full(AGENT)
}

fn open(hub: &ChatHub, fake: &FakeIntegration, received: &Received) -> Result<ChatFeatures, String> {
    hub.open(fake, AGENT, ctx(TAB), received.output())
}

fn snapshot(items: Vec<ChatItem>) -> ChatEvent {
    ChatEvent::Snapshot { items }
}

#[test]
fn open_sends_the_snapshot_first_then_live_updates() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    *fake.chat.items.lock().unwrap() = vec![notice("a")];
    let features = open(&hub, &fake, &received).unwrap();
    assert_eq!(
        features,
        ChatFeatures { permission_reply: true, question_reply: true, interrupt: true, types_in_terminal: true }
    );
    fake.chat.emit(upsert(assistant("m", "ciao")));
    fake.chat.emit(append("m", "!"));
    assert_eq!(received.events(), vec![snapshot(vec![notice("a")]), upsert(assistant("m", "ciao")), append("m", "!")]);
}

#[test]
fn events_are_normalized_before_they_reach_the_frontend() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    fake.chat.emit(upsert(assistant("m", "x")));
    fake.chat.emit(upsert(assistant("m", "x")));
    fake.chat.emit(append("sconosciuto", "x"));
    assert_eq!(received.events(), vec![snapshot(Vec::new()), upsert(assistant("m", "x"))]);
}

#[test]
fn reopening_the_same_tab_replaces_the_output_and_resends_the_snapshot_without_reopening_the_session() {
    let (hub, fake) = (ChatHub::default(), fake());
    let (first, second) = (Received::default(), Received::default());
    open(&hub, &fake, &first).unwrap();
    fake.chat.emit(upsert(notice("a")));
    open(&hub, &fake, &second).unwrap();
    fake.chat.emit(upsert(notice("b")));
    assert_eq!(fake.chat.open_count(), 1);
    assert_eq!(first.events().len(), 2, "il vecchio canale non riceve piu' nulla");
    assert_eq!(second.events(), vec![snapshot(vec![notice("a")]), upsert(notice("b"))]);
}

#[test]
fn opening_on_a_different_agent_closes_the_previous_session() {
    let (hub, old, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &old, &received).unwrap();
    let other = fake();
    hub.open(&other, "altro", ctx(TAB), received.output()).unwrap();
    assert_eq!(old.chat.close_count(), 1);
    assert_eq!(other.chat.open_count(), 1);
}

#[test]
fn reopening_after_the_source_closed_opens_a_new_session() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    fake.chat.emit(ChatEvent::Closed { reason: None });
    let again = Received::default();
    open(&hub, &fake, &again).unwrap();
    assert_eq!(fake.chat.open_count(), 2);
    assert_eq!(fake.chat.close_count(), 1);
    assert_eq!(again.events(), vec![snapshot(Vec::new())]);
    assert!(hub.send(TAB, "ciao").is_ok());
}

#[test]
fn send_interrupt_and_reply_reach_the_session() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    hub.send(TAB, "fai questo").unwrap();
    fake.chat.emit(upsert(permission("p", &[Once, Reject], PermissionState::Open)));
    hub.interrupt(TAB).unwrap();
    hub.reply_permission(TAB, "p", Once).unwrap();
    assert_eq!(
        fake.chat.received(),
        vec![
            ChatCommand::Send { text: "fai questo".to_string() },
            ChatCommand::Interrupt,
            ChatCommand::ReplyPermission { id: "p".to_string(), decision: Once },
        ]
    );
}

#[test]
fn unsupported_features_are_rejected() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    *fake.chat.features.lock().unwrap() =
        ChatFeatures { permission_reply: false, question_reply: false, interrupt: false, types_in_terminal: true };
    open(&hub, &fake, &received).unwrap();
    fake.chat.emit(upsert(permission("p", &[Once], PermissionState::Open)));
    assert!(hub.interrupt(TAB).unwrap_err().contains("interrompere"));
    assert!(hub.reply_permission(TAB, "p", Once).unwrap_err().contains("permessi"));
    assert!(fake.chat.received().is_empty());
}

#[test]
fn a_permission_reply_must_target_an_open_permission_with_an_offered_decision() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    fake.chat.emit(upsert(permission("aperta", &[Once, Reject], PermissionState::Open)));
    fake.chat.emit(upsert(permission("chiusa", &[Once], PermissionState::Answered { decision: Once })));
    assert!(hub.reply_permission(TAB, "sconosciuta", Once).is_err());
    assert!(hub.reply_permission(TAB, "chiusa", Once).is_err());
    assert!(hub.reply_permission(TAB, "aperta", Always).unwrap_err().contains("non prevista"));
    assert!(fake.chat.received().is_empty());
}

#[test]
fn empty_and_oversized_messages_are_rejected() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    assert!(hub.send(TAB, " \n\t ").is_err());
    assert!(hub.send(TAB, &"a".repeat(MAX_SEND_BYTES + 1)).is_err());
    assert!(fake.chat.received().is_empty());
    hub.send(TAB, &"a".repeat(MAX_SEND_BYTES)).unwrap();
    assert_eq!(fake.chat.received().len(), 1);
}

#[test]
fn session_errors_are_propagated_with_context() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    *fake.chat.send_error.lock().unwrap() = Some("pipe rotta".to_string());
    let error = hub.send(TAB, "ciao").unwrap_err();
    assert!(error.contains("invio del messaggio") && error.contains("pipe rotta"), "{error}");
}

#[test]
fn commands_on_a_tab_without_chat_fail() {
    let hub = ChatHub::default();
    assert!(hub.send(TAB, "ciao").is_err());
    assert!(hub.interrupt(TAB).is_err());
    assert!(hub.reply_permission(TAB, "p", Once).is_err());
}

#[test]
fn commands_fail_once_the_source_has_closed() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    fake.chat.emit(ChatEvent::Closed { reason: None });
    assert_eq!(received.events().last(), Some(&ChatEvent::Closed { reason: None }));
    assert!(hub.send(TAB, "ciao").unwrap_err().contains("terminata"));
    assert!(fake.chat.received().is_empty());
}

#[test]
fn close_closes_the_session_once_and_later_commands_fail() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    hub.close(TAB);
    hub.close(TAB);
    assert_eq!(fake.chat.close_count(), 1);
    assert!(hub.send(TAB, "ciao").is_err());
    assert!(hub.interrupt(TAB).is_err());
}

#[test]
fn close_tells_the_frontend_once_unless_the_source_already_closed() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    hub.close(TAB);
    hub.close(TAB);
    let closed = ChatEvent::Closed { reason: None };
    assert_eq!(received.events(), vec![snapshot(Vec::new()), closed.clone()]);

    let (other, again) = (self::fake(), Received::default());
    hub.open(&other, AGENT, ctx("tab-2"), again.output()).unwrap();
    other.chat.emit(closed.clone());
    hub.close("tab-2");
    assert_eq!(again.events(), vec![snapshot(Vec::new()), closed]);
    assert_eq!(other.chat.close_count(), 1);
}

#[test]
fn close_all_tells_every_frontend() {
    let (hub, received) = (ChatHub::default(), Received::default());
    let a = fake();
    hub.open(&a, AGENT, ctx("tab-a"), received.output()).unwrap();
    hub.close_all();
    assert_eq!(received.events().last(), Some(&ChatEvent::Closed { reason: None }));
}

#[test]
fn close_all_closes_every_session() {
    let (hub, received) = (ChatHub::default(), Received::default());
    let (a, b) = (fake(), fake());
    hub.open(&a, AGENT, ctx("tab-a"), received.output()).unwrap();
    hub.open(&b, AGENT, ctx("tab-b"), received.output()).unwrap();
    hub.close_all();
    assert_eq!((a.chat.close_count(), b.chat.close_count()), (1, 1));
    assert!(hub.send("tab-a", "ciao").is_err());
}

#[test]
fn a_failing_snapshot_closes_the_session_and_leaves_no_chat() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    *fake.chat.snapshot_error.lock().unwrap() = Some("illeggibile".to_string());
    let error = open(&hub, &fake, &received).unwrap_err();
    assert!(error.contains("illeggibile"), "{error}");
    assert_eq!(fake.chat.close_count(), 1);
    assert!(received.events().is_empty());
    assert!(hub.send(TAB, "ciao").is_err());
}

#[test]
fn a_frame_reaches_the_open_session_of_the_tab() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    hub.frame(TAB, AGENT, &json!({"n": 1}));
    hub.frame(TAB, AGENT, &json!({"n": 2}));
    assert_eq!(fake.chat.received_frames(), vec![json!({"n": 1}), json!({"n": 2})]);
}

#[test]
fn a_frame_without_a_matching_open_chat_is_dropped() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    hub.frame(TAB, AGENT, &json!({"n": 0}));
    open(&hub, &fake, &received).unwrap();
    hub.frame("tab-2", AGENT, &json!({"n": 1}));
    hub.frame(TAB, "altro", &json!({"n": 2}));
    assert!(fake.chat.received_frames().is_empty());
    fake.chat.emit(ChatEvent::Closed { reason: None });
    hub.frame(TAB, AGENT, &json!({"n": 3}));
    hub.close(TAB);
    hub.frame(TAB, AGENT, &json!({"n": 4}));
    assert!(fake.chat.received_frames().is_empty());
}

#[test]
fn a_transcript_reaches_the_open_session_of_the_tab() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    hub.transcript(TAB, AGENT, "/t/a.jsonl");
    hub.transcript(TAB, AGENT, "/t/b.jsonl");
    assert_eq!(fake.chat.received_transcripts(), vec!["/t/a.jsonl".to_string(), "/t/b.jsonl".to_string()]);
}

#[test]
fn a_transcript_without_a_matching_open_chat_is_dropped() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    hub.transcript(TAB, AGENT, "/t/0.jsonl");
    open(&hub, &fake, &received).unwrap();
    hub.transcript("tab-2", AGENT, "/t/1.jsonl");
    hub.transcript(TAB, "altro", "/t/2.jsonl");
    assert!(fake.chat.received_transcripts().is_empty());
    fake.chat.emit(ChatEvent::Closed { reason: None });
    hub.transcript(TAB, AGENT, "/t/3.jsonl");
    hub.close(TAB);
    hub.transcript(TAB, AGENT, "/t/4.jsonl");
    assert!(fake.chat.received_transcripts().is_empty());
}

#[test]
fn the_transcript_hint_is_per_tab_and_agent_and_the_newest_wins() {
    let hub = ChatHub::default();
    assert_eq!(hub.transcript_hint(TAB, AGENT), None);
    hub.remember_transcript(TAB, AGENT, "/t/old.jsonl");
    hub.remember_transcript("tab-2", AGENT, "/t/other.jsonl");
    assert_eq!(hub.transcript_hint(TAB, AGENT).as_deref(), Some("/t/old.jsonl"));
    assert_eq!(hub.transcript_hint(TAB, "altro"), None);
    hub.remember_transcript(TAB, AGENT, "/t/new.jsonl");
    assert_eq!(hub.transcript_hint(TAB, AGENT).as_deref(), Some("/t/new.jsonl"));
    assert_eq!(hub.transcript_hint("tab-2", AGENT).as_deref(), Some("/t/other.jsonl"));
    hub.remember_transcript(TAB, "altro", "/t/altro.jsonl");
    assert_eq!(hub.transcript_hint(TAB, AGENT), None);
    assert_eq!(hub.transcript_hint(TAB, "altro").as_deref(), Some("/t/altro.jsonl"));
}

#[test]
fn empty_and_oversized_transcript_paths_are_not_remembered() {
    let hub = ChatHub::default();
    hub.remember_transcript(TAB, AGENT, "/t/a.jsonl");
    hub.remember_transcript(TAB, AGENT, "");
    hub.remember_transcript(TAB, AGENT, &"x".repeat(MAX_TRANSCRIPT_PATH_BYTES + 1));
    assert_eq!(hub.transcript_hint(TAB, AGENT).as_deref(), Some("/t/a.jsonl"));
}

#[test]
fn the_transcript_hints_are_bounded() {
    let hub = ChatHub::default();
    for i in 0..MAX_TRANSCRIPT_HINTS {
        hub.remember_transcript(&format!("t{i}"), AGENT, "/t/a.jsonl");
    }
    // Un tab gia' noto si aggiorna senza svuotare nulla.
    hub.remember_transcript("t0", AGENT, "/t/b.jsonl");
    assert_eq!(hub.transcript_hint("t1", AGENT).as_deref(), Some("/t/a.jsonl"));
    // Uno nuovo a memoria piena la svuota e riparte da se'.
    hub.remember_transcript("nuovo", AGENT, "/t/c.jsonl");
    assert_eq!(hub.transcript_hint("t1", AGENT), None);
    assert_eq!(hub.transcript_hint("nuovo", AGENT).as_deref(), Some("/t/c.jsonl"));
}

#[test]
fn the_hint_survives_a_chat_close_but_not_the_end_of_the_terminal() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    hub.remember_transcript(TAB, AGENT, "/t/a.jsonl");
    open(&hub, &fake, &received).unwrap();
    hub.close(TAB);
    assert_eq!(hub.transcript_hint(TAB, AGENT).as_deref(), Some("/t/a.jsonl"));
    open(&hub, &fake, &received).unwrap();
    hub.forget_tab(TAB);
    assert_eq!(fake.chat.close_count(), 2);
    assert_eq!(hub.transcript_hint(TAB, AGENT), None);
    hub.frame(TAB, AGENT, &json!({"n": 1}));
    assert!(fake.chat.received_frames().is_empty());
}

#[test]
fn the_context_of_the_open_carries_the_transcript_to_the_session() {
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    let ctx = ChatContext { transcript_path: Some("/t/a.jsonl".to_string()), ..ctx(TAB) };
    hub.open(&fake, AGENT, ctx, received.output()).unwrap();
    assert_eq!(fake.chat.opened_transcript().as_deref(), Some("/t/a.jsonl"));
}

// fase 4a: chat — messaggi con allegati e controlli del composer.

fn attachment_line(name: &str) -> crate::chat::outgoing::OutgoingAttachment {
    crate::chat::outgoing::OutgoingAttachment {
        name: name.to_string(),
        mime: "image/png".to_string(),
        host_path: std::path::PathBuf::from(name),
        line: format!("/data/{name} — {name} (image/png, 1 bytes)"),
    }
}

#[test]
fn attachments_reach_a_session_without_native_images_as_paths_in_the_text() {
    use crate::chat::outgoing::{OutgoingMessage, ATTACHMENTS_HEADER};
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    let only_attachments = OutgoingMessage { text: "  ".to_string(), attachments: vec![attachment_line("a.png")] };
    hub.send_message(TAB, only_attachments).unwrap();
    let with_text = OutgoingMessage { text: "guarda".to_string(), attachments: vec![attachment_line("b.png")] };
    hub.send_message(TAB, with_text).unwrap();
    assert_eq!(
        fake.chat.received(),
        vec![
            ChatCommand::Send { text: format!("{ATTACHMENTS_HEADER}\n- /data/a.png — a.png (image/png, 1 bytes)") },
            ChatCommand::Send {
                text: format!("guarda\n\n{ATTACHMENTS_HEADER}\n- /data/b.png — b.png (image/png, 1 bytes)")
            },
        ]
    );
    // Ne' testo ne' allegati: niente da inviare.
    assert!(hub.send_message(TAB, OutgoingMessage::default()).unwrap_err().contains("vuoto"));
}

#[test]
fn composer_controls_are_unsupported_unless_the_session_implements_them() {
    use crate::agents::{Effort, PermissionMode, CONTROL_UNSUPPORTED};
    let (hub, fake, received) = (ChatHub::default(), fake(), Received::default());
    open(&hub, &fake, &received).unwrap();
    assert!(hub.set_model(TAB, "m").unwrap_err().contains(CONTROL_UNSUPPORTED));
    assert!(hub.set_effort(TAB, Effort::High).unwrap_err().contains(CONTROL_UNSUPPORTED));
    assert!(hub.set_mode(TAB, PermissionMode::Plan).unwrap_err().contains(CONTROL_UNSUPPORTED));
    assert_eq!(hub.agent_of(TAB).as_deref(), Some(AGENT));
    assert_eq!(hub.agent_of("altro"), None);
    assert!(fake.chat.received().is_empty());
}
