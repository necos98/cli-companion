//! La chat con una sessione aperta: a chi arriva un testo, cosa torna indietro e tutti i
//! casi in cui non deve partire nulla.

use super::actions::{asking, button, labels, only, question_id, text, with_phone, Phone};
use super::*;
use crate::board::{TaskEvent, WorkerActivity};
use crate::chat::{ChatCommand, ChatEvent, ChatItem, ChatOrigin, OpenSession, SessionActivity, TurnOutcome};
use crate::telegram::actions::log::{ActionKind, ActionOutcome};
use crate::telegram::actions::SESSION_BUTTON_GONE;
use crate::telegram::alerts::About;
use crate::telegram::message::Message;

const MINUTE: Duration = Duration::from_secs(60);

fn session(tab_id: &str, title: &str) -> OpenSession {
    OpenSession {
        tab_id: tab_id.into(),
        agent_id: "fake".into(),
        title: title.into(),
        activity: SessionActivity::Ok,
        awaits_terminal: false,
        worker: false,
    }
}

/// Un telefono con la chat accesa e due sessioni aperte: "Menu" e "Carrello".
pub(super) fn with_sessions(name: &str, test: impl FnOnce(&mut Phone)) {
    with_phone(name, |phone| {
        phone.listening.link.settings.set_remote_chat(true).unwrap();
        *phone.bench.app.sessions.lock().unwrap() = vec![session("tab-m", "Menu"), session("tab-c", "Carrello")];
        test(phone);
    });
}

impl Phone<'_> {
    pub(super) fn choose(&mut self, title: &str) -> Outgoing {
        let list = only(self.write("/sessioni"));
        only(self.tap(&button(&list, title)))
    }

    /// Cambia com'e' adesso la sessione del tab.
    fn change(&self, tab_id: &str, change: impl FnOnce(&mut OpenSession)) {
        let mut sessions = self.bench.app.sessions.lock().unwrap();
        change(sessions.iter_mut().find(|session| session.tab_id == tab_id).unwrap());
    }

    /// I messaggi arrivati all'agente.
    pub(super) fn received(&self) -> Vec<String> {
        let written = |command| match command {
            ChatCommand::Send { text } => Some(text),
            _ => None,
        };
        self.bench.app.agent.0.chat.received().into_iter().filter_map(written).collect()
    }

    /// L'agente svolge il turno di `sent` e lo chiude con `reply`.
    pub(super) fn agent_replies(&self, sent: &str, reply: &str) {
        for item in turn(sent, reply) {
            self.bench.app.agent.0.chat.emit(ChatEvent::Upsert { item });
        }
    }

    /// Il prossimo messaggio, che parte da un altro thread.
    pub(super) fn next_reply(&self) -> Outgoing {
        self.listening.outbox.next_within(PATIENCE).expect("la risposta non e' arrivata")
    }
}

fn turn(sent: &str, reply: &str) -> Vec<ChatItem> {
    let id = |kind: &str| format!("{kind}-{sent}");
    vec![
        ChatItem::User { id: id("u"), text: sent.into(), origin: ChatOrigin::Chat, truncated: false },
        ChatItem::Reasoning { id: id("r"), text: "ragionamento".into(), streaming: false, truncated: false },
        ChatItem::Assistant { id: id("a"), text: reply.into(), streaming: false, truncated: false },
        ChatItem::TurnEnd { id: id("t"), outcome: TurnOutcome::Ok, usage: None },
    ]
}

#[test]
fn the_open_sessions_are_listed_with_their_state_and_a_button_each() {
    with_sessions("sessions-list", |phone| {
        phone.change("tab-c", |session| {
            session.activity = SessionActivity::Run;
            session.worker = true;
        });
        let list = only(phone.write("/sessioni"));
        let expected = "💬 Sessioni aperte (2)\n• Alfa · Menu: ha finito\n• Alfa · Carrello: al lavoro, worker";
        assert!(text(&list).starts_with(expected), "{}", text(&list));
        assert_eq!(labels(&list), ["💬 Menu · Alfa", "💬 Carrello · Alfa"]);

        let chosen = only(phone.tap(&button(&list, "Carrello")));
        assert!(text(&chosen).starts_with("💬 Sessione scelta · Alfa\nCarrello"));
        // I pulsanti dell'elenco valgono ancora: si cambia sessione senza richiederlo.
        assert!(text(&only(phone.tap(&button(&list, "Menu")))).contains("Menu"));
        assert!(text(&only(phone.write("/sessioni"))).contains("Menu: ha finito 👈 scelta"));

        assert!(text(&only(phone.write("/esci"))).starts_with("👋 Sessione lasciata · Alfa\nMenu"));
        assert!(text(&only(phone.write("ciao"))).starts_with("Nessuna sessione scelta"));
        assert!(text(&only(phone.write("/esci"))).starts_with("Nessuna sessione scelta"));
        phone.bench.app.sessions.lock().unwrap().clear();
        assert!(text(&only(phone.write("/sessioni"))).starts_with("Nessuna sessione aperta"));
        assert!(phone.received().is_empty());
    });
}

