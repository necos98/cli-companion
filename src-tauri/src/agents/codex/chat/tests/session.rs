//! La sessione contro un server finto: scoperta del thread, sottoscrizione,
//! messaggi, permessi, controlli, riconnessione. Il server risponde come
//! `codex app-server` (flussi registrati in `fixtures/`) e il test regola cio'
//! che sa fare (`Script`).

use super::super::server::TabServer;
use super::super::session::{CodexChat, HISTORY_ATTEMPTS};
use super::super::ws::Endpoint;
use super::fake_server::{wait_until, FakeCodex, Peer};
use super::WORK_DIR;
use crate::agents::{ChatSession, ChatSink, Effort, PermissionMode};
use crate::chat::outgoing::{OutgoingAttachment, ATTACHMENTS_HEADER};
use crate::chat::{
    ChatCommand, ChatEvent, ChatItem, ChatOrigin, NoticeLevel, OutgoingMessage, PermissionDecision, PermissionState,
    QuestionAnswer, QuestionReply, QuestionState,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const THREAD: &str = "019abc00-0000-7000-8000-000000000001";
const OTHER_THREAD: &str = "019abc00-0000-7000-8000-000000000002";
const HISTORY: &str = include_str!("fixtures/history_turns.json");
const MODELS: &str = include_str!("fixtures/model_list.json");
/// Gli elementi della storia registrata: due turni da cinque.
const HISTORY_ITEMS: usize = 10;

/// Cio' che il server finto sa fare, regolabile dal test.
struct Script {
    /// `thread/loaded/list` elenca il thread (il TUI l'ha aperto).
    loaded: AtomicBool,
    /// `thread/resume` riesce (esiste un rollout: e' stato scritto un messaggio).
    rollout: AtomicBool,
    /// `turn/steer` riesce (c'e' un turno da correggere).
    steer: AtomicBool,
    /// `thread/turns/list` con piu' turni di cosi' risponde con un messaggio oltre il limite del client.
    max_turns: AtomicU64,
    /// `thread/resume` e' rifiutato con un errore che non e' "nessun rollout" (un protocollo cambiato).
    resume_refused: AtomicBool,
}

impl Script {
    fn new(loaded: bool, rollout: bool) -> Arc<Self> {
        Arc::new(Self {
            loaded: AtomicBool::new(loaded),
            rollout: AtomicBool::new(rollout),
            steer: AtomicBool::new(true),
            max_turns: AtomicU64::new(u64::MAX),
            resume_refused: AtomicBool::new(false),
        })
    }
}

fn thread_json(id: &str) -> Value {
    json!({ "id": id, "cwd": WORK_DIR, "updatedAt": 5, "parentThreadId": null, "ephemeral": false })
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).expect("JSON")
}

/// La chat si e' chiusa con un motivo che contiene `word`.
fn closed_because(events: &[ChatEvent], word: &str) -> bool {
    events.iter().any(|event| matches!(event, ChatEvent::Closed { reason: Some(reason) } if reason.contains(word)))
}

/// L'intestazione di un frame di testo che dichiara 64 MiB: oltre il limite, senza mandarli.
fn oversized_frame_head() -> Vec<u8> {
    let mut head = vec![0x81, 127];
    head.extend_from_slice(&(64u64 << 20).to_be_bytes());
    head
}

