//! I permessi decisi da Telegram, con l'hub vero della chat: chi risponde prima, come
//! finisce una richiesta e quando si torna al terminale.

use super::listening::Listening;
use super::*;
use crate::agents::PermissionVerdict;
use crate::board::WorkerActivity;
use crate::chat::{HeldOutcome, HeldPermission, PermissionPrompt, RemoteApprover};
use crate::telegram::actions::log::{ActionKind, ActionLog, ActionOutcome};
use crate::telegram::actions::BUTTON_GONE;
use crate::telegram::updates::ButtonTap;
use std::thread::JoinHandle;

const TAB: &str = "tab-1";
const LONG: Duration = Duration::from_secs(60);
/// L'id che Telegram da' al messaggio con la richiesta.
const MESSAGE_ID: i64 = 31;

/// Come `app::Approver`, sul collegamento senza servizio.
struct Approver(Arc<Listening>);

impl RemoteApprover for Approver {
    fn available(&self) -> bool {
        self.0.link.permissions_available()
    }

    fn held(&self, request: &HeldPermission) {
        self.0.link.actions.permission_held(USER_ID, request);
    }

    fn settled(&self, id: &str, outcome: HeldOutcome) {
        self.0.link.actions.permission_settled(id, outcome);
    }
}

/// Un collegamento online con i permessi da Telegram accesi e la finestra non in primo piano.
fn away(bench: &Bench) -> Arc<Listening> {
    bench.link_owner();
    let listening = Arc::new(Listening::new(bench));
    listening.link.settings.set_remote_permissions(true).unwrap();
    listening.receiver();
    bench.app.hub.set_remote_approver(Arc::new(Approver(listening.clone())));
    bench.app.hub.set_foreground(false);
    listening
}

fn prompt() -> PermissionPrompt {
    PermissionPrompt { tool: "Bash".into(), summary: "rm -rf build".into(), complete: true }
}

/// La richiesta di un hook, dal thread della sua connessione.
fn ask(bench: &Bench, timeout: Duration) -> JoinHandle<Option<PermissionVerdict>> {
    let app = bench.app.clone();
    std::thread::spawn(move || app.hub.ask_permission(TAB, "fake", &prompt(), timeout, &|| false))
}

fn plain(outgoing: &Outgoing) -> String {
    outgoing.message.parts().remove(0).plain
}

/// La richiesta arrivata su Telegram: il messaggio e i riferimenti dei suoi pulsanti.
fn receive_request(listening: &Listening) -> (Outgoing, Vec<String>) {
    let request = listening.outbox.next().unwrap();
    listening.link.actions.delivered(request.receipt.as_ref().unwrap(), Some(MESSAGE_ID));
    let rows = request.keyboard.clone().unwrap().rows;
    (request, rows.concat().into_iter().map(|button| button.data).collect())
}

/// L'utente collegato tocca il pulsante: cosa legge subito.
fn tap(listening: &Listening, data: &str) -> Option<&'static str> {
    let tap =
        ButtonTap { id: "tap-1".into(), chat_id: USER_ID, user_id: USER_ID, message_id: MESSAGE_ID, data: data.into() };
    listening.link.tapped(&tap).expect("e' l'account collegato")
}

#[test]
fn a_permission_is_allowed_once_or_denied_from_telegram() {
    for (index, kind, outcome) in
        [(0, ActionKind::AllowPermission, "✅ Consentito una volta."), (1, ActionKind::DenyPermission, "⛔ Negato.")]
    {
        let bench = Bench::new(&format!("permission-{index}"));
        let listening = away(&bench);
        let hook = ask(&bench, LONG);
        let (request, refs) = receive_request(&listening);
        assert!(plain(&request).contains("Workspace di tab-1") && plain(&request).contains("Comando: rm -rf build"));
        assert_eq!(refs.len(), 2);
        assert_eq!(tap(&listening, &refs[index]), None);

        let verdict = hook.join().unwrap().unwrap();
        assert_eq!(verdict == PermissionVerdict::Allow, index == 0);
        let edited = listening.outbox.next().unwrap();
        assert_eq!((edited.replaces, edited.keyboard.is_none()), (Some(MESSAGE_ID), true));
        assert!(plain(&edited).ends_with(outcome), "{}", plain(&edited));
        for data in &refs {
            assert_eq!(tap(&listening, data), Some(BUTTON_GONE), "un altro tocco non fa nulla");
        }
        let log = ActionLog::load(bench.dir.path().to_path_buf()).entries();
        assert_eq!((log.len(), log[0].action, log[0].outcome), (1, kind, ActionOutcome::Done));
    }
}

#[test]
fn coming_back_to_the_pc_moves_the_request_to_the_terminal() {
    let bench = Bench::new("permission-back");
    let listening = away(&bench);
    let hook = ask(&bench, LONG);
    let (_, refs) = receive_request(&listening);
    bench.app.hub.set_foreground(true);
    assert_eq!(hook.join().unwrap(), None);
    let edited = listening.outbox.next().unwrap();
    assert!(plain(&edited).contains("passata al terminale") && edited.replaces == Some(MESSAGE_ID));
    assert_eq!(tap(&listening, &refs[0]), Some(BUTTON_GONE));
}

