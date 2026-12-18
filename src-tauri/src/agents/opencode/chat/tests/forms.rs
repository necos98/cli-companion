//! I moduli del server: i campi come li dichiara l'OpenAPI, la risposta che il server aspetta, e
//! come si chiudono da una parte o dall'altra.

use super::super::forms::OpenForm;
use super::super::mapping::Conversation;
use super::super::server::TabServer;
use super::super::session::OpenCodeChat;
use super::fake_server::{FakeServer, Recorded, Reply};
use super::{apply_json, kinds};
use crate::agents::{ChatSession, ChatSink};
use crate::chat::{
    ChatCommand, ChatEvent, ChatItem, NoticeLevel, QuestionAnswer, QuestionInput, QuestionKind, QuestionReply,
    QuestionState, TextFormat,
};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const FORMS: &str = "/api/session/ses_1/form";
const CARD: &str = "question:frm_1";

/// Un modulo con un campo per ogni tipo che la chat gestisce.
fn form() -> Value {
    json!({ "id": "frm_1", "sessionID": "ses_1", "title": "Configura il progetto", "metadata": { "kind": "question" },
        "fields": [
            { "key": "name", "type": "string", "title": "Nome", "required": true, "minLength": 2, "placeholder": "demo" },
            { "key": "db", "type": "string", "title": "Database", "description": "Quale database?", "custom": true,
              "default": "pg", "options": [
                { "value": "lite", "label": "SQLite", "description": "Un file" }, { "value": "pg", "label": "Postgres" }] },
            { "key": "extras", "type": "multiselect", "minItems": 1, "options": [
                { "value": "ci", "label": "CI" }, { "value": "docs", "label": "Documentazione" }] },
            { "key": "port", "type": "integer", "minimum": 1, "maximum": 65535.0, "default": 8080 },
            { "key": "ratio", "type": "number" },
            { "key": "public", "type": "boolean", "default": false, "when": [], "hidden": false },
            { "key": "from", "type": "string", "format": "date" },
            { "key": "apiKey", "type": "string", "title": "Chiave", "default": "vecchia" },
        ] })
}

fn answer(key: &str, selected: &[&str], text: Option<&str>) -> QuestionAnswer {
    let selected = selected.iter().map(|value| value.to_string()).collect();
    QuestionAnswer { key: key.to_string(), selected, text: text.map(str::to_string) }
}

fn every_answer() -> QuestionReply {
    let answers = vec![
        answer("name", &[], Some("demo")),
        answer("db", &[], Some("MariaDB")),
        answer("extras", &["0", "1"], None),
        answer("port", &[], Some("3000")),
        answer("ratio", &[], Some("0.5")),
        answer("public", &["0"], None),
        answer("from", &[], Some("2026-01-31")),
        answer("apiKey", &[], Some("segretissima")),
    ];
    QuestionReply::Answer { answers }
}

fn every_value() -> Value {
    json!({ "answer": { "name": "demo", "db": "MariaDB", "extras": ["ci", "docs"], "port": 3000, "ratio": 0.5,
        "public": true, "from": "2026-01-31", "apiKey": "segretissima" } })
}

// --- lettura ---