#[test]
fn a_message_reaches_the_agent_and_its_final_reply_comes_back_once() {
    with_sessions("sessions-reply", |phone| {
        phone.choose("Menu");
        let sent = only(phone.write("aggiungi il menu\nin alto"));
        assert!(text(&sent).starts_with("📨 Messaggio inviato · Alfa\nMenu"));
        assert_eq!(phone.received(), ["aggiungi il menu\nin alto"]);
        assert_eq!(*phone.bench.app.replied.lock().unwrap(), ["tab-m"], "l'app lo mostra al lavoro");
        assert_eq!(phone.bench.app.hub.watched_turns(), 1);

        phone.agent_replies("aggiungi il menu\nin alto", "Menu aggiunto.");
        assert_eq!(text(&phone.next_reply()), "💬 Risposta · Alfa\nMenu\n\nMenu aggiunto.");
        assert_eq!(phone.bench.app.hub.watched_turns(), 0);
        // La chat si ricollega e ripete tutto: non si manda di nuovo.
        let items = turn("aggiungi il menu\nin alto", "Menu aggiunto.");
        phone.bench.app.agent.0.chat.emit(ChatEvent::Snapshot { items });
        assert!(phone.listening.outbox.drain().is_empty());
        assert_eq!(phone.log(), [(ActionKind::WriteToSession, ActionOutcome::Done)]);
    });
}

#[test]
fn a_reply_after_leaving_arrives_with_the_way_back() {
    with_sessions("sessions-left", |phone| {
        phone.choose("Menu");
        phone.write("vai");
        assert!(text(&only(phone.write("/esci"))).contains("arriva lo stesso"));
        phone.agent_replies("vai", "fatto");
        let reply = phone.next_reply();
        assert!(text(&reply).contains("fatto") && text(&reply).ends_with("scegli di nuovo la sessione."));
        assert!(text(&only(phone.write("ancora"))).starts_with("Nessuna sessione scelta"));
        phone.tap(&button(&reply, "Menu"));
        phone.write("ancora");
        assert_eq!(phone.received(), ["vai", "ancora"]);
    });
}

#[test]
fn the_choice_expires_unused_after_thirty_minutes_and_not_before() {
    with_sessions("sessions-expiry", |phone| {
        phone.choose("Menu");
        phone.bench.clock.advance(MINUTE * 29);
        phone.write("uno");
        // Anche la risposta e' un uso.
        phone.bench.clock.advance(MINUTE * 29);
        phone.agent_replies("uno", "ok");
        phone.next_reply();
        phone.bench.clock.advance(MINUTE * 29);
        phone.write("due");
        assert_eq!(phone.received(), ["uno", "due"]);
        phone.agent_replies("due", "ok");
        phone.next_reply();

        phone.bench.clock.advance(MINUTE * 30);
        assert!(text(&only(phone.write("tre"))).starts_with("⌛ Scelta scaduta · Alfa\nMenu"));
        assert!(text(&only(phone.write("/ferma"))).starts_with("Nessuna sessione scelta"));
        assert_eq!(phone.received().len(), 2);
    });
}

#[test]
fn the_choice_does_not_survive_a_restart() {
    with_sessions("sessions-restart", |phone| {
        phone.choose("Menu");
        let listening = super::listening::Listening::new(phone.bench);
        let mut again = Phone::new(phone.bench, &listening);
        assert!(text(&only(again.write("ciao"))).starts_with("Nessuna sessione scelta"));
        assert!(phone.received().is_empty());
    });
}

