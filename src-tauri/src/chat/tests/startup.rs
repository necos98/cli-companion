//! L'avvio visto dalla chat: un dialogo riconosciuto, un'attesa capita dal tempo, la
//! risposta data solo al dialogo che e' sullo schermo, e nessun messaggio scritto li' dentro.

use crate::agents::testing::{fake_dialog_screen, FakeIntegration, FAKE_CONFIRM, FAKE_GONE, FAKE_MOVE};
use crate::agents::{ChatContext, StartupContext, TerminalInput};
use crate::chat::hub::{AfarError, ChatHub, StartupAnswer};
use crate::chat::startup::{ChatStartup, StartupProbe};
use crate::ipc::NotifyPayload;
use crate::platform::Target;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TAB: &str = "tab-1";
const AGENT: &str = "fake";

/// Ricorda cio' che riceve.
#[derive(Default)]
struct Keys(Mutex<Vec<Vec<u8>>>);

impl TerminalInput for Keys {
    fn write(&self, data: &[u8]) -> Result<(), String> {
        self.0.lock().unwrap().push(data.to_vec());
        Ok(())
    }

    fn write_after(&self, _: Duration, _: Vec<u8>) {}
}

/// Una sessione appena lanciata, non ancora pronta, con l'orologio in mano al test.
struct Start {
    hub: ChatHub,
    agent: FakeIntegration,
    keys: Keys,
    launched: Instant,
}

impl Start {
    fn new() -> Self {
        let start = Self::with_chat_closed();
        start.open_chat();
        start
    }

    fn with_chat_closed() -> Self {
        let agent = FakeIntegration::full(AGENT);
        agent.chat.not_ready.store(true, Ordering::SeqCst);
        Self { hub: ChatHub::default(), agent, keys: Keys::default(), launched: Instant::now() }
    }

    fn open_chat(&self) {
        let terminal = Arc::new(Keys::default());
        let ctx = ChatContext { tab_id: TAB.into(), target: Target::Windows, transcript_path: None, terminal };
        self.hub.open(&self.agent, AGENT, ctx, Arc::new(|_| {})).unwrap();
    }

    fn becomes_ready(&self) {
        self.agent.chat.not_ready.store(false, Ordering::SeqCst);
    }

    fn with_probe<T>(&self, ms: u64, screen: &[String], run: impl FnOnce(&StartupProbe) -> T) -> T {
        let ctx = StartupContext { target: &Target::Windows, dir: "C:/work" };
        let now = self.launched + Duration::from_millis(ms);
        run(&StartupProbe { screen, dialogs: Some(&self.agent), ctx, now })
    }

    fn at(&self, ms: u64, screen: &[String]) -> ChatStartup {
        self.with_probe(ms, screen, |probe| self.hub.startup(TAB, probe))
    }

    fn answer(&self, screen: &[String], choice: &str) -> Result<StartupAnswer, String> {
        self.with_probe(0, screen, |probe| self.hub.answer_startup(TAB, probe, choice, &self.keys))
    }

    fn typed(&self) -> Vec<Vec<u8>> {
        self.keys.0.lock().unwrap().clone()
    }
}

fn text(line: &str) -> Vec<String> {
    vec![line.to_string()]
}

fn has_dialog(phase: &ChatStartup) -> bool {
    matches!(phase, ChatStartup::Waiting { dialog: Some(_) })
}

const STUCK: ChatStartup = ChatStartup::Waiting { dialog: None };

#[test]
fn a_recognised_dialog_is_reported_at_once_and_goes_away_with_the_session() {
    let start = Start::new();
    assert_eq!(start.at(0, &text("...")), ChatStartup::Starting);
    assert!(has_dialog(&start.at(400, &fake_dialog_screen("no"))));
    start.becomes_ready();
    assert_eq!(start.at(800, &fake_dialog_screen("no")), ChatStartup::Ready);
}

#[test]
fn a_still_screen_becomes_a_wait_after_a_while_and_not_before() {
    let start = Start::new();
    assert_eq!(start.at(0, &text("menu")), ChatStartup::Starting);
    assert_eq!(start.at(7_900, &text("menu")), ChatStartup::Starting);
    assert_eq!(start.at(8_000, &text("menu")), STUCK);
    assert_eq!(start.at(8_400, &text("altra voce")), STUCK, "muoversi nel dialogo non lo chiude");
    start.becomes_ready();
    assert_eq!(start.at(9_000, &text("pronto")), ChatStartup::Ready);
}

#[test]
fn a_slow_start_that_keeps_printing_is_not_a_wait() {
    let start = Start::new();
    for second in 0..19 {
        let phase = start.at(second * 1000, &text(&format!("carico {second}")));
        assert_eq!(phase, ChatStartup::Starting, "{second} s");
    }
    assert_eq!(start.at(20_000, &text("carico 20")), STUCK, "un dialogo animato");
}

#[test]
fn without_an_open_chat_time_says_nothing_but_a_dialog_is_still_seen() {
    let start = Start::with_chat_closed();
    start.at(0, &text("menu"));
    assert_eq!(start.at(60_000, &text("menu")), ChatStartup::Starting);
    assert!(has_dialog(&start.at(60_400, &fake_dialog_screen("no"))));
}