#[test]
fn every_field_is_read_with_its_declared_type() {
    let open = OpenForm::read(&form()).expect("modulo gestito");
    let request = &open.request;
    assert_eq!((request.ask, request.body.as_deref()), (QuestionKind::Form, Some("Configura il progetto")));
    let field = |key: &str| request.fields.iter().find(|field| field.key == key).unwrap();
    assert_eq!(field("name").input, QuestionInput::Text { min_length: Some(2), max_length: None, format: None });
    assert!(field("name").required && !field("db").required);
    assert!(matches!(&field("db").input,
        QuestionInput::Choice { options, multiple: false, free_text: true } if options.len() == 2));
    assert!(matches!(&field("extras").input,
        QuestionInput::Choice { options, multiple: true, free_text: false } if options.len() == 2));
    assert_eq!(field("port").input, QuestionInput::Number { integer: true, min: Some(1), max: Some(65535) });
    assert_eq!(field("ratio").input, QuestionInput::Number { integer: false, min: None, max: None });
    let date = QuestionInput::Text { min_length: None, max_length: None, format: Some(TextFormat::Date) };
    assert_eq!(field("from").input, date);
    assert_eq!((field("db").title.as_deref(), field("db").prompt.as_str()), (Some("Database"), "Quale database?"));
    assert_eq!((field("ratio").title.as_deref(), field("ratio").prompt.as_str()), (None, "ratio"));
    let initial: Vec<_> =
        ["db", "port", "public", "apiKey"].map(|key| field(key).initial.clone()).into_iter().collect();
    // Di un segreto non si mostra nemmeno il valore proposto.
    assert_eq!(initial, [Some("1".to_string()), Some("8080".to_string()), Some("1".to_string()), None]);
    assert!(field("apiKey").secret && !field("name").secret);
}

#[test]
fn the_answer_has_one_value_per_field_with_its_type() {
    let open = OpenForm::read(&form()).unwrap();
    let QuestionReply::Answer { answers } = every_answer() else { panic!() };
    assert_eq!(open.answer(&answers).map(Value::from), Some(every_value()["answer"].clone()));
    // Un campo lasciato vuoto non si manda, uno che non esiste non si accetta.
    assert_eq!(open.answer(&answers[..1]).map(Value::from), Some(json!({ "name": "demo" })));
    assert_eq!(open.answer(&[answer("altro", &[], Some("x"))]), None);
}

#[test]
fn a_form_with_a_field_the_chat_cannot_handle_is_not_read() {
    let options =
        json!([{ "value": "a", "label": "A" }, { "value": "b", "label": "B" }, { "value": "c", "label": "C" }]);
    for field in [
        json!({ "key": "k", "type": "external", "url": "https://example.com/login" }),
        json!({ "key": "k", "type": "futuro" }),
        json!({ "key": "k", "type": "string", "hidden": true }),
        json!({ "key": "k", "type": "string", "when": [{ "key": "name", "op": "eq", "value": "x" }] }),
        json!({ "key": "k", "type": "string", "pattern": "^a+$" }),
        json!({ "key": "k", "type": "string", "format": "date-time" }),
        json!({ "key": "k", "type": "string", "vincolo": 1 }),
        json!({ "key": "k", "type": "string", "options": [] }),
        json!({ "key": "k", "type": "string", "options": options, "custom": true, "maxLength": 3 }),
        json!({ "key": "k", "type": "multiselect" }),
        json!({ "key": "k", "type": "multiselect", "options": options, "minItems": 2 }),
        json!({ "key": "k", "type": "multiselect", "options": options, "maxItems": 2 }),
        json!({ "key": "k", "type": "multiselect", "options": options, "maxItems": 3, "custom": true }),
        json!({ "key": "k", "type": "number", "maximum": "Infinity" }),
        json!({ "key": "k", "type": "integer", "minimum": 0.5 }),
        json!({ "type": "string" }),
    ] {
        let form = json!({ "id": "frm_1", "title": "T", "fields": [{ "key": "name", "type": "string" }, field] });
        assert!(OpenForm::read(&form).is_none(), "{form}");
    }
    for form in [
        json!({}),
        json!({ "id": "frm_1", "title": "T", "fields": [] }),
        json!({ "id": "../frm", "title": "T", "fields": [{ "key": "name", "type": "string" }] }),
    ] {
        assert!(OpenForm::read(&form).is_none(), "{form}");
    }
}

// --- eventi ---

fn event(kind: &str, data: Value) -> String {
    json!({ "type": kind, "data": data }).to_string()
}

fn created(form: &Value) -> String {
    event("form.created", json!({ "form": form }))
}

