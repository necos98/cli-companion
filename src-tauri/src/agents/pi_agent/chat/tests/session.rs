//! La chat di Pi su un ponte vero (`tests/relay.rs`): collegamento all'`hello`,
//! storia ed eventi dal vivo, comandi verso l'estensione, ponte perso e ritrovato.

use super::relay::Bridge;
use super::wait_until;
use crate::agents::pi_agent::chat::protocol::{abort_line, send_line, ATTACH, COMMAND_LINE_MAX, DETACH, SEND_TEXT_MAX};
use crate::agents::pi_agent::chat::session::PiChat;
use crate::agents::{ChatSession, ChatSink};
use crate::chat::outgoing::{OutgoingAttachment, ATTACHMENTS_HEADER};
use crate::chat::{
    ChatCommand, ChatEvent, ChatItem, ChatOrigin, NoticeLevel, OutgoingMessage, PermissionDecision, QuestionReply,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Events = Arc<Mutex<Vec<ChatEvent>>>;

/// Una chat che raccoglie gli eventi emessi; l'avviso "Pi non risponde" scatta dopo `after`.
fn chat_with(after: Duration) -> (PiChat, Events) {
    let events: Events = Arc::default();
    let sink = {
        let events = Arc::clone(&events);
        ChatSink::new(move |event| events.lock().unwrap().push(event))
    };
    (PiChat::with_patience(sink, after), events)
}

/// Una chat con tutto il tempo per aspettare il ponte.
fn chat() -> (PiChat, Events) {
    chat_with(Duration::from_secs(60))
}

/// L'ultimo `Snapshot` ricevuto, se c'e'.
fn snapshot_items(events: &Events) -> Option<Vec<ChatItem>> {
    events.lock().unwrap().iter().rev().find_map(|event| match event {
        ChatEvent::Snapshot { items } => Some(items.clone()),
        _ => None,
    })
}

/// E' stato emesso un avviso di quel livello?
fn has_notice(events: &Events, wanted: NoticeLevel) -> bool {
    let events = events.lock().unwrap();
    events.iter().any(|event| match event {
        ChatEvent::Upsert { item: ChatItem::Notice { level, .. } } => *level == wanted,
        _ => false,
    })
}

/// Gli id dei messaggi dell'utente emessi, in ordine (un `Upsert` per riga).
fn user_ids(events: &Events) -> Vec<String> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|event| match event {
            ChatEvent::Upsert { item: ChatItem::User { id, .. } } => Some(id.clone()),
            _ => None,
        })
        .collect()
}

/// Il testo dell'ultimo upsert della risposta `id`, se c'e'.
fn assistant_text(events: &Events, id: &str) -> Option<String> {
    let events = events.lock().unwrap();
    events.iter().rev().find_map(|event| match event {
        ChatEvent::Upsert { item: ChatItem::Assistant { id: found, text, .. } } if found == id => Some(text.clone()),
        _ => None,
    })
}

/// Collega la chat al ponte (come farebbe l'hub con l'`hello`) e aspetta l'`attach`.
fn link(bridge: &Bridge, chat: &PiChat) {
    chat.on_frame(&bridge.hello());
    wait_until("attach", || bridge.out.count(ATTACH) == 1);
}

fn send(chat: &PiChat, text: &str) -> Result<(), String> {
    chat.send(ChatCommand::Send { text: text.to_string() })
}