#[test]
fn a_session_that_cannot_take_a_message_says_why_and_quotes_it() {
    with_sessions("sessions-refused", |phone| {
        phone.choose("Menu");
        let refused = |phone: &mut Phone, why: &str| {
            let answer = text(&only(phone.write("cancella tutto")));
            assert!(answer.starts_with("⚠️ Messaggio non inviato · Alfa\nMenu"), "{answer}");
            assert!(answer.contains(why) && answer.ends_with("«cancella tutto»"), "{answer}");
            assert!(phone.received().is_empty());
        };
        phone.change("tab-m", |session| session.activity = SessionActivity::Run);
        refused(phone, "sta lavorando");
        phone.change("tab-m", |session| {
            session.activity = SessionActivity::Wait;
            session.awaits_terminal = true;
        });
        refused(phone, "permesso");
        phone.change("tab-m", |session| session.awaits_terminal = false);
        *phone.bench.app.agent.0.chat.send_error.lock().unwrap() = Some("non pronta".into());
        refused(phone, "non accetta messaggi");
        assert_eq!(phone.bench.app.hub.watched_turns(), 0);
        assert!(phone.log().iter().all(|entry| *entry == (ActionKind::WriteToSession, ActionOutcome::Refused)));

        phone.bench.app.sessions.lock().unwrap().remove(0);
        let gone = text(&only(phone.write("cancella tutto")));
        assert!(gone.starts_with("La sessione è chiusa") && gone.ends_with("«cancella tutto»"));
        assert!(text(&only(phone.write("ci sei?"))).starts_with("Nessuna sessione scelta"));
    });
}

#[test]
fn a_second_message_waits_for_the_reply_to_the_first() {
    with_sessions("sessions-busy", |phone| {
        phone.choose("Menu");
        phone.write("uno");
        assert!(text(&only(phone.write("due"))).contains("sta lavorando"));
        assert_eq!(phone.received(), ["uno"]);
    });
}

#[test]
fn a_permission_open_in_the_chat_is_never_answered_by_a_message() {
    with_sessions("sessions-permission", |phone| {
        use crate::chat::{PermissionDecision, PermissionState};
        phone.choose("Menu");
        phone.write("uno");
        phone.agent_replies("uno", "ok");
        phone.next_reply();
        let card = ChatItem::Permission {
            id: "p1".into(),
            tool: "Bash".into(),
            summary: "ls".into(),
            resources: Vec::new(),
            options: vec![PermissionDecision::Once, PermissionDecision::Reject],
            state: PermissionState::Open,
        };
        phone.bench.app.agent.0.chat.emit(ChatEvent::Upsert { item: card });
        assert!(text(&only(phone.write("sì"))).contains("permesso"));
        assert_eq!(phone.received(), ["uno"]);
    });
}

#[test]
fn an_agent_stuck_before_its_session_starts_is_never_answered_by_a_message() {
    with_sessions("sessions-startup", |phone| {
        use crate::agents::testing::fake_dialog_screen;
        use crate::agents::StartupContext;
        use crate::chat::{ChatStartup, StartupProbe};
        use crate::platform::Target;
        phone.choose("Menu");
        let app = &phone.bench.app;
        app.agent.0.chat.not_ready.store(true, std::sync::atomic::Ordering::SeqCst);
        let screen = fake_dialog_screen("no");
        let probe = StartupProbe {
            screen: &screen,
            dialogs: Some(&app.agent.0),
            ctx: StartupContext { target: &Target::Windows, dir: "C:/work" },
            now: std::time::Instant::now(),
        };
        assert!(matches!(app.hub.startup("tab-m", &probe), ChatStartup::Waiting { .. }));
        let answer = text(&only(phone.write("sì")));
        assert!(answer.contains("permesso") && answer.ends_with("«sì»"), "{answer}");
        assert!(phone.received().is_empty());
    });
}

#[test]
fn interrupting_works_only_on_a_turn_and_only_if_the_agent_can() {
    with_sessions("sessions-stop", |phone| {
        assert!(text(&only(phone.write("/ferma"))).starts_with("Nessuna sessione scelta"));
        phone.choose("Menu");
        assert!(text(&only(phone.write("/ferma"))).starts_with("L'agente non sta lavorando · Alfa\nMenu"));
        phone.change("tab-m", |session| session.activity = SessionActivity::Run);
        assert!(text(&only(phone.write("/ferma"))).starts_with("⏹ Interruzione richiesta"));
        let recorded = [ActionOutcome::Outdated, ActionOutcome::Done].map(|o| (ActionKind::InterruptSession, o));
        assert_eq!(phone.log(), recorded);
    });
}

#[test]
fn an_agent_without_interrupt_says_so() {
    with_sessions("sessions-no-stop", |phone| {
        let features = &phone.bench.app.agent.0.chat.features;
        features.lock().unwrap().interrupt = false;
        phone.choose("Menu");
        phone.change("tab-m", |session| session.activity = SessionActivity::Run);
        assert!(text(&only(phone.write("/ferma"))).contains("non si può interrompere da qui"));
    });
}