fn serve(script: Arc<Script>) -> impl Fn(&Value, &Peer) + Send + Sync + 'static {
    move |message, peer| match message["method"].as_str().unwrap_or_default() {
        "thread/loaded/list" => {
            let data = if script.loaded.load(Ordering::SeqCst) { json!([THREAD]) } else { json!([]) };
            peer.reply(message, json!({ "data": data, "nextCursor": null }));
        }
        "thread/read" => {
            let id = message["params"]["threadId"].as_str().unwrap_or(THREAD);
            peer.reply(message, json!({ "thread": thread_json(id) }));
        }
        "thread/resume" if script.resume_refused.load(Ordering::SeqCst) => peer.fail(message, "unknown variant `x`"),
        "thread/resume" if script.rollout.load(Ordering::SeqCst) => {
            let id = message["params"]["threadId"].as_str().unwrap_or(THREAD);
            peer.reply(message, json!({ "cwd": WORK_DIR, "thread": thread_json(id) }));
        }
        "thread/resume" => peer.fail(message, "no rollout found for thread id x"),
        "thread/turns/list" => {
            let asked = message["params"]["limit"].as_u64().unwrap_or(0);
            if asked > script.max_turns.load(Ordering::SeqCst) {
                peer.send_raw(&oversized_frame_head());
            } else {
                peer.reply(message, json_of(HISTORY));
            }
        }
        "turn/start" => peer.reply(message, json!({ "turn": { "id": "t-new", "status": "inProgress" } })),
        "turn/steer" if script.steer.load(Ordering::SeqCst) => peer.reply(message, json!({ "turnId": "t1" })),
        "turn/steer" => peer.fail(message, "no active turn to steer"),
        "turn/interrupt" | "thread/settings/update" => peer.reply(message, json!({})),
        "windowsSandbox/readiness" => peer.reply(message, json!({ "status": "notConfigured" })),
        "model/list" => peer.reply(message, json_of(MODELS)),
        _ => {}
    }
}

struct Harness {
    fake: FakeCodex,
    server: Arc<TabServer>,
    chat: CodexChat,
    events: Arc<Mutex<Vec<ChatEvent>>>,
}

impl Harness {
    fn open(script: &Arc<Script>) -> Self {
        let fake = FakeCodex::start("tok", serve(Arc::clone(script)));
        let server = TabServer::external(fake.endpoint());
        let events: Arc<Mutex<Vec<ChatEvent>>> = Arc::default();
        let sink = {
            let events = Arc::clone(&events);
            ChatSink::new(move |event| events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(event))
        };
        let chat = CodexChat::start(Arc::clone(&server), sink);
        Self { fake, server, chat, events }
    }

    /// Una chat con il thread gia' seguito e la storia mostrata.
    fn ready() -> Self {
        let harness = Self::open(&Script::new(true, true));
        harness.wait_for_history();
        harness
    }

    fn events(&self) -> Vec<ChatEvent> {
        self.events.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    fn snapshots(&self) -> Vec<Vec<ChatItem>> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                ChatEvent::Snapshot { items } => Some(items),
                _ => None,
            })
            .collect()
    }

    fn upserts(&self) -> Vec<ChatItem> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                ChatEvent::Upsert { item } => Some(item),
                _ => None,
            })
            .collect()
    }

    fn wait_for_history(&self) {
        wait_until("la storia", || self.snapshots().iter().any(|items| items.len() == HISTORY_ITEMS));
    }

    /// Un elemento che il server manda e che la chat mostra: quando compare,
    /// tutto cio' che il server aveva mandato prima e' stato applicato.
    fn barrier(&self, tag: &str) {
        let item = json!({ "type": "agentMessage", "id": tag, "text": tag });
        self.fake.push(
            &json!({ "method": "item/completed", "params": { "threadId": THREAD, "turnId": "tb", "item": item } }),
        );
        let id = format!("text:{tag}");
        wait_until("la barriera", || self.upserts().iter().any(|item| item.id() == id));
    }

    fn turn_started(&self, tag: &str) {
        let turn = json!({ "id": "t1", "status": "inProgress" });
        self.fake.push(&json!({ "method": "turn/started", "params": { "threadId": THREAD, "turn": turn } }));
        self.barrier(tag);
    }
}

/// La prima richiesta ricevuta dal server con quel metodo.
fn first_request(harness: &Harness, method: &str) -> Value {
    harness.fake.requests_to(method).remove(0)
}

fn send(harness: &Harness, text: &str) -> Result<(), String> {
    harness.chat.send(ChatCommand::Send { text: text.to_string() })
}

