//! Le operazioni dell'interfaccia e la sessione vera, con i suoi due thread.

use super::*;

/// Aspetta che l'app riceva uno stato con questa salute.
fn wait_health(bench: &Bench, health: TelegramHealth) {
    bench.app.wait_published(|status| status.health == health);
}

#[test]
fn without_a_bot_nothing_talks_to_telegram() {
    let bench = Bench::new("off");
    let service = bench.service();
    service.start_saved();
    service.project_proposed("Alfa", "motivo");
    assert_eq!(service.status().health, TelegramHealth::Off);
    assert!(service.start_pairing().is_err() && service.send_test().is_err());
    assert!(bench.transports.lock().unwrap().is_empty());
}

#[test]
fn connecting_pairing_and_unlinking() {
    let bench = Bench::new("flow");
    let service = bench.service();
    bench.next_transport(known_bot);
    let status = service.connect(FAKE_TOKEN).unwrap();
    assert_eq!((status.bot.as_deref(), status.account), (Some("esempio_bot"), None));
    assert_eq!(bench.secrets.store.get(TOKEN_ACCOUNT).unwrap().as_deref(), Some(FAKE_TOKEN));
    let (listening, sending) = (bench.transport(1), bench.transport(2));

    let Some(TelegramPairing::Waiting { code, .. }) = service.start_pairing().unwrap().pairing else { panic!() };
    // Il primo contatto salta l'arretrato, poi arriva il codice.
    listening.reply_ok("getUpdates", json!([]));
    listening.wait_for("getUpdates", 1);
    listening.reply_ok("getUpdates", json!([private_message(5, USER_ID, &format!("/start {code}"))]));
    sending.wait_for("sendMessage", 1);
    let Some(TelegramPairing::Claimed { account, .. }) = service.status().pairing else { panic!() };
    assert_eq!((account.user_id, account.name.as_str()), (USER_ID, "Ada Prova"));
    assert_eq!(service.status().account, None, "senza conferma nessun collegamento");

    assert!(service.confirm_pairing(STRANGER_ID).is_err());
    assert_eq!(service.confirm_pairing(USER_ID).unwrap().account, Some(account));
    assert!(service.start_pairing().is_err(), "un account solo");
    sending.wait_for("sendMessage", 2);
    assert!(sending.sent_texts()[1].starts_with("✅ Collegato"));

    let status = service.disconnect().unwrap();
    assert_eq!((status.health, status.bot, status.account), (TelegramHealth::Off, None, None));
    assert_eq!(bench.secrets.store.get(TOKEN_ACCOUNT).unwrap(), None);
    assert_eq!(bench.settings().get().offset, 0);
}

#[test]
fn a_wrong_code_gets_no_answer() {
    let bench = Bench::new("wrong-code");
    let service = bench.service();
    bench.next_transport(known_bot);
    service.connect(FAKE_TOKEN).unwrap();
    service.start_pairing().unwrap();
    let (listening, sending) = (bench.transport(1), bench.transport(2));
    listening.reply_ok("getUpdates", json!([]));
    listening.reply_ok("getUpdates", json!([private_message(5, STRANGER_ID, "00000000")]));
    bench.app.wait_published(
        |s| matches!(&s.pairing, Some(TelegramPairing::Waiting { attempts_left, .. }) if *attempts_left == 4),
    );
    service.disconnect().unwrap();
    assert!(sending.sent_texts().is_empty());
}

#[test]
fn a_refused_token_is_not_saved_and_never_appears_in_the_error() {
    let bench = Bench::new("refused");
    let service = bench.service();
    for code in [401, 404, 409, 429, 500] {
        bench.next_transport(move |t| t.refuse("getMe", code, json!({ "description": FAKE_TOKEN })));
        let error = service.connect(FAKE_TOKEN).unwrap_err();
        assert!(!error.contains(FAKE_TOKEN) && !error.contains("FINTO"), "{error}");
    }
    bench.next_transport(|t| t.offline("getMe"));
    assert!(service.connect(FAKE_TOKEN).unwrap_err().contains("non risponde"));
    assert!(service.connect("non-un-token").is_err());
    assert_eq!(bench.secrets.store.get(TOKEN_ACCOUNT).unwrap(), None);
    assert_eq!(service.status().bot, None);
}

#[test]
fn the_token_is_neither_in_the_file_nor_in_what_the_interface_receives() {
    let bench = Bench::new("no-token");
    let service = bench.service();
    bench.next_transport(known_bot);
    service.connect(FAKE_TOKEN).unwrap();
    service.disconnect().unwrap();
    bench.next_transport(known_bot);
    service.connect(FAKE_TOKEN).unwrap();
    let secret = FAKE_TOKEN.split(':').nth(1).unwrap();
    for entry in std::fs::read_dir(bench.dir.path()).unwrap() {
        assert!(!std::fs::read_to_string(entry.unwrap().path()).unwrap().contains(secret));
    }
    let published = serde_json::to_string(&*bench.app.published.lock().unwrap()).unwrap();
    assert!(!published.contains(secret));
    service.close();
}

#[test]
fn a_saved_link_starts_by_itself_and_stops_when_the_token_is_revoked() {
    let bench = Bench::new("saved");
    bench.link_owner();
    let service = bench.service();
    assert!(service.is_configured());
    bench.next_transport(|t| t.refuse("getUpdates", 401, json!({})));
    service.start_saved();
    wait_health(&bench, TelegramHealth::TokenRejected);
    let sending = bench.transport(1);
    sending.wait_cancelled();
    assert!(service.status().account.is_some(), "un token nuovo dello stesso bot basta");
}