fn states(events: &[ChatEvent], card: &str) -> Vec<QuestionState> {
    let state = |event: &ChatEvent| match event {
        ChatEvent::Upsert { item: ChatItem::Question { id, state, .. } } if id == card => Some(state.clone()),
        _ => None,
    };
    events.iter().filter_map(state).collect()
}

#[test]
fn a_form_closed_elsewhere_closes_its_card_and_never_shows_the_answers() {
    for (kind, data) in [
        ("form.replied", json!({ "id": "frm_1", "sessionID": "ses_1", "answer": { "apiKey": "segretissima" } })),
        ("form.cancelled", json!({ "id": "frm_1", "sessionID": "ses_1" })),
    ] {
        let mut conversation = Conversation::new("ses_1");
        assert_eq!(states(&apply_json(&mut conversation, &created(&form())), CARD), [QuestionState::Open]);
        let events = apply_json(&mut conversation, &event(kind, data));
        assert_eq!(states(&events, CARD), [QuestionState::Expired]);
        assert!(!format!("{events:?}").contains("segretissima"));
        assert!(conversation.open_form(CARD).is_none());
    }
}

#[test]
fn a_form_of_another_session_is_ignored_and_one_for_the_terminal_disappears_when_it_is_closed() {
    let mut conversation = Conversation::new("ses_1");
    let mut foreign = form();
    foreign["sessionID"] = json!("ses_2");
    assert!(apply_json(&mut conversation, &created(&foreign)).is_empty());

    let external = json!({ "id": "frm_2", "sessionID": "ses_1", "title": "Accedi",
        "fields": [{ "key": "login", "type": "external", "url": "https://example.com/login" }] });
    apply_json(&mut conversation, &created(&external));
    let [ChatItem::Question { request, state: QuestionState::InTerminal, .. }] = &conversation.items()[..] else {
        panic!("{:?}", conversation.items())
    };
    assert_eq!(request.fields[0].prompt, "Accedi\nhttps://example.com/login");
    apply_json(&mut conversation, &event("form.cancelled", json!({ "id": "frm_2", "sessionID": "ses_1" })));
    assert!(conversation.items().is_empty());
}

#[test]
fn the_end_of_the_turn_closes_an_open_form_and_keeps_an_answered_one() {
    let mut conversation = Conversation::new("ses_1");
    apply_json(&mut conversation, &created(&form()));
    let open = conversation.open_form(CARD).unwrap();
    conversation.form_answered(CARD, &open, &every_answer());
    let mut second = form();
    second["id"] = json!("frm_2");
    apply_json(&mut conversation, &created(&second));
    let ended = event("session.execution.succeeded", json!({ "sessionID": "ses_1" }));
    let events = apply_json(&mut conversation, &ended);
    assert_eq!(states(&events, "question:frm_2"), [QuestionState::Expired]);
    assert!(states(&events, CARD).is_empty());
    let Some(ChatItem::Question { state: QuestionState::Answered { reply }, .. }) =
        conversation.items().into_iter().find(|item| item.id() == CARD)
    else {
        panic!("la risposta resta")
    };
    assert!(!format!("{reply:?}").contains("segretissima"));
}

#[test]
fn an_unknown_request_is_reported_and_left_to_the_terminal() {
    let mut conversation = Conversation::new("ses_1");
    apply_json(&mut conversation, &event("consent.asked", json!({ "id": "c1", "sessionID": "ses_1" })));
    let items = conversation.items();
    assert!(
        matches!(&items[0], ChatItem::Notice { level: NoticeLevel::Warn, text, .. } if text.contains("consent.asked"))
    );
    assert!(items[1].is_left_to_terminal() && items[1].id() == "question:c1", "{items:?}");
    apply_json(&mut conversation, &event("consent.replied", json!({ "id": "c1", "sessionID": "ses_1" })));
    assert_eq!(kinds(&conversation.items()), ["notice"]);
}

// --- con il server finto ---

