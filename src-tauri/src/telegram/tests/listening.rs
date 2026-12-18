//! Un giro di ricezione alla volta: chi e' ammesso, offset, errori e attese.

use super::*;
use crate::telegram::pairing::{CODE_LEN, PAIRING_TTL_MS};
use crate::telegram::status::TelegramPairingEnd;

/// Un ricevitore gia' oltre il primo contatto.
pub struct Listening {
    pub link: Link,
    api: BotApi,
    pub outbox: Arc<Outbox>,
    pub transport: Arc<FakeTransport>,
}

impl Listening {
    pub fn new(bench: &Bench) -> Self {
        let transport = FakeTransport::new();
        let api = BotApi::new(fake_token(), transport.clone());
        let (link, outbox) = (bench.link(), Arc::<Outbox>::default());
        link.actions.attach(outbox.clone());
        Self { link, api, outbox, transport }
    }

    /// Un giro con questi aggiornamenti, e i testi delle risposte.
    fn round(&self, receiver: &mut Receiver, updates: Value) -> Vec<(i64, String)> {
        let sent = self.outgoing(receiver, updates);
        sent.into_iter().map(|o| (o.chat_id, o.message.parts().remove(0).plain)).collect()
    }

    /// Un giro con questi aggiornamenti, e cio' che e' pronto da inviare.
    pub fn outgoing(&self, receiver: &mut Receiver, updates: Value) -> Vec<Outgoing> {
        self.transport.reply_ok("getUpdates", updates);
        assert_eq!(receiver.round(), Next::After(ROUND_PAUSE));
        self.outbox.drain()
    }

    pub fn receiver(&self) -> Receiver<'_> {
        let mut receiver = Receiver::new(&self.api, &self.link);
        assert!(self.round(&mut receiver, json!([])).is_empty());
        receiver
    }
}

#[test]
fn the_linked_user_gets_an_answer_to_every_command() {
    let bench = Bench::new("commands");
    bench.link_owner();
    let listening = Listening::new(&bench);
    let mut receiver = listening.receiver();
    let commands = ["/stato", "/workspace", "/coda", "/aiuto", "boh"];
    let updates: Vec<Value> =
        commands.iter().enumerate().map(|(i, text)| private_message(i as i64 + 1, USER_ID, text)).collect();
    let answers = listening.round(&mut receiver, json!(updates));
    assert_eq!(answers.len(), commands.len());
    assert!(answers.iter().all(|(chat, _)| *chat == USER_ID));
    for (answer, expected) in answers.iter().zip([
        "Stato di cli-companion",
        "Nessun workspace",
        "La coda è vuota",
        "Cosa puoi",
        "Non conosco",
    ]) {
        assert!(answer.1.starts_with(expected), "{answer:?}");
    }
    assert_eq!(bench.settings().get().offset, commands.len() as i64 + 1);
}

#[test]
fn strangers_and_groups_never_get_an_answer() {
    let bench = Bench::new("strangers");
    bench.link_owner();
    let listening = Listening::new(&bench);
    let mut receiver = listening.receiver();
    let mut group = private_message(2, USER_ID, "/stato");
    group["message"]["chat"] = json!({ "id": -100_123, "type": "group" });
    let updates = json!([private_message(1, STRANGER_ID, "/stato"), group]);
    assert!(listening.round(&mut receiver, updates).is_empty());
    assert_eq!(bench.settings().get().offset, 3, "ignorati, ma non si rileggono");
}

#[test]
fn what_was_written_while_the_app_was_closed_is_skipped() {
    let bench = Bench::new("backlog");
    bench.link_owner();
    let listening = Listening::new(&bench);
    let mut receiver = Receiver::new(&listening.api, &listening.link);
    assert!(listening.round(&mut receiver, json!([private_message(7, USER_ID, "/stato")])).is_empty());
    assert_eq!(listening.round(&mut receiver, json!([private_message(8, USER_ID, "/stato")])).len(), 1);
    let calls = listening.transport.calls("getUpdates");
    assert_eq!((calls[0]["offset"].clone(), calls[0]["timeout"].clone()), (json!(-1), json!(0)));
    assert_eq!(calls[1]["offset"], 8);
}

