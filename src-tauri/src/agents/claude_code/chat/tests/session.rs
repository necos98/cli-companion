//! La sessione: invio e interruzione verso un terminale finto, frame in
//! ingresso, storia dal transcript. Nessuna attesa: l'orologio e' un parametro.

use super::{frame_of, upserts};
use crate::agents::claude_code::chat::session::ClaudeChat;
use crate::agents::{ChatContext, ChatSession, ChatSink, TerminalInput};
use crate::chat::{ChatCommand, ChatEvent, ChatItem, ChatOrigin, NoticeLevel, ToolStatus};
use crate::platform::Target;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Un terminale che registra cio' che gli si scrive.
#[derive(Default)]
struct FakeTerminal {
    writes: Mutex<Vec<Vec<u8>>>,
    deferred: Mutex<Vec<(Duration, Vec<u8>)>>,
    fail: Mutex<bool>,
}

impl TerminalInput for FakeTerminal {
    fn write(&self, data: &[u8]) -> Result<(), String> {
        if *self.fail.lock().unwrap() {
            return Err("pty chiuso".to_string());
        }
        self.writes.lock().unwrap().push(data.to_vec());
        Ok(())
    }

    fn write_after(&self, delay: Duration, data: Vec<u8>) {
        self.deferred.lock().unwrap().push((delay, data));
    }
}

struct Fixture {
    chat: ClaudeChat,
    terminal: Arc<FakeTerminal>,
    events: Arc<Mutex<Vec<ChatEvent>>>,
}

