//! Richieste di permesso degli hook trattenute dall'hub come card.

use super::*;
use crate::agents::testing::FakeIntegration;
use crate::agents::{ChatContext, PermissionVerdict, TerminalInput};
use crate::chat::hub::{ChatHub, ChatOutput};
use crate::chat::limits::MAX_PENDING_PERMISSIONS;
use crate::chat::permissions::{PermissionDesk, PermissionPrompt, PERMISSION_WAIT};
use crate::platform::Target;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use PermissionDecision::{Always, Once, Reject};

const TAB: &str = "tab-1";
const AGENT: &str = "fake";
/// Attesa delle prove che non devono scadere da sole.
const LONG: Duration = Duration::from_secs(30);
/// Tetto di ogni attesa di un effetto in un altro thread.
const DEADLINE: Duration = Duration::from_secs(10);

#[derive(Clone, Default)]
struct Received(Arc<Mutex<Vec<ChatEvent>>>);

impl Received {
    fn output(&self) -> ChatOutput {
        let events = Arc::clone(&self.0);
        Arc::new(move |event| events.lock().unwrap().push(event))
    }

    /// Lo stato dell'ultima card di permesso arrivata al frontend.
    fn card(&self) -> Option<(String, PermissionState)> {
        self.0.lock().unwrap().iter().rev().find_map(|event| match event {
            ChatEvent::Upsert { item: ChatItem::Permission { id, state, .. } } => Some((id.clone(), *state)),
            _ => None,
        })
    }

    fn cards(&self) -> Vec<ChatItem> {
        let events = self.0.lock().unwrap();
        events
            .iter()
            .filter_map(|event| match event {
                ChatEvent::Upsert { item: item @ ChatItem::Permission { .. } } => Some(item.clone()),
                _ => None,
            })
            .collect()
    }

    /// Aspetta (con un tetto) che la card sia aperta e ne ritorna l'id.
    fn open_card(&self) -> String {
        let deadline = Instant::now() + DEADLINE;
        loop {
            if let Some((id, PermissionState::Open)) = self.card() {
                return id;
            }
            assert!(Instant::now() < deadline, "la card non e' comparsa");
            std::thread::yield_now();
        }
    }
}

struct NoTerminal;