#[test]
fn a_started_session_is_never_starting_again() {
    let start = Start::new();
    start.becomes_ready();
    assert_eq!(start.at(0, &[]), ChatStartup::Ready);
    start.agent.chat.not_ready.store(true, Ordering::SeqCst);
    assert_eq!(start.at(60_000, &fake_dialog_screen("no")), ChatStartup::Ready);
    start.hub.forget_tab(TAB);
    assert!(has_dialog(&start.at(60_400, &fake_dialog_screen("no"))), "un terminale nuovo ricomincia");
}

#[test]
fn answering_moves_the_selection_first_and_confirms_only_the_requested_entry() {
    let start = Start::new();
    start.at(0, &fake_dialog_screen("no"));
    assert_eq!(start.answer(&fake_dialog_screen("no"), "yes"), Ok(StartupAnswer::Moved));
    assert_eq!(start.answer(&fake_dialog_screen("yes"), "yes"), Ok(StartupAnswer::Confirmed));
    assert_eq!(start.typed(), [FAKE_MOVE, FAKE_CONFIRM]);
    assert_eq!(start.at(400, &text("parte")), ChatStartup::Starting);
    assert_eq!(start.at(8_300, &text("parte")), ChatStartup::Starting, "il tempo riparte dalla risposta");
}

#[test]
fn nothing_is_typed_when_the_dialog_on_screen_is_not_the_offered_one() {
    let start = Start::new();
    let dialog = fake_dialog_screen("yes");
    assert!(start.answer(&dialog, "yes").is_err(), "mai mostrato nella chat");
    start.at(0, &dialog);
    assert!(start.answer(&text("altro"), "yes").is_err());
    assert!(start.answer(&dialog, "forse").is_err());
    start.becomes_ready();
    start.at(400, &dialog);
    assert!(start.answer(&dialog, "yes").is_err(), "la sessione e' cominciata");
    assert!(start.typed().is_empty());
}

#[test]
fn refusing_ends_the_session_and_a_new_launch_asks_again() {
    let start = Start::new();
    start.at(0, &fake_dialog_screen("no"));
    assert_eq!(start.answer(&fake_dialog_screen("no"), "no"), Ok(StartupAnswer::Confirmed));
    assert!(matches!(start.at(400, &text("PS>")), ChatStartup::Ended { .. }));
    assert!(matches!(start.at(60_000, &text("PS>")), ChatStartup::Ended { .. }), "non diventa un'attesa");
    assert!(matches!(start.hub.wait_to_send(TAB), Err(AfarError::Unavailable(_))));
    assert!(has_dialog(&start.at(61_000, &fake_dialog_screen("no"))));
    assert_eq!(start.at(61_400, &text("parte")), ChatStartup::Starting);
}

#[test]
fn an_exit_seen_on_screen_ends_the_session_with_its_reason() {
    let start = Start::new();
    start.at(0, &fake_dialog_screen("no"));
    assert_eq!(start.at(400, &text(FAKE_GONE)), ChatStartup::Ended { reason: "uscito".to_string() });
}

#[test]
fn a_dialog_already_accepted_is_not_offered_and_the_agent_is_asked_once() {
    let start = Start::new();
    *start.agent.chat.startup_accepted.lock().unwrap() = Some(true);
    let dialog = fake_dialog_screen("no");
    assert_eq!(start.at(0, &dialog), ChatStartup::Starting);
    assert_eq!(start.at(8_000, &dialog), STUCK, "resta il terminale");
    assert!(start.answer(&dialog, "yes").is_err());
    assert_eq!(start.agent.chat.startup_checks.load(Ordering::SeqCst), 1);
}

#[test]
fn a_waiting_start_refuses_messages_from_the_chat_and_from_afar_without_delay() {
    for screen in [fake_dialog_screen("no"), text("menu")] {
        let start = Start::new();
        start.at(0, &screen);
        assert!(matches!(start.at(8_000, &screen), ChatStartup::Waiting { .. }));
        assert_eq!(start.hub.wait_to_send(TAB), Err(AfarError::Dialog));
        assert_eq!(start.hub.send_from_afar(TAB, "ciao").err(), Some(AfarError::Dialog));
        assert!(start.hub.send(TAB, "ciao").is_err());
        assert!(start.hub.interrupt(TAB).is_err(), "un Esc risponderebbe al dialogo");
        assert!(start.agent.chat.received().is_empty());

        start.becomes_ready();
        assert_eq!(start.at(8_400, &screen), ChatStartup::Ready);
        assert_eq!(start.hub.wait_to_send(TAB), Ok(()));
        assert!(start.hub.send_from_afar(TAB, "ciao").is_ok());
        assert_eq!(start.agent.chat.received().len(), 1);
    }
}

#[test]
fn a_hook_of_the_agent_ends_the_wait_but_not_its_own_dialogs() {
    let start = Start::new();
    let hook = |event: &str, wait: Option<&str>| {
        let payload = json!({ "event": event, "agent": AGENT, "tab_id": TAB, "notification_type": wait });
        let payload: NotifyPayload = serde_json::from_value(payload).unwrap();
        start.hub.note_hook(TAB, &payload);
    };
    start.at(0, &text("menu"));
    assert_eq!(start.at(8_000, &text("menu")), STUCK);
    hook("session-start", None);
    assert_eq!(start.at(8_400, &text("menu")), ChatStartup::Starting);
    // Un permesso segnalato da un hook resta anche se l'avvio non aspetta nulla.
    hook("needs-input", Some("permission_prompt"));
    start.becomes_ready();
    assert_eq!(start.at(8_800, &text("menu")), ChatStartup::Ready);
    assert_eq!(start.hub.send_from_afar(TAB, "ciao").err(), Some(AfarError::Dialog));
}