// --- domande dei worker ---

pub(super) fn show_question(phone: &Phone) {
    phone.bench.app.show("Alfa", board_view(&asking()));
}

/// Cio' che un testo ha provocato, dopo aver chiesto a chi va.
fn asked_for_whom(phone: &mut Phone, message: &str) -> Outgoing {
    let ask = only(phone.write(message));
    assert!(text(&ask).starts_with("A chi va questo messaggio?"), "{}", text(&ask));
    assert!(text(&ask).ends_with(&format!("«{message}»")));
    assert!(phone.received().is_empty() && phone.bench.app.decided().is_empty());
    ask
}

#[test]
fn while_answering_a_worker_the_text_goes_where_the_user_says() {
    with_sessions("sessions-doubt", |phone| {
        show_question(phone);
        phone.choose("Menu");
        let question = only(phone.write("/attesa"));
        phone.tap(&button(&question, "Scrivi"));
        let ask = asked_for_whom(phone, "verde");
        assert_eq!(labels(&ask), ["🤖 Al worker: Titolo a", "💬 Alla sessione: Menu", "🗑 Non inviarlo"]);
        let to_session = button(&ask, "sessione");
        assert!(text(&only(phone.tap(&button(&ask, "worker")))).starts_with("✅ Risposta inviata"));
        assert_eq!(phone.bench.app.decided(), [format!("answer ws-1/a/{}: verde", question_id())]);
        phone.assert_gone(&to_session);
        assert!(phone.received().is_empty());

        // Risolto il dubbio, il prossimo testo e' della sessione.
        phone.write("e adesso il menu");
        assert_eq!(phone.received(), ["e adesso il menu"]);
    });
}

#[test]
fn a_question_shown_after_choosing_raises_the_doubt_once() {
    with_sessions("sessions-alert", |phone| {
        show_question(phone);
        phone.choose("Menu");
        let view = board_view(&asking());
        phone.listening.link.actions.send_alert(
            USER_ID,
            Message::new().text("domanda"),
            "ws-1",
            &About::Question(&view.tasks[0]),
        );
        phone.listening.outbox.drain();
        let dropped = asked_for_whom(phone, "blu");
        assert!(text(&only(phone.tap(&button(&dropped, "Non inviarlo")))).contains("a nessuno"));
        let ask = asked_for_whom(phone, "blu");
        phone.tap(&button(&ask, "sessione"));
        assert_eq!(phone.received(), ["blu"]);
        phone.agent_replies("blu", "ok");
        phone.next_reply();
        assert!(text(&only(phone.write("rosso"))).starts_with("📨"));
    });
}

#[test]
fn an_answer_too_late_or_to_a_closed_question_does_not_slip_into_the_session() {
    with_sessions("sessions-late", |phone| {
        show_question(phone);
        phone.choose("Menu");
        for close in [false, true] {
            let question = only(phone.write("/attesa"));
            phone.tap(&button(&question, "Scrivi"));
            if close {
                let mut board = asking();
                let id = question_id();
                board.tasks[0]
                    .apply(TaskEvent::QuestionAnswered { session: "tab-1".into(), question_id: id }, 4)
                    .unwrap();
                phone.bench.app.show("Alfa", board_view(&board));
            } else {
                phone.bench.clock.advance(MINUTE * 10);
            }
            let reply = text(&only(phone.write("verde")));
            assert!(reply.contains(if close { "non" } else { "troppo tempo" }), "{reply}");
            assert!(phone.received().is_empty() && phone.bench.app.decided().is_empty());
        }
    });
}

#[test]
fn a_worker_that_is_asking_is_answered_only_through_its_question() {
    with_sessions("sessions-worker", |phone| {
        show_question(phone);
        *phone.bench.app.sessions.lock().unwrap() = vec![OpenSession { worker: true, ..session("tab-1", "Worker") }];
        phone.choose("Worker");
        assert!(text(&only(phone.write("verde"))).contains("usa /attesa"));
        assert!(phone.received().is_empty() && phone.bench.app.decided().is_empty());
        // Finita la domanda, un worker al lavoro resta occupato.
        let mut board = Board::new("ws-1");
        put_task(&mut board, "a", live(WorkerActivity::Running));
        phone.bench.app.show("Alfa", board_view(&board));
        phone.change("tab-1", |session| session.activity = SessionActivity::Run);
        assert!(text(&only(phone.write("verde"))).contains("sta lavorando"));
    });
}

// --- interruttore e contenuti ---

