//! Richieste di permesso degli hook trattenute dall'hub come card.

use super::*;
use crate::agents::testing::FakeIntegration;
use crate::agents::{ChatContext, PermissionVerdict, TerminalInput};
use crate::chat::held::HeldDesk;
use crate::chat::hub::{ChatHub, ChatOutput};
use crate::chat::limits::MAX_HELD_REQUESTS;
use crate::chat::permissions::{PermissionPrompt, PERMISSION_WAIT};
use crate::chat::remote::{HeldOutcome, HeldPermission, RemoteApprover, RemoteDecision};
use crate::platform::Target;
use std::sync::atomic::{AtomicBool, Ordering};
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
    PermissionPrompt { tool: "Bash".to_string(), summary: "rm -rf build".to_string(), complete: true }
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
    *fake.chat.features.lock().unwrap() =
        ChatFeatures { permission_reply: false, question_reply: false, interrupt: true, types_in_terminal: true };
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
    let desk = HeldDesk::default();
    desk.set_chat_visible(TAB, true);
    let pending: Vec<_> = (0..MAX_HELD_REQUESTS).map(|_| desk.enqueue(TAB).expect("c'e' posto")).collect();
    assert!(desk.enqueue(TAB).is_none());
    // Gli id sono tutti diversi.
    let ids: std::collections::HashSet<_> = pending.iter().map(|p| p.id.clone()).collect();
    assert_eq!(ids.len(), MAX_HELD_REQUESTS);
    // Finita un'attesa, il posto si libera.
    let first = pending.into_iter().next().unwrap();
    assert_eq!(desk.wait(first, Duration::ZERO, &|| false), None);
    assert!(desk.enqueue(TAB).is_some());
}