struct Harness {
    chat: OpenCodeChat,
    fake: FakeServer,
    seen: Arc<Mutex<Vec<ChatEvent>>>,
    arrived: Receiver<()>,
    _server: Arc<TabServer>,
}

/// Una chat su un server con la storia vuota; `forms` risponde alle rotte dei moduli, `stream(n)`
/// all'n-esima connessione agli eventi.
fn harness(
    forms: impl Fn(&Recorded) -> Reply + Send + Sync + 'static,
    stream: impl Fn(usize) -> Reply + Send + Sync + 'static,
) -> Harness {
    let connections = Mutex::new(0);
    let fake = FakeServer::start(move |request| match request.path.as_str() {
        "/api/event" => {
            let mut connections = connections.lock().unwrap();
            *connections += 1;
            stream(*connections - 1)
        }
        "/api/session/ses_1/message" => Reply::Json(200, "[]".to_string()),
        path if path.starts_with(FORMS) => forms(request),
        _ => Reply::Json(404, "{}".to_string()),
    });
    let seen: Arc<Mutex<Vec<ChatEvent>>> = Arc::default();
    let (tell, arrived) = channel();
    let sink = {
        let seen = Arc::clone(&seen);
        ChatSink::new(move |event| {
            seen.lock().unwrap().push(event);
            let _ = tell.send(());
        })
    };
    let server = TabServer::external(fake.endpoint("pw"));
    let chat = OpenCodeChat::start(Arc::clone(&server), "ses_1".to_string(), sink);
    Harness { chat, fake, seen, arrived, _server: server }
}

impl Harness {
    fn events(&self) -> Vec<ChatEvent> {
        self.seen.lock().unwrap().clone()
    }

    fn wait(&self, condition: impl Fn(&[ChatEvent]) -> bool) {
        while !condition(&self.events()) {
            self.arrived.recv_timeout(Duration::from_secs(10)).expect("evento atteso non arrivato");
        }
    }

    fn reply(&self, reply: QuestionReply) -> Result<(), String> {
        self.chat.send(ChatCommand::ReplyQuestion { id: CARD.to_string(), reply })
    }
}

fn pending() -> Reply {
    Reply::Json(200, json!({ "data": [form()] }).to_string())
}

fn no_content() -> Reply {
    Reply::Raw("HTTP/1.1 204 No Content\r\n\r\n".to_string())
}

fn quiet(_: usize) -> Reply {
    Reply::EventsThenHold(Vec::new())
}

fn is_open(items: &[ChatItem]) -> bool {
    matches!(items, [ChatItem::Question { id, state: QuestionState::Open, .. }] if id == CARD)
}

#[test]
fn a_form_opened_before_the_chat_is_shown_and_completed_from_here() {
    let harness = harness(|request| if request.method == "GET" { pending() } else { no_content() }, quiet);
    assert!(is_open(&harness.chat.snapshot().unwrap()));
    assert_eq!(harness.reply(every_answer()), Ok(()));
    let sent = harness.fake.requests_to("POST", &format!("{FORMS}/frm_1/reply"));
    assert_eq!(sent.len(), 1);
    assert_eq!(serde_json::from_str::<Value>(&sent[0].body).unwrap(), every_value());
    assert!(matches!(states(&harness.events(), CARD)[..], [QuestionState::Answered { .. }]));
    assert!(!format!("{:?}", harness.events()).contains("segretissima"));
    // La stessa risposta non parte due volte.
    assert!(harness.reply(every_answer()).is_err());
    assert_eq!(harness.fake.requests_to("POST", &format!("{FORMS}/frm_1/reply")).len(), 1);
    harness.chat.close();
}

#[test]
fn a_refused_form_is_cancelled_on_the_server() {
    for reply in [QuestionReply::Decline { note: None }, QuestionReply::Cancel] {
        let harness = harness(|request| if request.method == "GET" { pending() } else { no_content() }, quiet);
        harness.chat.snapshot().unwrap();
        assert_eq!(harness.reply(reply.clone()), Ok(()));
        assert_eq!(harness.fake.requests_to("DELETE", &format!("{FORMS}/frm_1")).len(), 1);
        assert_eq!(states(&harness.events(), CARD), [QuestionState::Answered { reply }]);
        harness.chat.close();
    }
}