#[test]
fn the_chat_links_on_the_hello_mirrors_history_and_live_events_and_sends_commands() {
    let mut bridge = Bridge::start();
    let (chat, events) = chat();
    // Prima del collegamento la chat dice che si sta collegando.
    let waiting = chat.snapshot().unwrap();
    let [ChatItem::Notice { level, .. }] = waiting.as_slice() else { panic!("atteso un avviso: {waiting:?}") };
    assert_eq!(*level, NoticeLevel::Info);
    link(&bridge, &chat);

    bridge.emit(r#"{"t":"hist_begin"}"#);
    bridge.emit(r#"{"t":"hist","m":{"role":"user","ts":100,"text":"ciao"}}"#);
    bridge.emit(r#"{"t":"hist_end","busy":false}"#);
    wait_until("storia", || snapshot_items(&events).is_some());
    let items = snapshot_items(&events).unwrap();
    let [ChatItem::User { id, text, .. }] = items.as_slice() else { panic!("attesa una riga: {items:?}") };
    assert_eq!((id.as_str(), text.as_str()), ("user:100", "ciao"));

    bridge.emit(r#"{"t":"delta","ts":200,"i":0,"k":"text","d":"Salve"}"#);
    wait_until("testo dal vivo", || assistant_text(&events, "text:200:0").as_deref() == Some("Salve"));

    send(&chat, "  ciao  ").unwrap();
    chat.send(ChatCommand::Interrupt).unwrap();
    wait_until("comandi", || bridge.out.count(&abort_line()) == 1);
    assert_eq!(bridge.out.lines(), [ATTACH.to_string(), send_line("ciao"), abort_line()]);

    chat.close();
    wait_until("detach", || bridge.out.count(DETACH) == 1);
    assert!(send(&chat, "ancora").is_err(), "dopo la chiusura non si invia");
    bridge.finish();
}

#[test]
fn a_sent_message_appears_immediately_and_the_echo_replaces_it_without_duplication() {
    let mut bridge = Bridge::start();
    let (chat, events) = chat();
    link(&bridge, &chat);

    assert!(user_ids(&events).is_empty());
    send(&chat, "ciao").unwrap();
    assert_eq!(user_ids(&events), ["user:local:1"], "l'anteprima arriva subito");

    bridge.emit(r#"{"t":"msg_start","m":{"role":"user","ts":123,"text":"ciao","origin":"chat"}}"#);
    wait_until("eco sostituita", || user_ids(&events).len() == 2);
    assert_eq!(user_ids(&events), ["user:local:1", "user:local:1"], "l'eco riusa l'id e non duplica");

    let last_user = {
        let events = events.lock().unwrap();
        events
            .iter()
            .rev()
            .find_map(|event| match event {
                ChatEvent::Upsert { item: ChatItem::User { id, text, origin, .. } } => {
                    Some((id.clone(), text.clone(), *origin))
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(last_user, ("user:local:1".to_string(), "ciao".to_string(), ChatOrigin::Chat));

    chat.close();
    bridge.finish();
}

#[test]
fn commands_before_the_link_or_with_bad_content_are_refused_with_a_reason() {
    let (chat, _events) = chat();
    assert!(!chat.ready_to_send());
    let unlinked = send(&chat, "ciao").unwrap_err();
    assert!(unlinked.contains("non e' ancora collegato"), "{unlinked}");
    assert!(chat.send(ChatCommand::Interrupt).unwrap_err().contains("non e' ancora collegato"));
    assert_eq!(send(&chat, "   ").unwrap_err(), "Il messaggio e' vuoto");
    let too_long = send(&chat, &"x".repeat(SEND_TEXT_MAX + 1)).unwrap_err();
    assert!(too_long.contains("troppo lungo"), "{too_long}");
    let permission = chat.send(ChatCommand::ReplyPermission { id: "p".into(), decision: PermissionDecision::Once });
    assert!(permission.unwrap_err().contains("permessi"));
}

#[test]
fn the_largest_message_full_of_escapes_still_reaches_the_extension() {
    let mut bridge = Bridge::start();
    let (chat, _events) = chat();
    link(&bridge, &chat);
    assert!(chat.ready_to_send());
    // Ogni carattere di controllo diventa 6 byte in JSON: la riga supera di molto i vecchi 64 KiB.
    let heavy = "\x01".repeat(SEND_TEXT_MAX);
    let line = send_line(&heavy);
    assert!(line.len() > 64 * 1024 && line.len() <= COMMAND_LINE_MAX, "{}", line.len());
    send(&chat, &heavy).unwrap();
    wait_until("messaggio pesante", || bridge.out.count(&line) == 1);
    chat.close();
    bridge.finish();
}

#[test]
fn attachments_reach_pi_as_paths_after_the_text() {
    let mut bridge = Bridge::start();
    let (chat, _events) = chat();
    link(&bridge, &chat);
    let attachment = OutgoingAttachment {
        name: "a.png".to_string(),
        mime: "image/png".to_string(),
        host_path: PathBuf::from("a.png"),
        line: "/tmp/a.png \u{2014} a.png (image/png, 3 bytes)".to_string(),
    };
    chat.send_message(OutgoingMessage { text: "Guarda".to_string(), attachments: vec![attachment] }).unwrap();
    wait_until("messaggio", || bridge.out.lines().len() == 2);
    let command: Value = serde_json::from_str(&bridge.out.lines()[1]).unwrap();
    let text = command["text"].as_str().unwrap();
    assert_eq!(command["t"], "send");
    assert!(text.starts_with("Guarda\n\n"), "{text}");
    assert!(text.contains(ATTACHMENTS_HEADER) && text.contains("/tmp/a.png"), "{text}");
    bridge.finish();
}

#[test]
fn a_second_hello_a_malformed_frame_or_a_closed_chat_do_not_link_again() {
    let mut bridge = Bridge::start();
    let (chat, _events) = chat();
    link(&bridge, &chat);
    chat.on_frame(&bridge.hello());
    chat.on_frame(&json!({ "k": "hello", "port": 0, "key": "x" }));
    chat.on_frame(&json!({ "k": "altro" }));
    chat.on_frame(&json!("non un oggetto"));
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(bridge.out.count(ATTACH), 1);

    chat.close();
    wait_until("detach", || bridge.out.count(DETACH) == 1);
    chat.on_frame(&bridge.hello());
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(bridge.out.count(ATTACH), 1, "una chat chiusa non si ricollega");
    bridge.finish();
}

#[test]
fn a_lost_bridge_is_reported_and_the_next_one_relinks_with_a_fresh_history() {
    let mut first = Bridge::start();
    let (chat, events) = chat();
    link(&first, &chat);
    first.finish();
    wait_until("avviso di collegamento perso", || has_notice(&events, NoticeLevel::Warn));
    assert!(chat.send(ChatCommand::Interrupt).is_err());

    let mut second = Bridge::start();
    link(&second, &chat);
    second.emit(r#"{"t":"hist_begin"}"#);
    second.emit(r#"{"t":"hist","m":{"role":"user","ts":7,"text":"nuova sessione"}}"#);
    second.emit(r#"{"t":"hist_end","busy":false}"#);
    wait_until("storia della nuova sessione", || snapshot_items(&events).is_some());
    let items = snapshot_items(&events).unwrap();
    let [ChatItem::User { id, .. }] = items.as_slice() else { panic!("attesa una riga: {items:?}") };
    assert_eq!(id, "user:7");
    send(&chat, "ciao").unwrap();
    wait_until("comando al nuovo ponte", || second.out.count(&send_line("ciao")) == 1);
    second.finish();
}

/// Una riga per evento sulle domande: l'id della scheda apparsa, o `-id` se tolta.
fn question_steps(events: &Events) -> Vec<String> {
    let step = |event: &ChatEvent| match event {
        ChatEvent::Upsert { item: item @ ChatItem::Question { .. } } => Some(item.id().to_string()),
        ChatEvent::Remove { id } if id.starts_with("question:") => Some(format!("-{id}")),
        _ => None,
    };
    events.lock().unwrap().iter().filter_map(step).collect()
}

#[test]
fn a_dialog_is_shown_until_it_ends_and_a_lost_bridge_leaves_no_card_behind() {
    let mut bridge = Bridge::start();
    let (chat, events) = chat();
    link(&bridge, &chat);
    bridge.emit(r#"{"t":"prompt","title":"Scegli"}"#);
    bridge.emit(r#"{"t":"prompt_end"}"#);
    bridge.emit(r#"{"t":"prompt","title":"Confermi?"}"#);
    wait_until("i dialoghi", || question_steps(&events).len() == 3);
    let answer = ChatCommand::ReplyQuestion { id: "question:2".to_string(), reply: QuestionReply::Cancel };
    assert!(chat.send(answer).unwrap_err().contains("riquadro del terminale"));
    bridge.finish();
    wait_until("avviso di collegamento perso", || has_notice(&events, NoticeLevel::Warn));
    assert_eq!(question_steps(&events), ["question:1", "-question:1", "question:2", "-question:2"]);
}

#[test]
fn the_chat_warns_when_no_bridge_shows_up_unless_it_was_closed_first() {
    let (_chat, events) = chat_with(Duration::from_millis(30));
    wait_until("avviso", || has_notice(&events, NoticeLevel::Warn));

    let (closed, quiet) = chat_with(Duration::from_millis(30));
    closed.close();
    std::thread::sleep(Duration::from_millis(150));
    assert!(quiet.lock().unwrap().is_empty(), "una chat chiusa non dice nulla");
}