#[test]
fn it_finds_the_thread_the_terminal_created_and_shows_its_history_once_a_message_exists() {
    let script = Script::new(true, false);
    let harness = Harness::open(&script);
    assert_eq!(harness.chat.snapshot(), Ok(Vec::new()));
    // Senza un messaggio il server non ha un rollout: la chat riprova.
    wait_until("un secondo tentativo", || harness.fake.requests_to("thread/resume").len() >= 2);
    assert!(harness.snapshots().iter().all(|items| items.is_empty()));
    script.rollout.store(true, Ordering::SeqCst);
    harness.wait_for_history();
    let resume = first_request(&harness, "thread/resume");
    assert_eq!(resume["params"], json!({ "threadId": THREAD, "excludeTurns": true }));
    let list = first_request(&harness, "thread/turns/list");
    assert_eq!(
        list["params"],
        json!({ "threadId": THREAD, "itemsView": "full", "sortDirection": "desc", "limit": 50 })
    );
    let initialize = first_request(&harness, "initialize");
    assert_eq!(initialize["params"]["capabilities"]["experimentalApi"], true);
    assert_eq!(harness.fake.requests_to("initialized").len(), 1);
}

#[test]
fn a_message_from_the_chat_shows_at_once_starts_a_turn_and_the_next_one_corrects_the_running_turn() {
    let harness = Harness::ready();
    assert_eq!(send(&harness, "ciao"), Ok(()));
    let start = harness.fake.requests_to("turn/start");
    assert_eq!(start.len(), 1);
    let params = &start[0]["params"];
    assert_eq!(params["threadId"], THREAD);
    assert_eq!(params["input"], json!([{ "type": "text", "text": "ciao", "text_elements": [] }]));
    let client_id = params["clientUserMessageId"].as_str().expect("id del messaggio").to_string();
    assert!(client_id.starts_with("cli-companion:"));
    assert!(params.get("model").is_none(), "nessuna scelta della chat: niente override");
    assert!(harness.upserts().iter().any(|item| matches!(
        item,
        ChatItem::User { id, text, origin: ChatOrigin::Chat, .. } if text == "ciao" && id.starts_with("user:local:")
    )));
    // Il server conferma il messaggio con lo stesso id: l'anteprima si toglie.
    let echoed = json!({ "type": "userMessage", "id": "u1", "clientId": client_id, "content": [{ "type": "text", "text": "ciao" }] });
    harness.turn_started("b1");
    harness
        .fake
        .push(&json!({ "method": "item/started", "params": { "threadId": THREAD, "turnId": "t1", "item": echoed } }));
    wait_until("l'eco del messaggio", || {
        harness.events().iter().any(|event| matches!(event, ChatEvent::Remove { id } if id.starts_with("user:local:")))
    });
    // Con un turno in corso il messaggio lo corregge.
    assert_eq!(send(&harness, "correggi"), Ok(()));
    let steer = harness.fake.requests_to("turn/steer");
    assert_eq!(steer.len(), 1);
    assert_eq!(steer[0]["params"]["expectedTurnId"], "t1");
    assert_eq!(steer[0]["params"]["input"][0]["text"], "correggi");
    assert_ne!(steer[0]["params"]["clientUserMessageId"], json!(client_id));
    assert_eq!(harness.fake.requests_to("turn/start").len(), 1);
}

#[test]
fn a_correction_that_arrives_after_the_turn_ended_starts_a_new_turn() {
    let script = Script::new(true, true);
    let harness = Harness::open(&script);
    harness.wait_for_history();
    harness.turn_started("b1");
    script.steer.store(false, Ordering::SeqCst);
    assert_eq!(send(&harness, "ancora"), Ok(()));
    assert_eq!(harness.fake.requests_to("turn/steer").len(), 1);
    assert_eq!(harness.fake.requests_to("turn/start").len(), 1);
}

#[test]
fn a_message_that_cannot_be_delivered_leaves_no_preview() {
    let harness = Harness::open(&Script::new(false, true));
    harness.chat.snapshot().expect("prima sincronizzazione");
    // Nessun thread: il TUI non ha ancora aperto la sessione.
    let error = send(&harness, "troppo presto").unwrap_err();
    assert!(error.contains("non e' ancora iniziata"), "{error}");
    assert!(harness.fake.requests_to("turn/start").is_empty());
    assert!(harness.upserts().is_empty());
}