#[test]
fn an_answer_reaches_only_the_request_of_its_tab() {
    let desk = HeldDesk::default();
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

/// Un hook che sa ricevere la decisione dell'app.
struct ApplyingHooks;

impl crate::agents::HookEvents for ApplyingHooks {
    fn normalize(&self, _: crate::agents::HookEventKind, _: &str) -> crate::agents::HookEvent {
        crate::agents::HookEvent::default()
    }

    fn stop_block_output(&self, reason: &str) -> String {
        reason.to_string()
    }

    fn permission_output(&self, _: &PermissionVerdict) -> Option<String> {
        Some("decisione".to_string())
    }
}

#[test]
fn only_a_hook_that_can_receive_the_decision_holds_the_request() {
    use crate::chat::commands::hook_applies_decisions;
    assert!(hook_applies_decisions(Some(&ApplyingHooks)));
    // Un hook che non applica la decisione (base del contratto) o un agente senza hook non trattiene nulla.
    assert!(!hook_applies_decisions(Some(&FakeIntegration::full(AGENT))));
    assert!(!hook_applies_decisions(None));
}

/// Chi decide da lontano, finto: segna le richieste annunciate e i loro esiti.
#[derive(Default)]
struct FakeRemote {
    away: AtomicBool,
    held: Mutex<Vec<HeldPermission>>,
    settled: Mutex<Vec<(String, HeldOutcome)>>,
}

impl RemoteApprover for FakeRemote {
    fn available(&self) -> bool {
        !self.away.load(Ordering::SeqCst)
    }

    fn held(&self, request: &HeldPermission) {
        self.held.lock().unwrap().push(request.clone());
    }

    fn settled(&self, id: &str, outcome: HeldOutcome) {
        self.settled.lock().unwrap().push((id.to_string(), outcome));
    }
}

impl FakeRemote {
    /// Aspetta che una richiesta gli arrivi.
    fn request(&self) -> HeldPermission {
        let started = Instant::now();
        loop {
            if let Some(request) = self.held.lock().unwrap().last() {
                return request.clone();
            }
            assert!(started.elapsed() < DEADLINE, "nessuna richiesta annunciata");
            std::thread::yield_now();
        }
    }

    fn outcomes(&self) -> Vec<HeldOutcome> {
        self.settled.lock().unwrap().iter().map(|(_, outcome)| *outcome).collect()
    }
}

/// Hub senza chat aperte, con la finestra non in primo piano e qualcuno che decide da lontano.
fn away_from_the_pc() -> (Arc<ChatHub>, Arc<FakeRemote>) {
    let (hub, remote) = (Arc::new(ChatHub::default()), Arc::new(FakeRemote::default()));
    hub.set_remote_approver(remote.clone());
    hub.set_foreground(false);
    (hub, remote)
}

#[test]
fn a_remote_decision_answers_the_hook_without_an_open_chat() {
    let cases = [
        (RemoteDecision::AllowOnce, PermissionVerdict::Allow, HeldOutcome::Allowed),
        (
            RemoteDecision::Deny,
            PermissionVerdict::Deny {
                message: "The user denied this permission remotely, away from the computer.".into(),
            },
            HeldOutcome::Denied,
        ),
    ];
    for (decision, verdict, outcome) in cases {
        let (hub, remote) = away_from_the_pc();
        let hook = ask(&hub, LONG);
        let request = remote.request();
        assert_eq!((request.tab_id.as_str(), request.agent_id.as_str()), (TAB, AGENT));
        assert_eq!((request.prompt.clone(), request.expires_in), (prompt(), LONG));
        assert!(!hub.decide_remotely("altro", &request.id, decision), "il tab deve essere quello");
        assert!(hub.decide_remotely(TAB, &request.id, decision));
        assert!(!hub.decide_remotely(TAB, &request.id, decision), "una sola risposta");
        assert_eq!(hook.join().unwrap(), Some(verdict));
        assert_eq!(remote.outcomes(), vec![outcome]);
    }
}

#[test]
fn the_window_coming_back_releases_only_the_requests_without_a_card() {
    let (hub, remote) = away_from_the_pc();
    let (fake, received) = (FakeIntegration::full(AGENT), Received::default());
    let unseen = ask(&hub, LONG);
    let request = remote.request();
    hub.open(&fake, AGENT, ctx(), received.output()).unwrap();
    hub.set_chat_visible(TAB, true);
    let carded = ask(&hub, LONG);
    let card = received.open_card();
    hub.set_foreground(true);
    assert_eq!(unseen.join().unwrap(), None, "il terminale mostra il suo dialogo");
    assert_eq!(remote.outcomes(), vec![HeldOutcome::InTerminal]);
    assert!(!hub.decide_remotely(TAB, &request.id, RemoteDecision::AllowOnce), "ormai la decide il terminale");
    // La card resta rispondibile.
    hub.reply_permission(TAB, &card, Once).unwrap();
    assert_eq!(carded.join().unwrap(), Some(PermissionVerdict::Allow));
    assert_eq!(remote.outcomes(), vec![HeldOutcome::InTerminal, HeldOutcome::Allowed]);
}

#[test]
fn nothing_is_held_for_the_remote_with_the_window_in_the_foreground_or_nobody_available() {
    let remote = Arc::new(FakeRemote::default());
    // Di fabbrica la finestra si considera davanti.
    let hub = ChatHub::default();
    hub.set_remote_approver(remote.clone());
    assert_eq!(hub.ask_permission(TAB, AGENT, &prompt(), LONG, &|| false), None);
    // Nessuno puo' decidere da lontano: come oggi.
    hub.set_foreground(false);
    remote.away.store(true, Ordering::SeqCst);
    assert_eq!(hub.ask_permission(TAB, AGENT, &prompt(), LONG, &|| false), None);
    // Nessuno si e' mai registrato.
    let alone = ChatHub::default();
    alone.set_foreground(false);
    assert_eq!(alone.ask_permission(TAB, AGENT, &prompt(), LONG, &|| false), None);
    assert!(remote.held.lock().unwrap().is_empty());
}

#[test]
fn the_card_and_the_remote_share_one_request_and_the_first_answer_wins() {
    // Decide chi e' lontano: la card lo mostra.
    let (hub, _fake, received) = visible_chat();
    let remote = Arc::new(FakeRemote::default());
    hub.set_remote_approver(remote.clone());
    let hook = ask(&hub, LONG);
    let id = received.open_card();
    assert_eq!(remote.request().id, id);
    assert!(hub.decide_remotely(TAB, &id, RemoteDecision::Deny));
    assert!(matches!(hook.join().unwrap(), Some(PermissionVerdict::Deny { .. })));
    assert_eq!(received.card(), Some((id.clone(), PermissionState::Answered { decision: Reject })));
    assert!(hub.reply_permission(TAB, &id, Once).is_err());
    // Decide la card: chi e' lontano lo viene a sapere e non puo' piu' rispondere.
    let hook = ask(&hub, LONG);
    let id = received.open_card();
    hub.reply_permission(TAB, &id, Once).unwrap();
    assert_eq!(hook.join().unwrap(), Some(PermissionVerdict::Allow));
    assert!(!hub.decide_remotely(TAB, &id, RemoteDecision::Deny));
    assert_eq!(remote.outcomes(), vec![HeldOutcome::Denied, HeldOutcome::Allowed]);
}

#[test]
fn an_unanswered_remote_request_never_becomes_a_consent() {
    let (hub, remote) = away_from_the_pc();
    assert_eq!(hub.ask_permission(TAB, AGENT, &prompt(), Duration::ZERO, &|| false), None);
    assert_eq!(hub.ask_permission(TAB, AGENT, &prompt(), LONG, &|| true), None);
    assert_eq!(remote.outcomes(), vec![HeldOutcome::TimedOut, HeldOutcome::Abandoned]);
}

#[test]
fn a_remote_request_survives_the_chat_but_not_its_tab_nor_its_approver() {
    let (hub, remote) = away_from_the_pc();
    let hook = ask(&hub, LONG);
    let request = remote.request();
    // Non e' una card: chiudere la chat o scegliere il terminale non la tocca.
    hub.close(TAB);
    hub.set_chat_visible(TAB, false);
    assert!(hub.decide_remotely(TAB, &request.id, RemoteDecision::AllowOnce));
    assert_eq!(hook.join().unwrap(), Some(PermissionVerdict::Allow));

    let leave: [fn(&ChatHub); 2] = [|hub| hub.forget_tab(TAB), |hub| hub.remote_approver_left()];
    for leave in leave {
        let (hub, remote) = away_from_the_pc();
        let hook = ask(&hub, LONG);
        remote.request();
        leave(&hub);
        assert_eq!(hook.join().unwrap(), None);
        assert_eq!(remote.outcomes(), vec![HeldOutcome::InTerminal]);
    }
}