impl TerminalInput for NoTerminal {
    fn write(&self, _: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn write_after(&self, _: Duration, _: Vec<u8>) {}
}

fn ctx() -> ChatContext {
    ChatContext {
        tab_id: TAB.to_string(),
        target: Target::Windows,
        transcript_path: None,
        terminal: Arc::new(NoTerminal),
    }
}

fn prompt() -> PermissionPrompt {
    PermissionPrompt { tool: "Bash".to_string(), summary: "rm -rf build".to_string() }
}

/// Hub con la chat del tab aperta e in vista.
fn visible_chat() -> (Arc<ChatHub>, FakeIntegration, Received) {
    let (hub, fake, received) = (Arc::new(ChatHub::default()), FakeIntegration::full(AGENT), Received::default());
    hub.open(&fake, AGENT, ctx(), received.output()).unwrap();
    hub.set_chat_visible(TAB, true);
    (hub, fake, received)
}

/// La richiesta di un hook, da un altro thread come quello della connessione.
fn ask(hub: &Arc<ChatHub>, timeout: Duration) -> JoinHandle<Option<PermissionVerdict>> {
    ask_until(hub, timeout, Arc::default())
}

/// Come `ask`, con l'hook che smette di aspettare quando `gone` diventa vero.
fn ask_until(hub: &Arc<ChatHub>, timeout: Duration, gone: Arc<Mutex<bool>>) -> JoinHandle<Option<PermissionVerdict>> {
    let hub = Arc::clone(hub);
    std::thread::spawn(move || hub.ask_permission(TAB, AGENT, &prompt(), timeout, &|| *gone.lock().unwrap()))
}

#[test]
fn the_card_is_released_before_the_hook_client_gives_up() {
    assert!(PERMISSION_WAIT < crate::ipc::PERMISSION_REPLY_TIMEOUT);
    assert!(PERMISSION_WAIT > Duration::from_secs(60), "c'e' il tempo di leggere e rispondere");
}

#[test]
fn a_click_on_the_card_answers_the_hook() {
    let cases = [
        (Once, PermissionVerdict::Allow),
        (
            Reject,
            PermissionVerdict::Deny { message: "The user denied this permission from the cli-companion chat.".into() },
        ),
    ];
    for (decision, verdict) in cases {
        let (hub, fake, received) = visible_chat();
        let hook = ask(&hub, LONG);
        let id = received.open_card();
        hub.reply_permission(TAB, &id, decision).unwrap();
        assert_eq!(hook.join().unwrap(), Some(verdict));
        assert_eq!(received.card(), Some((id, PermissionState::Answered { decision })));
        // La risposta va all'hook, mai alla sessione dell'agente.
        assert!(fake.chat.received().is_empty());
    }
}

#[test]
fn the_card_shows_the_tool_and_offers_only_allow_and_deny() {
    let (hub, _fake, received) = visible_chat();
    let hook = ask(&hub, LONG);
    let id = received.open_card();
    let expected = ChatItem::Permission {
        id: id.clone(),
        tool: "Bash".to_string(),
        summary: "rm -rf build".to_string(),
        resources: Vec::new(),
        options: vec![Once, Reject],
        state: PermissionState::Open,
    };
    assert_eq!(received.cards(), vec![expected]);
    // "Consenti sempre" non e' offerto.
    assert!(hub.reply_permission(TAB, &id, Always).unwrap_err().contains("non prevista"));
    hub.reply_permission(TAB, &id, Once).unwrap();
    hook.join().unwrap();
    // Una seconda risposta trova la richiesta chiusa.
    assert!(hub.reply_permission(TAB, &id, Once).is_err());
}

#[test]
fn without_the_chat_in_view_the_hook_is_released_at_once() {
    let fake = FakeIntegration::full(AGENT);
    // Chat chiusa (mai aperta), anche se la vista e' Chat.
    let hub = ChatHub::default();
    hub.set_chat_visible(TAB, true);
    let started = Instant::now();
    assert_eq!(hub.ask_permission(TAB, AGENT, &prompt(), LONG, &|| false), None);
    // Chat aperta ma in vista Terminale.
    let received = Received::default();
    hub.open(&fake, AGENT, ctx(), received.output()).unwrap();
    hub.set_chat_visible(TAB, false);
    assert_eq!(hub.ask_permission(TAB, AGENT, &prompt(), LONG, &|| false), None);
    // Chat in vista ma di un altro agente.
    hub.set_chat_visible(TAB, true);
    assert_eq!(hub.ask_permission(TAB, "altro", &prompt(), LONG, &|| false), None);
    assert!(started.elapsed() < DEADLINE);
    assert!(received.cards().is_empty());
}

#[test]
fn an_agent_that_cannot_answer_from_the_chat_is_released_at_once() {
    let (hub, fake, received) = (ChatHub::default(), FakeIntegration::full(AGENT), Received::default());
    *fake.chat.features.lock().unwrap() = ChatFeatures { permission_reply: false, interrupt: true };
    hub.open(&fake, AGENT, ctx(), received.output()).unwrap();
    hub.set_chat_visible(TAB, true);
    assert_eq!(hub.ask_permission(TAB, AGENT, &prompt(), LONG, &|| false), None);
    assert!(received.cards().is_empty());
}

#[test]
fn switching_to_the_terminal_releases_the_waiting_card() {
    let (hub, _fake, received) = visible_chat();
    let hook = ask(&hub, LONG);
    let id = received.open_card();
    hub.set_chat_visible(TAB, false);
    assert_eq!(hook.join().unwrap(), None);
    assert_eq!(received.card(), Some((id.clone(), PermissionState::InTerminal)));
    assert!(hub.reply_permission(TAB, &id, Once).is_err());
    // Tornando alla chat la vecchia richiesta non riparte: e' nel terminale.
    hub.set_chat_visible(TAB, true);
    assert_eq!(received.card(), Some((id, PermissionState::InTerminal)));
}

#[test]
fn an_unanswered_card_is_released_when_the_time_is_up() {
    let (hub, _fake, received) = visible_chat();
    let verdict = hub.ask_permission(TAB, AGENT, &prompt(), Duration::from_millis(50), &|| false);
    assert_eq!(verdict, None);
    let (_, state) = received.card().unwrap();
    assert_eq!(state, PermissionState::InTerminal);
}

#[test]
fn a_hook_that_stops_waiting_expires_its_card() {
    let (hub, _fake, received) = visible_chat();
    let gone = Arc::new(Mutex::new(false));
    let hook = ask_until(&hub, LONG, Arc::clone(&gone));
    let id = received.open_card();
    *gone.lock().unwrap() = true;
    assert_eq!(hook.join().unwrap(), None);
    assert_eq!(received.card(), Some((id, PermissionState::Expired)));
}

#[test]
fn closing_the_chat_or_the_tab_releases_the_hook() {
    let (hub, _fake, received) = visible_chat();
    let hook = ask(&hub, LONG);
    received.open_card();
    hub.close(TAB);
    assert_eq!(hook.join().unwrap(), None);
    // Il terminale del tab finisce: la vista si dimentica.
    let (hub, fake, received) = visible_chat();
    let hook = ask(&hub, LONG);
    received.open_card();
    hub.forget_tab(TAB);
    assert_eq!(hook.join().unwrap(), None);
    hub.open(&fake, AGENT, ctx(), Received::default().output()).unwrap();
    assert_eq!(hub.ask_permission(TAB, AGENT, &prompt(), LONG, &|| false), None, "vista Terminale di default");
}

#[test]
fn the_source_closing_releases_the_hook() {
    let (hub, fake, received) = visible_chat();
    let hook = ask(&hub, LONG);
    received.open_card();
    fake.chat.emit(ChatEvent::Closed { reason: None });
    assert_eq!(hook.join().unwrap(), None);
}

#[test]
fn close_all_releases_every_hook() {
    let (hub, _fake, received) = visible_chat();
    let hook = ask(&hub, LONG);
    received.open_card();
    hub.close_all();
    assert_eq!(hook.join().unwrap(), None);
}

#[test]
fn the_desk_holds_a_bounded_number_of_requests() {
    let desk = PermissionDesk::default();
    desk.set_chat_visible(TAB, true);
    let pending: Vec<_> = (0..MAX_PENDING_PERMISSIONS).map(|_| desk.enqueue(TAB).expect("c'e' posto")).collect();
    assert!(desk.enqueue(TAB).is_none());
    // Gli id sono tutti diversi.
    let ids: std::collections::HashSet<_> = pending.iter().map(|p| p.id.clone()).collect();
    assert_eq!(ids.len(), MAX_PENDING_PERMISSIONS);
    // Finita un'attesa, il posto si libera.
    let first = pending.into_iter().next().unwrap();
    assert_eq!(desk.wait(first, Duration::ZERO, &|| false), None);
    assert!(desk.enqueue(TAB).is_some());
}

#[test]
fn an_answer_reaches_only_the_request_of_its_tab() {
    let desk = PermissionDesk::default();
    desk.set_chat_visible(TAB, true);
    assert!(desk.enqueue("altro").is_none(), "tab non in vista");
    let pending = desk.enqueue(TAB).unwrap();
    let id = pending.id.clone();
    assert!(!desk.answer("altro", &id, PermissionVerdict::Allow));
    assert!(!desk.answer(TAB, "permission:hook:999", PermissionVerdict::Allow));
    assert!(desk.answer(TAB, &id, PermissionVerdict::Allow));
    assert!(!desk.answer(TAB, &id, PermissionVerdict::Allow), "una sola risposta");
    // La risposta arrivata prima dell'attesa vale.
    assert_eq!(desk.wait(pending, Duration::ZERO, &|| true), Some(PermissionVerdict::Allow));
}