#[test]
fn a_permission_card_is_answered_through_the_server_and_an_unreadable_question_is_left_to_the_terminal() {
    let harness = Harness::ready();
    let request = json!({ "threadId": THREAD, "turnId": "t1", "itemId": "c1", "command": "ls", "cwd": WORK_DIR,
        "commandActions": [{ "type": "unknown", "command": "ls" }], "availableDecisions": ["accept", "cancel"] });
    harness.fake.push(&json!({ "id": 7, "method": "item/commandExecution/requestApproval", "params": request }));
    wait_until("la card", || harness.upserts().iter().any(|item| item.id() == "permission:7"));
    let reply = ChatCommand::ReplyPermission { id: "permission:7".to_string(), decision: PermissionDecision::Once };
    assert_eq!(harness.chat.send(reply), Ok(()));
    wait_until("la risposta al server", || harness.fake.responses().iter().any(|r| r["id"] == 7));
    assert_eq!(harness.fake.responses().last().expect("risposta")["result"], json!({ "decision": "accept" }));
    assert!(harness.upserts().iter().any(|item| matches!(
        item,
        ChatItem::Permission { id, state: PermissionState::Answered { decision: PermissionDecision::Once }, .. } if id == "permission:7"
    )));
    // Una richiesta gia' risposta, o una domanda, dalla chat non si risponde.
    let again = ChatCommand::ReplyPermission { id: "permission:7".to_string(), decision: PermissionDecision::Once };
    assert!(harness.chat.send(again).is_err());
    let question =
        json!({ "threadId": THREAD, "questions": [{ "question": "Quale?", "options": [{ "label": "A" }] }] });
    harness.fake.push(&json!({ "id": 9, "method": "item/tool/requestUserInput", "params": question }));
    wait_until("la domanda", || harness.upserts().iter().any(|item| item.id() == "question:9"));
    let answer = ChatCommand::ReplyPermission { id: "question:9".to_string(), decision: PermissionDecision::Once };
    assert!(harness.chat.send(answer).is_err());
    assert_eq!(harness.fake.responses().len(), 1);
}

#[test]
fn a_card_answered_in_the_terminal_closes_here_too() {
    let harness = Harness::ready();
    let request = json!({ "threadId": THREAD, "itemId": "f1", "reason": null, "grantRoot": null });
    harness.fake.push(&json!({ "id": 8, "method": "item/fileChange/requestApproval", "params": request }));
    wait_until("la card", || harness.upserts().iter().any(|item| item.id() == "permission:8"));
    harness.fake.push(&json!({ "method": "serverRequest/resolved", "params": { "threadId": THREAD, "requestId": 8 } }));
    wait_until("la chiusura della card", || {
        harness
            .upserts()
            .iter()
            .any(|item| matches!(item, ChatItem::Permission { state: PermissionState::Expired, .. }))
    });
    assert!(harness.fake.responses().is_empty(), "la chat non ha risposto");
}

/// Gli stati della scheda `id`, nell'ordine in cui sono arrivati.
fn question_states(harness: &Harness, id: &str) -> Vec<QuestionState> {
    let of_card = |item| match item {
        ChatItem::Question { id: found, state, .. } if found == id => Some(state),
        _ => None,
    };
    harness.upserts().into_iter().filter_map(of_card).collect()
}

/// Codex fa due domande, una con un segreto.
fn ask(harness: &Harness, id: u64) {
    let params = json!({ "threadId": THREAD, "turnId": "t1", "itemId": "q1", "isBlocking": true, "questions": [
        { "id": "db", "header": "Database", "question": "Quale?", "isOther": true, "isSecret": false,
          "options": [{ "label": "SQLite", "description": "Un file" }, { "label": "Postgres", "description": "" }] },
        { "id": "key", "header": "Chiave", "question": "La chiave?", "isOther": false, "isSecret": true, "options": null },
    ] });
    harness.fake.push(&json!({ "id": id, "method": "item/tool/requestUserInput", "params": params }));
}

