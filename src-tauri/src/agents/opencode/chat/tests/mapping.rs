use super::super::mapping::Conversation;
use super::{apply_json, feed, kinds};
use crate::chat::{
    ChatEvent, ChatItem, ChatOrigin, ChatUsage, NoticeLevel, PermissionDecision, PermissionState, ToolStatus,
    TurnOutcome,
};

const TURN: &str = include_str!("fixtures/turn.sse");
const PERMISSION: &str = include_str!("fixtures/permission.sse");

fn conversation() -> Conversation {
    Conversation::new("ses_1")
}

fn tool<'a>(items: &'a [ChatItem], id: &str) -> &'a ChatItem {
    items.iter().find(|item| item.id() == id).unwrap_or_else(|| panic!("manca {id}: {items:?}"))
}

#[test]
fn a_recorded_turn_becomes_reasoning_a_tool_with_its_diff_the_answer_and_the_end_of_the_turn() {
    let mut conversation = conversation();
    feed(&mut conversation, TURN);
    let items = conversation.items();
    assert_eq!(kinds(&items), ["reasoning", "tool", "assistant", "turn-end"]);
    assert!(
        matches!(&items[0], ChatItem::Reasoning { text, streaming: false, .. } if text == "Devo creare hello.txt.")
    );
    let ChatItem::Tool { id, name, title, input, status, output, diffs, .. } = &items[1] else { panic!("{items:?}") };
    assert_eq!((id.as_str(), name.as_str()), ("tool:call_1", "write"));
    assert_eq!(title.as_deref(), Some("hello.txt"));
    assert!(input.contains(r#""path":"hello.txt""#), "{input}");
    assert_eq!((*status, output.as_deref()), (ToolStatus::Done, Some("Scritto hello.txt")));
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].path, "hello.txt");
    assert!(diffs[0].patch.contains("+ciao") && diffs[0].patch.contains("/dev/null"), "{}", diffs[0].patch);
    assert!(matches!(&items[2], ChatItem::Assistant { text, streaming: false, .. } if text == "OK"));
    assert!(matches!(
        &items[3],
        ChatItem::TurnEnd {
            outcome: TurnOutcome::Ok,
            usage: Some(ChatUsage { input_tokens: 120, output_tokens: 8 }),
            ..
        }
    ));
}