#[test]
fn a_token_missing_from_the_keyring_is_reported() {
    let bench = Bench::new("missing-token");
    bench.link_owner();
    bench.secrets.store.delete(TOKEN_ACCOUNT).unwrap();
    let service = bench.service();
    service.start_saved();
    assert_eq!(service.status().health, TelegramHealth::TokenUnavailable);
    assert!(bench.transports.lock().unwrap().is_empty());
}

#[test]
fn when_the_keyring_refuses_nothing_is_unlinked() {
    let bench = Bench::new("keyring");
    bench.link_owner();
    let service = bench.service();
    *bench.secrets.broken.lock().unwrap() = true;
    assert!(service.disconnect().is_err());
    assert!(service.status().account.is_some());
    bench.next_transport(known_bot);
    assert!(service.connect(FAKE_TOKEN).is_err());
    *bench.secrets.broken.lock().unwrap() = false;
    assert_eq!(service.disconnect().unwrap().bot, None);
}

#[test]
fn closing_interrupts_the_long_poll_and_nothing_starts_again() {
    let bench = Bench::new("close");
    bench.link_owner();
    let service = bench.service();
    service.start_saved();
    let (listening, sending) = (bench.transport(0), bench.transport(1));
    listening.wait_for("getUpdates", 1);
    service.close();
    listening.wait_cancelled();
    sending.wait_cancelled();
    service.start_saved();
    assert_eq!(bench.transports.lock().unwrap().len(), 2);
}

#[test]
fn the_test_message_reports_a_blocked_bot() {
    let bench = Bench::new("test-message");
    bench.link_owner();
    let service = bench.service();
    assert!(!service.send_test().unwrap().blocked);
    assert!(bench.transport(0).sent_texts()[0].contains("prova"));
    bench.next_transport(|t| t.refuse("sendMessage", 403, json!({})));
    assert!(service.send_test().unwrap_err().contains("bloccato"));
    assert!(service.status().blocked);
}

#[test]
fn alerts_reach_the_linked_chat_only_when_chosen() {
    let bench = Bench::new("alerts");
    bench.link_owner();
    let service = bench.service();
    service.start_saved();
    let sending = bench.transport(1);
    service.set_alerts(TelegramAlerts { proposal: false, ..TelegramAlerts::default() }).unwrap();
    service.project_proposed("Alfa", "non va mandata");
    service.set_alerts(TelegramAlerts::default()).unwrap();
    service.project_proposed("Alfa", "a < b");
    sending.wait_for("sendMessage", 1);
    let sent = sending.sent_texts();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("Alfa") && sent[0].ends_with("a &lt; b"), "{sent:?}");
    service.close();
}

#[test]
fn what_the_boards_held_before_a_restart_is_not_announced_again() {
    let bench = Bench::new("restart");
    bench.link_owner();
    let service = bench.service();
    let mut board = Board::new("ws-1");
    put_task(&mut board, "vecchio", failed(1, FailReason::WorkerExited));
    service.seed_board(&board_view(&board));
    service.start_saved();
    service.board_changed("Alfa", &board_view(&board));
    put_task(&mut board, "nuovo", failed(2, FailReason::WorkerExited));
    service.board_changed("Alfa", &board_view(&board));
    let sending = bench.transport(1);
    sending.wait_for("sendMessage", 1);
    assert!(sending.sent_texts()[0].contains("nuovo"));
    service.close();
}

/// Conserva le righe di log di questo modulo, di tutti i test.
struct LogCapture(Mutex<Vec<String>>);

static LOGGED: LogCapture = LogCapture(Mutex::new(Vec::new()));

impl log::Log for LogCapture {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.target().contains("telegram") || metadata.target().contains("net::")
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            self.0.lock().unwrap().push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

#[test]
fn the_token_is_never_logged() {
    log::set_logger(&LOGGED).expect("nessun altro test registra un logger");
    log::set_max_level(log::LevelFilter::Trace);
    let bench = Bench::new("log");
    bench.link_owner();
    let service = bench.service();
    let echoed = json!({ "description": format!("errore per {FAKE_TOKEN}") });
    let (polling, rejected) = (echoed.clone(), echoed.clone());
    bench.next_transport(move |t| t.refuse("getUpdates", 409, polling));
    bench.next_transport(move |t| {
        t.refuse("sendMessage", 400, rejected);
        t.refuse("sendMessage", 401, echoed);
    });
    service.start_saved();
    service.project_proposed("Alfa", "uno");
    service.project_proposed("Alfa", "due");
    wait_health(&bench, TelegramHealth::TokenRejected);
    bench.transport(0).wait_cancelled();

    *bench.secrets.broken.lock().unwrap() = true;
    service.start_saved();
    let secret = FAKE_TOKEN.split(':').nth(1).unwrap();
    let logged = LOGGED.0.lock().unwrap();
    for expected in ["ricezione interrotta", "messaggio rifiutato", "collegamento non avviato"] {
        assert!(logged.iter().any(|line| line.contains(expected)), "manca: {expected}");
    }
    assert!(logged.iter().all(|line| !line.contains(secret)), "{logged:?}");
}