fn resolve(harness: &Harness, id: u64) {
    let params = json!({ "threadId": THREAD, "requestId": id });
    harness.fake.push(&json!({ "method": "serverRequest/resolved", "params": params }));
}

/// Le risposte alle domande di `ask` nella scheda della richiesta `id`.
fn reply_to(id: u64) -> ChatCommand {
    let answer = |key: &str, selected: &[&str], text: Option<&str>| QuestionAnswer {
        key: key.to_string(),
        selected: selected.iter().map(|value| value.to_string()).collect(),
        text: text.map(str::to_string),
    };
    let answers = vec![answer("db", &["1"], None), answer("key", &[], Some("segretissimo"))];
    ChatCommand::ReplyQuestion { id: format!("question:{id}"), reply: QuestionReply::Answer { answers } }
}

#[test]
fn every_question_is_answered_from_the_chat_and_a_secret_leaves_no_trace_in_the_card() {
    let harness = Harness::ready();
    ask(&harness, 12);
    wait_until("la domanda", || !question_states(&harness, "question:12").is_empty());
    assert_eq!(harness.chat.send(reply_to(12)), Ok(()));
    wait_until("la risposta al server", || !harness.fake.responses().is_empty());
    assert_eq!(
        harness.fake.responses()[0],
        json!({ "id": 12, "result": { "answers": {
            "db": { "answers": ["Postgres"] }, "key": { "answers": ["user_note: segretissimo"] },
        } } })
    );
    let states = question_states(&harness, "question:12");
    assert!(matches!(states[..], [QuestionState::Open, QuestionState::Answered { .. }]), "{states:?}");
    assert!(!format!("{:?}", harness.events()).contains("segretissimo"));
    // La conferma del server non cambia la scheda, e la stessa risposta non parte due volte.
    resolve(&harness, 12);
    harness.barrier("dopo");
    assert!(harness.chat.send(reply_to(12)).is_err());
    assert_eq!((harness.fake.responses().len(), question_states(&harness, "question:12").len()), (1, 2));
}

#[test]
fn a_question_answered_in_the_terminal_is_no_longer_answerable_here() {
    let harness = Harness::ready();
    ask(&harness, 13);
    wait_until("la domanda", || !question_states(&harness, "question:13").is_empty());
    resolve(&harness, 13);
    wait_until("la chiusura", || question_states(&harness, "question:13").last() == Some(&QuestionState::Expired));
    assert!(harness.chat.send(reply_to(13)).is_err());
    assert!(harness.fake.responses().is_empty());
}

#[test]
fn after_a_lost_connection_only_the_requests_the_server_sends_again_can_be_answered() {
    let harness = Harness::ready();
    ask(&harness, 14);
    ask(&harness, 15);
    wait_until("le domande", || !question_states(&harness, "question:15").is_empty());
    let snapshots = harness.snapshots().len();
    harness.fake.drop_connections();
    for card in ["question:14", "question:15"] {
        wait_until("la chiusura", || question_states(&harness, card).last() == Some(&QuestionState::Expired));
    }
    wait_until("la storia riletta", || harness.snapshots().len() > snapshots);
    // Il server rimanda solo quella ancora aperta.
    ask(&harness, 15);
    wait_until("la domanda rimandata", || {
        question_states(&harness, "question:15").last() == Some(&QuestionState::Open)
    });
    assert!(harness.chat.send(reply_to(14)).is_err());
    assert_eq!(harness.chat.send(reply_to(15)), Ok(()));
    wait_until("la risposta", || harness.fake.responses().iter().any(|response| response["id"] == 15));
    assert_eq!(harness.fake.responses().len(), 1);
}