fn open(transcript_path: Option<&str>) -> Fixture {
    let terminal = Arc::new(FakeTerminal::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = {
        let events = Arc::clone(&events);
        ChatSink::new(move |event| events.lock().unwrap().push(event))
    };
    let ctx = ChatContext {
        tab_id: "tab-1".to_string(),
        target: Target::Windows,
        transcript_path: transcript_path.map(str::to_string),
        terminal: Arc::clone(&terminal) as Arc<dyn TerminalInput>,
    };
    Fixture { chat: ClaudeChat::new(ctx, sink), terminal, events }
}

impl Fixture {
    fn send(&self, text: &str) -> Result<(), String> {
        self.chat.send(ChatCommand::Send { text: text.to_string() })
    }

    fn frame(&self, event: &str, fields: Value) {
        let wire = serde_json::to_value(frame_of(event, fields)).unwrap();
        self.chat.on_frame(&wire);
    }

    fn take_events(&self) -> Vec<ChatEvent> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    fn writes(&self) -> Vec<Vec<u8>> {
        self.terminal.writes.lock().unwrap().clone()
    }
}

#[test]
fn a_message_is_pasted_and_submitted_after_the_delay() {
    let f = open(None);
    f.send("fix the bug").unwrap();
    assert_eq!(f.writes(), [b"\x1b[200~fix the bug\x1b[201~".to_vec()]);
    assert_eq!(*f.terminal.deferred.lock().unwrap(), [(Duration::from_millis(150), b"\r".to_vec())]);
}

#[test]
fn a_message_from_the_chat_is_recognized_when_its_prompt_comes_back() {
    let f = open(None);
    f.send("  hello  ").unwrap();
    f.frame("UserPromptSubmit", json!({ "prompt": "hello" }));
    f.frame("UserPromptSubmit", json!({ "prompt": "hello" }));
    let events = f.take_events();
    let origins: Vec<_> = upserts(&events)
        .iter()
        .filter_map(|item| match item {
            ChatItem::User { origin, .. } => Some(*origin),
            _ => None,
        })
        .collect();
    assert_eq!(origins, [ChatOrigin::Chat, ChatOrigin::Terminal]);
}

#[test]
fn nothing_but_text_reaches_the_terminal() {
    let f = open(None);
    f.send("a\x1b[201~b\x07\x00c\r\nd\te\u{85}\u{20ac}").unwrap();
    let written = f.writes().concat();
    assert_eq!(written, "\x1b[200~a[201~bc\nd e\u{20ac}\x1b[201~".as_bytes());
    // Solo i due ESC dell'incolla.
    assert_eq!(written.iter().filter(|b| **b == 0x1b).count(), 2);
    assert!(written.iter().all(|b| *b >= 0x20 || *b == b'\n' || *b == 0x1b));
}

#[test]
fn empty_and_too_long_messages_are_refused_before_touching_the_terminal() {
    let f = open(None);
    assert_eq!(f.send("   "), Err("Il messaggio e' vuoto".to_string()));
    assert_eq!(f.send("\x1b\x07\u{85}"), Err("Il messaggio e' vuoto".to_string()));
    assert!(f.send(&"a".repeat(8001)).unwrap_err().contains("troppo lungo"));
    assert!(f.writes().is_empty() && f.terminal.deferred.lock().unwrap().is_empty());
    // Il limite e' in caratteri, non in byte.
    f.send(&"\u{20ac}".repeat(8000)).unwrap();
    assert_eq!(f.writes().len(), 1);
}

#[test]
fn a_terminal_error_is_reported_and_nothing_is_submitted() {
    let f = open(None);
    *f.terminal.fail.lock().unwrap() = true;
    assert_eq!(f.send("hi"), Err("pty chiuso".to_string()));
    assert!(f.terminal.deferred.lock().unwrap().is_empty());
}

#[test]
fn escape_is_sent_at_most_once_in_a_short_gap() {
    let f = open(None);
    let t0 = Instant::now();
    f.chat.interrupt_at(t0).unwrap();
    f.chat.interrupt_at(t0 + Duration::from_millis(1499)).unwrap();
    assert_eq!(f.writes(), [b"\x1b".to_vec()]);
    f.chat.interrupt_at(t0 + Duration::from_millis(1500)).unwrap();
    assert_eq!(f.writes(), [b"\x1b".to_vec(), b"\x1b".to_vec()]);
}

#[test]
fn interrupting_settles_the_running_tools_and_the_turn() {
    let f = open(None);
    f.frame("UserPromptSubmit", json!({ "prompt": "go" }));
    f.frame("PreToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "sleep 9" }, "tool_use_id": "t1" }));
    f.take_events();
    f.send_interrupt();
    let events = f.take_events();
    let items = upserts(&events);
    assert!(
        matches!(items[0], ChatItem::Tool { status: ToolStatus::Error, output, .. } if output.as_deref() == Some("Interrotto"))
    );
    assert!(matches!(items[1], ChatItem::TurnEnd { .. }));
}

impl Fixture {
    fn send_interrupt(&self) {
        self.chat.send(ChatCommand::Interrupt).unwrap();
    }
}

#[test]
fn the_session_refuses_permission_replies_because_the_hub_answers_them() {
    let f = open(None);
    let decision = serde_json::from_value(json!("once")).unwrap();
    let reply = ChatCommand::ReplyPermission { id: "p".to_string(), decision };
    assert!(f.chat.send(reply).unwrap_err().contains("non si puo' rispondere dalla chat"));
}

#[test]
fn frames_after_close_and_garbage_frames_are_ignored() {
    let f = open(None);
    f.chat.on_frame(&json!({ "k": "nonsense" }));
    f.chat.on_frame(&json!("x"));
    f.chat.on_frame(&json!({ "k": "tool_start", "call": 3 }));
    assert!(f.take_events().is_empty());
    f.frame("UserPromptSubmit", json!({ "prompt": "before" }));
    assert_eq!(f.take_events().len(), 1);
    f.chat.close();
    f.chat.close();
    f.frame("UserPromptSubmit", json!({ "prompt": "after" }));
    assert!(f.take_events().is_empty());
}

fn transcript(name: &str, content: &str) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("mc-chat-session-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let projects = dir.join("projects").join("proj");
    std::fs::create_dir_all(&projects).unwrap();
    let path = projects.join("s1.jsonl");
    std::fs::write(&path, content).unwrap();
    let as_text = path.to_string_lossy().into_owned();
    (dir, as_text)
}

#[test]
fn the_snapshot_is_the_transcript_history_and_live_hooks_do_not_duplicate_it() {
    let lines = [
        json!({ "type": "user", "uuid": "u1", "message": { "content": "hi" } }),
        json!({ "type": "assistant", "uuid": "a1", "message": { "content": [
            { "type": "tool_use", "id": "toolu_1", "name": "Bash", "input": { "command": "ls" } },
        ] } }),
        json!({ "type": "user", "uuid": "r1", "message": { "content": [
            { "type": "tool_result", "tool_use_id": "toolu_1", "content": "a.txt" },
        ] } }),
    ];
    let (dir, path) = transcript("history", &lines.map(|l| l.to_string()).join("\n"));
    let f = open(Some(&path));
    let items = f.chat.snapshot().unwrap();
    assert_eq!(items.iter().map(ChatItem::id).collect::<Vec<_>>(), ["prompt:t:u1", "tool:toolu_1"]);
    // Il Pre di uno strumento gia' concluso nella storia non lo riporta in corso.
    f.frame("PreToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "ls" }, "tool_use_id": "toolu_1" }));
    assert!(f.take_events().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_unreadable_transcript_gives_a_warning_and_the_chat_still_works() {
    let missing = std::env::temp_dir().join("mc-chat-none").join("projects").join("p").join("s.jsonl");
    for path in [missing.to_string_lossy().into_owned(), "not/a/transcript".to_string()] {
        let f = open(Some(&path));
        let items = f.chat.snapshot().unwrap();
        assert!(matches!(
            items.as_slice(),
            [ChatItem::Notice { level: NoticeLevel::Warn, text, .. }] if text.starts_with("Storia della conversazione non leggibile")
        ));
        f.frame("UserPromptSubmit", json!({ "prompt": "hello" }));
        assert_eq!(f.take_events().len(), 1);
    }
    assert_eq!(open(None).chat.snapshot().unwrap(), []);
}

#[test]
fn with_an_unknown_transcript_format_the_live_hooks_still_build_the_chat() {
    let (dir, path) = transcript("unknown", "{\"v\":9,\"stuff\":[1,2]}\nnot json at all\n[1,2,3]\n");
    let f = open(Some(&path));
    assert_eq!(f.chat.snapshot().unwrap(), []);
    f.frame("UserPromptSubmit", json!({ "prompt": "build it" }));
    f.frame("PreToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "make" }, "tool_use_id": "t1" }));
    f.frame(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "make" }, "tool_use_id": "t1", "tool_response": { "stdout": "ok" } }),
    );
    f.frame("MessageDisplay", json!({ "message_id": "m1", "index": 0, "delta": "Built.", "final": true }));
    f.frame("Stop", json!({ "last_assistant_message": "Built." }));
    let events = f.take_events();
    let shown: Vec<_> = upserts(&events).iter().map(|item| item.id().to_string()).collect();
    assert_eq!(shown, ["prompt:1", "tool:t1", "tool:t1", "text:m1", "text:m1", "turn:1"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn claude_code_answers_permissions_and_interrupts_from_the_chat() {
    use crate::agents::ChatBridge;
    let features = crate::agents::claude_code::ClaudeCode.features();
    assert_eq!(features, crate::chat::ChatFeatures { permission_reply: true, interrupt: true });
}