#[test]
fn late_commands_are_not_executed_and_the_user_is_told_once() {
    let bench = Bench::new("late");
    bench.link_owner();
    let listening = Listening::new(&bench);
    let mut receiver = listening.receiver();
    let old = NOW_MS / 1000 - 121;
    let updates = json!([
        message_at(1, USER_ID, "/stato", old),
        tap_update(2, USER_ID, "scaduto"),
        message_at(3, USER_ID, "/coda", old),
        message_at(4, STRANGER_ID, "/coda", old),
    ]);
    let answers = listening.round(&mut receiver, updates);
    assert_eq!(answers.len(), 1);
    assert!(answers[0].1.contains("non l'ho eseguito"));
}

#[test]
fn the_offset_is_saved_before_executing_and_used_after_a_restart() {
    let bench = Bench::new("offset");
    bench.link_owner();
    let first = Listening::new(&bench);
    first.round(&mut first.receiver(), json!([private_message(10, USER_ID, "/stato")]));

    let second = Listening::new(&bench);
    second.round(&mut second.receiver(), json!([]));
    assert_eq!(second.transport.calls("getUpdates")[1]["offset"], 11);
}

#[test]
fn a_command_whose_offset_cannot_be_saved_is_not_executed() {
    let bench = Bench::new("unsaved");
    bench.link_owner();
    let listening = Listening::new(&bench);
    let mut receiver = listening.receiver();
    // Una cartella al posto del file: la scrittura fallisce.
    let file = bench.dir.path().join("telegram.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(file.join("occupato")).unwrap();
    listening.transport.reply_ok("getUpdates", json!([private_message(10, USER_ID, "/stato")]));
    assert!(matches!(receiver.round(), Next::After(wait) if wait > ROUND_PAUSE));
    assert!(listening.outbox.drain().is_empty());
}

#[test]
fn errors_change_the_health_and_slow_down() {
    let bench = Bench::new("errors");
    bench.link_owner();
    let listening = Listening::new(&bench);
    let mut receiver = listening.receiver();
    let health = || listening.link.status().health;
    assert_eq!(health(), TelegramHealth::Online);

    listening.transport.offline("getUpdates");
    listening.transport.offline("getUpdates");
    assert_eq!(receiver.round(), Next::After(Duration::from_secs(3)));
    assert_eq!(receiver.round(), Next::After(Duration::from_secs(6)));
    assert_eq!(health(), TelegramHealth::Offline);

    listening.round(&mut receiver, json!([]));
    assert_eq!(health(), TelegramHealth::Online);

    listening.transport.refuse("getUpdates", 409, json!({}));
    assert_eq!(receiver.round(), Next::After(CONFLICT_WAIT));
    assert_eq!(health(), TelegramHealth::BusyElsewhere);

    listening.round(&mut receiver, json!([]));
    listening.transport.refuse("getUpdates", 429, json!({ "parameters": { "retry_after": 90 } }));
    assert_eq!(receiver.round(), Next::After(Duration::from_secs(90)));
    assert_eq!(health(), TelegramHealth::Online, "Telegram risponde");

    listening.transport.reply_ok("getUpdates", json!("strano"));
    assert!(matches!(receiver.round(), Next::After(wait) if wait > ROUND_PAUSE));

    listening.transport.refuse("getUpdates", 401, json!({}));
    assert_eq!(receiver.round(), Next::Stop);
    assert_eq!(health(), TelegramHealth::TokenRejected);
}

#[test]
fn a_code_written_too_late_links_nobody() {
    let bench = Bench::new("expired-code");
    let listening = Listening::new(&bench);
    let mut receiver = listening.receiver();
    listening.link.start_pairing([0; CODE_LEN]);
    let Some(TelegramPairing::Waiting { code, .. }) = listening.link.status().pairing else { panic!() };
    bench.clock.advance(Duration::from_millis(PAIRING_TTL_MS as u64));
    assert!(listening.round(&mut receiver, json!([private_message(1, USER_ID, &code)])).is_empty());
    let status = listening.link.status();
    assert_eq!((status.pairing, status.pairing_ended), (None, Some(TelegramPairingEnd::Expired)));
    assert_eq!(listening.link.confirm_pairing(USER_ID), Ok(None));
}

#[test]
fn every_status_has_a_higher_revision() {
    let link = Bench::new("revision").link();
    assert!(link.status().revision < link.status().revision);
}