#[test]
fn an_unknown_request_is_reported_and_never_answered() {
    let harness = Harness::ready();
    let request = json!({ "id": 16, "method": "item/nuova/richiesta", "params": { "threadId": THREAD } });
    harness.fake.push(&request);
    wait_until("la domanda", || !question_states(&harness, "question:16").is_empty());
    assert_eq!(question_states(&harness, "question:16"), [QuestionState::InTerminal]);
    let warned = |item: &ChatItem| matches!(item, ChatItem::Notice { level: NoticeLevel::Warn, text, .. } if text.contains("item/nuova/richiesta"));
    assert!(harness.upserts().iter().any(warned));
    assert!(harness.chat.send(reply_to(16)).is_err());
    harness.barrier("dopo");
    assert!(harness.fake.responses().is_empty());
}

#[test]
fn interrupt_stops_the_running_turn_and_does_nothing_without_one() {
    let harness = Harness::ready();
    assert_eq!(harness.chat.send(ChatCommand::Interrupt), Ok(()));
    assert!(harness.fake.requests_to("turn/interrupt").is_empty());
    harness.turn_started("b1");
    assert_eq!(harness.chat.send(ChatCommand::Interrupt), Ok(()));
    let interrupt = harness.fake.requests_to("turn/interrupt");
    assert_eq!(interrupt.len(), 1);
    assert_eq!(interrupt[0]["params"], json!({ "threadId": THREAD, "turnId": "t1" }));
}

#[test]
fn model_effort_and_mode_apply_to_the_thread_at_once_and_to_the_next_message() {
    let harness = Harness::ready();
    assert_eq!(harness.chat.set_model("gpt-x"), Ok(()));
    assert_eq!(harness.chat.set_effort(Effort::High), Ok(()));
    assert_eq!(harness.chat.set_mode(PermissionMode::Plan), Ok(()));
    let updates = harness.fake.requests_to("thread/settings/update");
    let params: Vec<&Value> = updates.iter().map(|update| &update["params"]).collect();
    assert_eq!(params[0], &json!({ "threadId": THREAD, "model": "gpt-x" }));
    assert_eq!(params[1], &json!({ "threadId": THREAD, "effort": "high" }));
    assert_eq!(
        params[2],
        &json!({ "threadId": THREAD, "approvalPolicy": "never", "sandboxPolicy": { "type": "readOnly" } })
    );
    // I messaggi della chat portano le stesse scelte.
    assert_eq!(send(&harness, "vai"), Ok(()));
    let request = first_request(&harness, "turn/start");
    let start = &request["params"];
    assert_eq!(start["model"], "gpt-x");
    assert_eq!(start["effort"], "high");
    assert_eq!(start["approvalPolicy"], "never");
    assert_eq!(start["sandboxPolicy"], json!({ "type": "readOnly" }));
}

#[test]
fn bypass_is_chosen_at_launch_and_accept_edits_needs_the_windows_sandbox() {
    let harness = Harness::ready();
    let bypass = harness.chat.set_mode(PermissionMode::Bypass).unwrap_err();
    assert!(bypass.contains("avvio"), "{bypass}");
    let accept = harness.chat.set_mode(PermissionMode::AcceptEdits);
    if cfg!(windows) {
        // Il server finto dice che il sandbox non e' configurato.
        assert!(accept.unwrap_err().contains("sandbox"));
        assert!(harness.fake.requests_to("thread/settings/update").is_empty());
    } else {
        assert_eq!(accept, Ok(()));
    }
}

#[test]
fn choices_made_before_the_thread_exists_reach_it_when_it_appears() {
    let script = Script::new(false, true);
    let harness = Harness::open(&script);
    harness.chat.snapshot().expect("prima sincronizzazione");
    assert_eq!(harness.chat.set_model("gpt-x"), Ok(()));
    assert!(harness.fake.requests_to("thread/settings/update").is_empty());
    script.loaded.store(true, Ordering::SeqCst);
    wait_until("le scelte sul thread", || !harness.fake.requests_to("thread/settings/update").is_empty());
    let update = first_request(&harness, "thread/settings/update");
    assert_eq!(update["params"], json!({ "threadId": THREAD, "model": "gpt-x" }));
}