#[test]
fn with_the_switch_off_nothing_changes_for_texts_and_commands_say_where_it_is() {
    with_phone("sessions-off", |phone| {
        *phone.bench.app.sessions.lock().unwrap() = vec![session("tab-m", "Menu")];
        for command in ["/sessioni", "/ferma", "/esci"] {
            assert!(text(&only(phone.write(command))).starts_with("La chat con le sessioni è spenta"));
        }
        assert!(text(&only(phone.write("ciao"))).starts_with("Non conosco"));
        assert!(phone.write("").is_empty(), "un allegato si ignora come prima");
    });
}

#[test]
fn a_wrong_command_or_an_attachment_never_reaches_the_session() {
    with_sessions("sessions-content", |phone| {
        phone.choose("Menu");
        assert!(text(&only(phone.write("/rm -rf"))).starts_with("Non conosco"));
        assert!(text(&only(phone.write(""))).starts_with("Posso passare solo messaggi di testo"));
        assert!(phone.received().is_empty());
    });
}

#[test]
fn switching_off_and_on_leaves_no_watcher_no_choice_and_no_late_reply() {
    with_sessions("sessions-switch", |phone| {
        let list = only(phone.write("/sessioni"));
        for round in 1..=3 {
            phone.choose("Menu");
            let sent = format!("giro {round}");
            phone.write(&sent);
            assert_eq!(phone.bench.app.hub.watched_turns(), 1);
            phone.listening.link.actions.end_session_chat();
            assert_eq!(phone.bench.app.hub.watched_turns(), 0);
            phone.agent_replies(&sent, "troppo tardi");
            assert!(text(&only(phone.write("ciao"))).starts_with("Nessuna sessione scelta"));
        }
        assert_eq!(phone.received().len(), 3);
        phone.assert_gone_saying(&button(&list, "Menu"), SESSION_BUTTON_GONE);
        assert_eq!(phone.bench.app.agent.0.chat.open_count(), 1, "la chat dell'app resta aperta");
    });
}

#[test]
fn the_switch_needs_a_linked_account_and_unlinking_turns_it_off() {
    let bench = Bench::new("chat-switch");
    assert!(bench.service().set_remote_chat(true).is_err());
    bench.link_owner();
    let service = bench.service();
    assert!(!service.status().remote_chat, "spenta di fabbrica");
    assert!(service.set_remote_chat(true).unwrap().remote_chat);
    assert!(bench.settings().get().remote_chat);
    assert!(!service.set_remote_chat(false).unwrap().remote_chat);
    service.set_remote_chat(true).unwrap();
    assert!(!service.disconnect().unwrap().remote_chat);
}

/// Il riferimento del primo pulsante dell'ultimo messaggio mandato.
fn last_button(sending: &FakeTransport) -> String {
    let last = sending.calls("sendMessage").pop().unwrap();
    last["reply_markup"]["inline_keyboard"][0][0]["callback_data"].as_str().unwrap().to_string()
}

#[test]
fn the_running_service_drops_every_wait_when_switched_off_unlinked_or_closed() {
    // Insieme: ogni servizio rispetta la pausa vera fra due messaggi.
    std::thread::scope(|scope| {
        scope.spawn(|| stopping_drops_the_wait("off", |service| drop(service.set_remote_chat(false).unwrap())));
        scope.spawn(|| stopping_drops_the_wait("unlink", |service| drop(service.disconnect().unwrap())));
        scope.spawn(|| stopping_drops_the_wait("close", TelegramService::close));
    });
}

fn stopping_drops_the_wait(name: &str, stop: fn(&TelegramService)) {
    let bench = Bench::new(&format!("chat-stop-{name}"));
    bench.link_owner();
    *bench.app.sessions.lock().unwrap() = vec![session("tab-m", "Menu")];
    let service = bench.service();
    service.set_remote_chat(true).unwrap();
    service.start_saved();
    let (listening, sending) = (bench.transport(0), bench.transport(1));
    listening.reply_ok("getUpdates", json!([]));
    listening.reply_ok("getUpdates", json!([private_message(1, USER_ID, "/sessioni")]));
    sending.wait_for("sendMessage", 1);
    listening.reply_ok("getUpdates", json!([tap_update(2, USER_ID, &last_button(&sending))]));
    sending.wait_for("sendMessage", 2);
    listening.reply_ok("getUpdates", json!([private_message(3, USER_ID, "vai")]));
    sending.wait_for("sendMessage", 3);
    assert_eq!(bench.app.hub.watched_turns(), 1, "{name}");
    stop(&service);
    assert_eq!(bench.app.hub.watched_turns(), 0, "{name}");
    service.close();
}