#[test]
fn streamed_text_is_one_upsert_then_appended_deltas() {
    let mut conversation = conversation();
    let events = feed(&mut conversation, TURN);
    let appended: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            ChatEvent::AppendText { delta, .. } => Some(delta.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(appended, ["hello.txt.", "K"]);
    let first_text = events
        .iter()
        .find_map(|event| match event {
            ChatEvent::Upsert { item: ChatItem::Assistant { text, streaming: true, .. } } => Some(text.as_str()),
            _ => None,
        })
        .expect("il testo nasce in streaming");
    assert_eq!(first_text, "O");
}

#[test]
fn the_text_before_a_tool_is_closed_even_if_the_server_never_says_so() {
    let mut conversation = conversation();
    apply_json(
        &mut conversation,
        r#"{"type":"session.text.delta","data":{"sessionID":"ses_1","delta":"Vado a leggere"}}"#,
    );
    let events = apply_json(
        &mut conversation,
        r#"{"type":"session.tool.called","data":{"sessionID":"ses_1","callID":"c1","name":"read","input":{"filePath":"a.rs"}}}"#,
    );
    assert!(matches!(&events[0], ChatEvent::Upsert { item: ChatItem::Assistant { streaming: false, .. } }));
    assert!(matches!(&events[1], ChatEvent::Upsert { item: ChatItem::Tool { status: ToolStatus::Running, .. } }));
}

#[test]
fn an_edit_gets_the_diff_computed_from_its_arguments() {
    let mut conversation = conversation();
    apply_json(
        &mut conversation,
        r#"{"type":"session.tool.called","data":{"sessionID":"ses_1","callID":"c2","name":"edit","input":{"filePath":"src/a.rs","oldString":"let a = 1;\nlet b = 2;","newString":"let a = 3;"}}}"#,
    );
    apply_json(&mut conversation, r#"{"type":"session.tool.success","data":{"sessionID":"ses_1","callID":"c2"}}"#);
    let ChatItem::Tool { diffs, status, .. } = tool(&conversation.items(), "tool:c2").clone() else { panic!() };
    assert_eq!(status, ToolStatus::Done);
    assert_eq!(diffs.len(), 1);
    assert_eq!(
        diffs[0].patch,
        "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,1 @@\n-let a = 1;\n-let b = 2;\n+let a = 3;\n"
    );
}

#[test]
fn a_failed_tool_shows_the_error() {
    let mut conversation = conversation();
    apply_json(
        &mut conversation,
        r#"{"type":"session.tool.called","data":{"sessionID":"ses_1","callID":"c3","name":"bash","input":{"command":"false"}}}"#,
    );
    apply_json(
        &mut conversation,
        r#"{"type":"session.tool.failed","data":{"sessionID":"ses_1","callID":"c3","error":{"message":"exit 1"}}}"#,
    );
    let ChatItem::Tool { status, output, .. } = tool(&conversation.items(), "tool:c3").clone() else { panic!() };
    assert_eq!((status, output.as_deref()), (ToolStatus::Error, Some("exit 1")));
}

#[test]
fn a_permission_is_a_card_with_three_answers_that_closes_when_anyone_replies() {
    let mut conversation = conversation();
    let events = feed(&mut conversation, PERMISSION);
    let items = conversation.items();
    let ChatItem::Permission { id, tool, summary, resources, options, state } = self::tool(&items, "permission:per_1")
    else {
        panic!("{items:?}")
    };
    assert_eq!((id.as_str(), tool.as_str(), summary.as_str()), ("permission:per_1", "shell", "echo hi > perm.txt"));
    assert_eq!(resources, &["echo hi > perm.txt".to_string()]);
    assert_eq!(options, &[PermissionDecision::Once, PermissionDecision::Always, PermissionDecision::Reject]);
    assert_eq!(*state, PermissionState::Answered { decision: PermissionDecision::Once });
    // Prima della risposta la card era aperta.
    let opened = events.iter().any(|event| {
        matches!(event, ChatEvent::Upsert { item: ChatItem::Permission { state: PermissionState::Open, .. } })
    });
    assert!(opened);
    assert_eq!(kinds(&items), ["tool", "permission", "turn-end"]);
}

#[test]
fn a_reply_the_card_cannot_understand_expires_it() {
    let mut conversation = conversation();
    apply_json(
        &mut conversation,
        r#"{"type":"permission.asked","data":{"id":"per_2","sessionID":"ses_1","action":"edit","resources":["a.txt"]}}"#,
    );
    apply_json(&mut conversation, r#"{"type":"permission.replied","data":{"sessionID":"ses_1","requestID":"per_2"}}"#);
    assert!(matches!(
        tool(&conversation.items(), "permission:per_2"),
        ChatItem::Permission { state: PermissionState::Expired, .. }
    ));
}

#[test]
fn a_failed_turn_leaves_an_error_notice_and_closes_what_was_running() {
    let mut conversation = conversation();
    apply_json(&mut conversation, r#"{"type":"session.execution.started","data":{"sessionID":"ses_1"}}"#);
    apply_json(&mut conversation, r#"{"type":"session.text.delta","data":{"sessionID":"ses_1","delta":"inizio"}}"#);
    apply_json(
        &mut conversation,
        r#"{"type":"session.tool.called","data":{"sessionID":"ses_1","callID":"c4","name":"bash","input":{"command":"sleep 9"}}}"#,
    );
    apply_json(
        &mut conversation,
        r#"{"type":"session.execution.failed","data":{"sessionID":"ses_1","error":{"message":"quota finita"}}}"#,
    );
    let items = conversation.items();
    assert_eq!(kinds(&items), ["assistant", "tool", "notice", "turn-end"]);
    assert!(
        matches!(&items[1], ChatItem::Tool { status: ToolStatus::Error, output: Some(o), .. } if o == "Interrotto")
    );
    assert!(
        matches!(&items[2], ChatItem::Notice { level: NoticeLevel::Error, text, .. } if text.contains("quota finita"))
    );
    assert!(matches!(&items[3], ChatItem::TurnEnd { outcome: TurnOutcome::Failed, .. }));
}

#[test]
fn an_interrupted_turn_stops_the_streaming_and_expires_open_permissions() {
    let mut conversation = conversation();
    apply_json(&mut conversation, r#"{"type":"session.execution.started","data":{"sessionID":"ses_1"}}"#);
    apply_json(&mut conversation, r#"{"type":"session.text.delta","data":{"sessionID":"ses_1","delta":"a metà"}}"#);
    apply_json(
        &mut conversation,
        r#"{"type":"permission.asked","data":{"id":"per_3","sessionID":"ses_1","action":"shell","resources":["rm x"]}}"#,
    );
    apply_json(&mut conversation, r#"{"type":"session.execution.interrupted","data":{"sessionID":"ses_1"}}"#);
    let items = conversation.items();
    assert_eq!(kinds(&items), ["assistant", "permission", "turn-end"]);
    assert!(matches!(&items[0], ChatItem::Assistant { streaming: false, .. }));
    assert!(matches!(&items[1], ChatItem::Permission { state: PermissionState::Expired, .. }));
    assert!(matches!(&items[2], ChatItem::TurnEnd { outcome: TurnOutcome::Interrupted, usage: None, .. }));
}

#[test]
fn unknown_events_and_other_sessions_are_ignored() {
    let mut conversation = conversation();
    for json in [
        r#"{"type":"server.heartbeat","data":{}}"#,
        r#"{"type":"session.step.started","data":{"sessionID":"ses_1"}}"#,
        r#"{"type":"session.tool.input.started","data":{"sessionID":"ses_1","callID":"c9"}}"#,
        r#"{"type":"something.new.entirely","data":{"sessionID":"ses_1","x":[1,2,3]}}"#,
        r#"{"type":"session.text.delta","data":{"sessionID":"ses_other","delta":"non mio"}}"#,
        r#"{"data":{"sessionID":"ses_1"}}"#,
        r#"[1,2,3]"#,
        r#""testo""#,
    ] {
        assert_eq!(apply_json(&mut conversation, json), vec![], "{json}");
    }
    assert!(conversation.items().is_empty());
}

#[test]
fn deltas_without_a_part_id_belong_to_the_current_block() {
    let mut conversation = conversation();
    for delta in ["uno ", "due"] {
        apply_json(
            &mut conversation,
            &format!(r#"{{"type":"session.text.delta","data":{{"sessionID":"ses_1","delta":"{delta}"}}}}"#),
        );
    }
    assert!(
        matches!(&conversation.items()[..], [ChatItem::Assistant { text, streaming: true, .. }] if text == "uno due")
    );
}

#[test]
fn deltas_with_part_ids_keep_the_parts_apart() {
    let mut conversation = conversation();
    for (part, delta) in [("p1", "a"), ("p2", "b"), ("p1", "c")] {
        apply_json(
            &mut conversation,
            &format!(
                r#"{{"type":"session.text.delta","data":{{"sessionID":"ses_1","partID":"{part}","delta":"{delta}"}}}}"#
            ),
        );
    }
    let items = conversation.items();
    assert_eq!(items.iter().map(ChatItem::id).collect::<Vec<_>>(), ["text:p1", "text:p2"]);
    assert!(matches!(&items[0], ChatItem::Assistant { text, .. } if text == "ac"));
}

#[test]
fn a_message_typed_in_the_chat_is_replaced_by_the_one_the_server_echoes() {
    let mut conversation = conversation();
    let (local, shown) = conversation.sent_from_chat("ciao");
    assert!(matches!(&shown[..], [ChatEvent::Upsert { item: ChatItem::User { origin: ChatOrigin::Chat, .. } }]));
    let events = apply_json(
        &mut conversation,
        r#"{"type":"session.inbox.enqueued","data":{"sessionID":"ses_1","messageID":"msg_1","text":"ciao"}}"#,
    );
    assert!(matches!(&events[0], ChatEvent::Remove { id } if *id == local));
    assert!(
        matches!(&events[1], ChatEvent::Upsert { item: ChatItem::User { id, origin: ChatOrigin::Chat, .. } } if id == "user:msg_1")
    );
    assert_eq!(kinds(&conversation.items()), ["user"]);
}

#[test]
fn a_message_typed_in_the_terminal_comes_from_the_terminal() {
    let mut conversation = conversation();
    apply_json(
        &mut conversation,
        r#"{"type":"session.inbox.enqueued","data":{"sessionID":"ses_1","messageID":"msg_2","text":"dal terminale"}}"#,
    );
    assert!(matches!(
        &conversation.items()[..],
        [ChatItem::User { origin: ChatOrigin::Terminal, text, .. }] if text == "dal terminale"
    ));
}

#[test]
fn a_message_that_was_not_delivered_disappears() {
    let mut conversation = conversation();
    let (local, _) = conversation.sent_from_chat("perso");
    assert_eq!(conversation.unsent(&local), vec![ChatEvent::Remove { id: local.clone() }]);
    assert!(conversation.items().is_empty());
    assert_eq!(conversation.unsent(&local), vec![]);
}

#[test]
fn a_form_that_cannot_be_read_is_left_to_the_terminal_and_goes_away_with_the_turn() {
    let mut conversation = conversation();
    apply_json(
        &mut conversation,
        r#"{"type":"form.created","data":{"sessionID":"ses_1","form":{"id":"f1","title":"Quale database?","fields":[{"title":"Database","options":[{"label":"SQLite"},{"label":"Postgres"}]}]}}}"#,
    );
    let items = conversation.items();
    let [ChatItem::Question { id, .. }] = &items[..] else { panic!("una domanda: {items:?}") };
    let choices = vec!["SQLite".to_string(), "Postgres".to_string()];
    assert_eq!(items[0], ChatItem::terminal_question(id.clone(), "Quale database?".to_string(), choices));
    apply_json(&mut conversation, r#"{"type":"session.execution.succeeded","data":{"sessionID":"ses_1"}}"#);
    assert_eq!(kinds(&conversation.items()), ["turn-end"]);
}

#[test]
fn retry_and_compaction_are_notices() {
    let mut conversation = conversation();
    apply_json(
        &mut conversation,
        r#"{"type":"session.retry.scheduled","data":{"sessionID":"ses_1","message":"rate limit"}}"#,
    );
    apply_json(&mut conversation, r#"{"type":"session.compaction.started","data":{"sessionID":"ses_1"}}"#);
    let items = conversation.items();
    assert!(
        matches!(&items[0], ChatItem::Notice { level: NoticeLevel::Warn, text, .. } if text.contains("rate limit"))
    );
    assert!(matches!(&items[1], ChatItem::Notice { level: NoticeLevel::Info, .. }));
}

#[test]
fn replaying_the_same_events_is_idempotent_for_tools_and_permissions() {
    let mut once = conversation();
    feed(&mut once, PERMISSION);
    let mut twice = conversation();
    feed(&mut twice, PERMISSION);
    feed(&mut twice, PERMISSION);
    let tools =
        |c: &Conversation| c.items().into_iter().filter(|i| !matches!(i, ChatItem::TurnEnd { .. })).collect::<Vec<_>>();
    assert_eq!(tools(&once), tools(&twice));
}

#[test]
fn resetting_replaces_the_conversation_and_forgets_the_open_blocks() {
    let mut conversation = conversation();
    apply_json(&mut conversation, r#"{"type":"session.text.delta","data":{"sessionID":"ses_1","delta":"vecchio"}}"#);
    conversation.reset(vec![]);
    assert!(conversation.items().is_empty());
    apply_json(&mut conversation, r#"{"type":"session.text.delta","data":{"sessionID":"ses_1","delta":"nuovo"}}"#);
    assert!(matches!(&conversation.items()[..], [ChatItem::Assistant { text, .. }] if text == "nuovo"));
}