#[test]
fn a_thread_the_terminal_opens_later_is_followed_but_a_sub_agent_is_not() {
    let harness = Harness::open(&Script::new(false, true));
    harness.chat.snapshot().expect("prima sincronizzazione");
    let mut child = thread_json("child-1");
    child["parentThreadId"] = json!(THREAD);
    harness.fake.push(&json!({ "method": "thread/started", "params": { "thread": child } }));
    harness.fake.push(&json!({ "method": "thread/started", "params": { "thread": thread_json(THREAD) } }));
    harness.wait_for_history();
    let resumed: Vec<Value> =
        harness.fake.requests_to("thread/resume").iter().map(|request| request["params"]["threadId"].clone()).collect();
    assert!(resumed.iter().all(|id| id == THREAD), "{resumed:?}");
}

#[test]
fn a_new_conversation_in_the_terminal_replaces_the_one_shown() {
    let harness = Harness::ready();
    harness.fake.push(&json!({ "method": "thread/started", "params": { "thread": thread_json(OTHER_THREAD) } }));
    wait_until("il nuovo thread", || {
        harness.fake.requests_to("thread/resume").iter().any(|request| request["params"]["threadId"] == OTHER_THREAD)
    });
    wait_until("la nuova storia", || {
        harness.snapshots().iter().filter(|items| items.len() == HISTORY_ITEMS).count() == 2
    });
    // Fra le due c'e' la conversazione vuota del thread nuovo.
    let snapshots = harness.snapshots();
    let first_full = snapshots.iter().position(|items| !items.is_empty()).expect("la prima storia");
    assert!(snapshots[first_full..].iter().any(|items| items.is_empty()));
}

#[test]
fn after_a_lost_connection_the_chat_reconnects_and_reads_the_history_again() {
    let harness = Harness::ready();
    let before = harness.snapshots().len();
    harness.fake.drop_connections();
    wait_until("la riconnessione", || harness.fake.requests_to("initialize").len() == 2);
    wait_until("la storia riletta", || harness.snapshots().len() > before);
    assert!(harness.fake.requests_to("thread/resume").len() >= 2);
    assert_eq!(harness.fake.connections(), 2);
    assert_eq!(harness.snapshots().last().map(Vec::len), Some(HISTORY_ITEMS));
}

#[test]
fn when_the_server_ends_the_chat_says_so_and_stops() {
    let harness = Harness::ready();
    harness.server.stop();
    harness.fake.drop_connections();
    wait_until("la chiusura", || {
        harness
            .events()
            .iter()
            .any(|event| matches!(event, ChatEvent::Closed { reason: Some(reason) } if !reason.is_empty()))
    });
}

#[test]
fn a_server_that_refuses_the_token_makes_the_chat_fail_to_open() {
    let fake = FakeCodex::start("giusto", |_, _| {});
    let server = TabServer::external(Endpoint::new(fake.port, "sbagliato"));
    let chat = CodexChat::start(server, ChatSink::new(|_| {}));
    let error = chat.snapshot().unwrap_err();
    assert!(error.contains("token"), "{error}");
}

#[test]
fn a_history_too_big_for_one_message_is_read_with_fewer_turns() {
    let script = Script::new(true, true);
    script.max_turns.store(6, Ordering::SeqCst);
    let harness = Harness::open(&script);
    harness.wait_for_history();
    let limits: Vec<u64> =
        harness.fake.requests_to("thread/turns/list").iter().filter_map(|r| r["params"]["limit"].as_u64()).collect();
    assert_eq!(limits, [50, 25, 12, 6]);
}

#[test]
fn a_history_that_never_fits_ends_the_chat_with_the_reason_instead_of_reconnecting_forever() {
    let script = Script::new(true, true);
    script.max_turns.store(0, Ordering::SeqCst);
    let harness = Harness::open(&script);
    wait_until("la chiusura con il motivo", || closed_because(&harness.events(), "cronologia"));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(harness.fake.requests_to("thread/turns/list").len(), HISTORY_ATTEMPTS as usize);
    assert!(harness.snapshots().iter().all(|items| items.is_empty()));
}