#[test]
fn a_reply_the_server_does_not_take_says_why_and_leaves_the_card_in_the_right_state() {
    let gone = r#"{"_tag":"FormNotFoundError","message":"x"}"#;
    for (status, body, left) in [
        // Un valore rifiutato si puo' correggere.
        (400, r#"{"_tag":"FormInvalidAnswerError"}"#, None),
        (500, "{}", None),
        (409, r#"{"_tag":"FormAlreadySettledError"}"#, Some(QuestionState::Expired)),
        (404, gone, Some(QuestionState::Expired)),
        // Una rotta che non c'e': si risponde dal terminale.
        (404, "", Some(QuestionState::InTerminal)),
        (405, "", Some(QuestionState::InTerminal)),
    ] {
        let forms = move |request: &Recorded| match request.method.as_str() {
            "GET" => pending(),
            _ => Reply::Json(status, body.to_string()),
        };
        let harness = harness(forms, quiet);
        harness.chat.snapshot().unwrap();
        let error = harness.reply(every_answer()).unwrap_err();
        assert!(!error.contains("segretissima"), "{error}");
        assert_eq!(states(&harness.events(), CARD), Vec::from_iter(left.clone()), "{status}");
        assert!(harness.reply(every_answer()).is_err());
        let sent = harness.fake.requests_to("POST", &format!("{FORMS}/frm_1/reply")).len();
        assert_eq!(sent, if left.is_some() { 1 } else { 2 }, "{status}: una scheda aperta si puo' ritentare");
        harness.chat.close();
    }
}

#[test]
fn a_server_without_the_form_route_leaves_the_questions_to_the_terminal() {
    let stream = |_| Reply::EventsThenHold(vec![format!("data: {}\n\n", created(&form()))]);
    let harness = harness(|_| Reply::Json(404, String::new()), stream);
    harness.chat.snapshot().unwrap();
    harness.wait(|seen| !states(seen, CARD).is_empty());
    assert_eq!(states(&harness.events(), CARD), [QuestionState::InTerminal]);
    assert!(harness.reply(every_answer()).is_err());
    harness.chat.close();
}

#[test]
fn after_a_reconnection_only_the_forms_still_open_remain() {
    // Alla prima lettura c'e' un modulo, poi qualcuno risponde mentre la chat e' scollegata.
    let reads = Mutex::new(0);
    let forms = move |_: &Recorded| {
        let mut reads = reads.lock().unwrap();
        *reads += 1;
        if *reads == 1 {
            pending()
        } else {
            Reply::Json(200, r#"{"data":[]}"#.to_string())
        }
    };
    let harness = harness(forms, |attempt| if attempt == 0 { Reply::Events(Vec::new()) } else { quiet(attempt) });
    let is_snapshot = |event: &ChatEvent| matches!(event, ChatEvent::Snapshot { .. });
    harness.chat.snapshot().unwrap();
    harness.wait(|seen| seen.iter().any(is_snapshot));
    assert!(harness.chat.snapshot().unwrap().is_empty());
    assert!(harness.reply(every_answer()).is_err());
    assert!(harness.fake.requests_to("POST", &format!("{FORMS}/frm_1/reply")).is_empty());
    harness.chat.close();
}

#[test]
fn a_chat_that_ends_leaves_no_open_card() {
    let harness = harness(|_| pending(), |_| Reply::Events(Vec::new()));
    harness._server.stop();
    harness.chat.snapshot().unwrap();
    harness.wait(|seen| seen.iter().any(|event| matches!(event, ChatEvent::Closed { .. })));
    assert_eq!(states(&harness.events(), CARD), [QuestionState::Expired]);
}