#[test]
fn an_expired_request_says_so_and_allows_nothing() {
    let bench = Bench::new("permission-expired");
    let listening = away(&bench);
    let hook = ask(&bench, Duration::ZERO);
    assert_eq!(hook.join().unwrap(), None);
    // La consegna puo' confermarsi anche dopo la scadenza: l'esito arriva lo stesso.
    listening.link.actions.permission_held(USER_ID, &held("tardi"));
    let (_, refs) = receive_request(&listening);
    listening.link.actions.permission_settled("tardi", HeldOutcome::TimedOut);
    let edited = listening.outbox.next().unwrap();
    assert!(plain(&edited).contains("Tempo scaduto") && plain(&edited).contains("dal PC"));
    assert_eq!(tap(&listening, &refs[0]), Some(BUTTON_GONE));
}

fn held(id: &str) -> HeldPermission {
    HeldPermission { id: id.into(), tab_id: TAB.into(), agent_id: "fake".into(), prompt: prompt(), expires_in: LONG }
}

#[test]
fn the_outcome_waits_for_the_delivery_and_a_message_never_sent_is_withdrawn() {
    let bench = Bench::new("permission-delivery");
    let listening = away(&bench);
    let actions = &listening.link.actions;
    // Chiusa mentre la consegna e' in corso: l'esito segue la ricevuta.
    actions.permission_held(USER_ID, &held("a"));
    assert!(listening.outbox.next().is_some());
    actions.permission_settled("a", HeldOutcome::TimedOut);
    assert!(listening.outbox.drain().is_empty());
    actions.delivered("a", Some(MESSAGE_ID));
    let edited = listening.outbox.drain();
    assert!(edited.len() == 1 && plain(&edited[0]).contains("Tempo scaduto"));
    // Chiusa prima di partire: non c'e' piu' nulla da chiedere.
    actions.permission_held(USER_ID, &held("b"));
    actions.permission_settled("b", HeldOutcome::Allowed);
    assert!(listening.outbox.drain().is_empty());
}

#[test]
fn a_request_telegram_refuses_goes_back_to_the_terminal() {
    let bench = Bench::new("permission-refused");
    let listening = away(&bench);
    let hook = ask(&bench, LONG);
    let request = listening.outbox.next().unwrap();
    listening.link.actions.delivered(&request.receipt.unwrap(), None);
    assert_eq!(hook.join().unwrap(), None);
}

#[test]
fn permissions_are_held_only_when_chosen_and_reachable() {
    let bench = Bench::new("permission-available");
    bench.link_owner();
    let listening = Listening::new(&bench);
    let link = &listening.link;
    listening.receiver();
    assert!(!link.permissions_available(), "di fabbrica e' spento");
    link.settings.set_remote_permissions(true).unwrap();
    assert!(link.permissions_available());
    link.set_health(TelegramHealth::Offline);
    assert!(!link.permissions_available());
    assert!(link.permission_owner().is_some(), "chi gia' aspetta non si abbandona per la rete");
    link.set_health(TelegramHealth::Online);
    link.set_blocked(true);
    assert!(!link.permissions_available() && link.permission_owner().is_none());
}

#[test]
fn losing_the_link_releases_who_is_waiting_and_kills_the_buttons() {
    type Loss = fn(&Link);
    let losses: [(&str, Loss); 3] = [
        ("blocked", |link| link.set_blocked(true)),
        ("revoked", |link| link.set_health(TelegramHealth::TokenRejected)),
        ("switched-off", |link| {
            link.settings.set_remote_permissions(false).unwrap();
            link.release_permissions_if_off();
        }),
    ];
    for (name, lose) in losses {
        let bench = Bench::new(&format!("permission-{name}"));
        let listening = away(&bench);
        let hook = ask(&bench, LONG);
        let (_, refs) = receive_request(&listening);
        lose(&listening.link);
        assert_eq!(hook.join().unwrap(), None, "{name}");
        assert_eq!(tap(&listening, &refs[0]), Some(BUTTON_GONE), "{name}");
    }
}

#[test]
fn the_switch_needs_an_account_and_goes_off_when_it_leaves() {
    let bench = Bench::new("permission-switch");
    assert!(bench.service().set_remote_permissions(true).is_err());
    bench.link_owner();
    let service = bench.service();
    assert!(!service.status().remote_permissions);
    assert!(service.set_remote_permissions(true).unwrap().remote_permissions);
    assert!(!service.disconnect().unwrap().remote_permissions);
}

#[test]
fn the_alert_does_not_send_the_user_to_the_pc_when_the_request_can_come_here() {
    let bench = Bench::new("permission-alert");
    bench.link_owner();
    let service = bench.service();
    service.start_saved();
    let (listening, sending) = (bench.transport(0), bench.transport(1));
    listening.reply_ok("getUpdates", json!([]));
    bench.app.wait_published(|status| status.health == TelegramHealth::Online);
    let waiting = |id: &str| {
        let mut board = Board::new("ws-1");
        put_task(&mut board, id, live(WorkerActivity::NeedsInput));
        board_view(&board)
    };
    service.board_changed("Alfa", &waiting("a"));
    service.set_remote_permissions(true).unwrap();
    service.board_changed("Alfa", &waiting("b"));
    sending.wait_for("sendMessage", 2);
    let sent = sending.sent_texts();
    assert!(sent[0].ends_with("Rispondi dall'app.") && sent[1].contains("con i pulsanti"), "{sent:?}");
    service.close();
}