#[test]
fn a_resume_the_server_keeps_refusing_ends_the_chat_with_the_reason() {
    let script = Script::new(true, true);
    script.resume_refused.store(true, Ordering::SeqCst);
    let harness = Harness::open(&script);
    wait_until("la chiusura con il motivo", || closed_because(&harness.events(), "riprendere"));
    assert_eq!(harness.fake.requests_to("thread/resume").len(), HISTORY_ATTEMPTS as usize);
    // Senza rollout invece si riprova senza fine: e' lo stato normale prima del primo messaggio.
    let waiting = Harness::open(&Script::new(true, false));
    wait_until("molti tentativi", || waiting.fake.requests_to("thread/resume").len() > HISTORY_ATTEMPTS as usize);
    assert!(!closed_because(&waiting.events(), ""));
}

#[test]
fn a_server_slow_to_start_is_waited_for_and_one_that_never_answers_is_reported() {
    let fake = FakeCodex::start("tok", |_, _| {});
    let server = TabServer::starting(fake.endpoint());
    let chat = CodexChat::start(Arc::clone(&server), ChatSink::new(|_| {}));
    // Piu' di un tentativo (il primo scade dopo `READY_TIMEOUT`) e poi il server e' pronto.
    std::thread::sleep(Duration::from_millis(350));
    server.finish_starting();
    assert_eq!(chat.snapshot(), Ok(Vec::new()));

    let never = TabServer::starting(Endpoint::new(1, "tok"));
    never.set_stderr_tail("error: cannot bind");
    let chat = CodexChat::start(never, ChatSink::new(|_| {}));
    let error = chat.snapshot().unwrap_err();
    assert!(error.contains("non e' partito in tempo") && error.contains("cannot bind"), "{error}");
}

fn attachment(name: &str, mime: &str) -> OutgoingAttachment {
    OutgoingAttachment {
        name: name.to_string(),
        mime: mime.to_string(),
        host_path: PathBuf::from(format!("C:/sessione/{name}")),
        line: format!("C:/sessione/{name} - {name} ({mime}, 3 bytes)"),
    }
}

#[test]
fn images_go_to_the_model_as_files_and_the_rest_as_paths_in_the_text() {
    let harness = Harness::ready();
    let message = OutgoingMessage {
        text: "guarda".to_string(),
        attachments: vec![attachment("shot.png", "image/png"), attachment("log.txt", "text/plain")],
    };
    assert_eq!(harness.chat.send_message(message), Ok(()));
    let request = first_request(&harness, "turn/start");
    let input = &request["params"]["input"];
    let text = input[0]["text"].as_str().expect("testo");
    assert!(text.starts_with("guarda\n\n") && text.contains(ATTACHMENTS_HEADER), "{text}");
    assert!(text.contains("log.txt") && !text.contains("shot.png"), "{text}");
    assert_eq!(input[1], json!({ "type": "localImage", "path": "C:/sessione/shot.png" }));
    assert_eq!(input.as_array().map(Vec::len), Some(2));
}

#[test]
fn a_model_without_image_input_gets_the_images_as_paths_too() {
    let harness = Harness::ready();
    assert_eq!(harness.chat.set_model("hidden-model"), Ok(()));
    let message =
        OutgoingMessage { text: "guarda".to_string(), attachments: vec![attachment("shot.png", "image/png")] };
    assert_eq!(harness.chat.send_message(message), Ok(()));
    let request = first_request(&harness, "turn/start");
    let input = &request["params"]["input"];
    assert_eq!(input.as_array().map(Vec::len), Some(1));
    assert!(input[0]["text"].as_str().expect("testo").contains("shot.png"));
}

#[test]
fn a_message_with_only_an_image_still_shows_and_sends() {
    let harness = Harness::ready();
    let message = OutgoingMessage { text: String::new(), attachments: vec![attachment("shot.png", "image/png")] };
    assert_eq!(harness.chat.send_message(message), Ok(()));
    let request = first_request(&harness, "turn/start");
    let input = &request["params"]["input"];
    assert_eq!(input, &json!([{ "type": "localImage", "path": "C:/sessione/shot.png" }]));
    assert!(harness.upserts().iter().any(|item| matches!(item, ChatItem::User { text, .. } if text == "[immagine]")));
}
