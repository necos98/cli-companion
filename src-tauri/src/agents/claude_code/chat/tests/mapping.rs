//! Lato app: i frame diventano elementi stabili, idempotenti e senza regressioni.

use super::upserts;
use crate::agents::claude_code::chat::diff::DiffFrame;
use crate::agents::claude_code::chat::frame::{HookFrame, ToolCall};
use crate::agents::claude_code::chat::mapping::ChatMirror;
use crate::agents::claude_code::chat::todo::{TaskStatus, TodoChange, TodoItem};
use crate::chat::{
    ChatEvent, ChatItem, ChatOrigin, FileDiff, NoticeLevel, QuestionReply, QuestionRequest, QuestionState, TodoEntry,
    TodoStatus, ToolStatus, TurnOutcome,
};

fn call(id: &str) -> ToolCall {
    ToolCall { id: id.to_string(), name: "Bash".to_string(), title: Some("make".to_string()), input: "{}".to_string() }
}

fn prompt(text: &str) -> HookFrame {
    HookFrame::Prompt { text: text.to_string() }
}

fn start(id: &str) -> HookFrame {
    HookFrame::ToolStart { call: call(id) }
}

fn done(id: &str, output: &str) -> HookFrame {
    HookFrame::ToolDone { call: call(id), output: Some(output.to_string()), diffs: Vec::new(), truncated: false }
}

fn batch(message: &str, index: u32, delta: &str, last: bool) -> HookFrame {
    HookFrame::Text { message_id: message.to_string(), index, delta: delta.to_string(), last }
}

fn stop(text: Option<&str>) -> HookFrame {
    HookFrame::Stop { text: text.map(str::to_string) }
}

fn upsert_task(id: &str, subject: Option<&str>, status: TaskStatus) -> HookFrame {
    HookFrame::Todo {
        change: TodoChange::Upsert { id: id.to_string(), subject: subject.map(str::to_string), status: Some(status) },
    }
}

fn apply(mirror: &mut ChatMirror, frame: HookFrame) -> Vec<ChatEvent> {
    mirror.apply(frame)
}

fn tool(id: &str, status: ToolStatus, output: Option<&str>) -> ChatItem {
    ChatItem::Tool {
        id: format!("tool:{id}"),
        name: "Bash".to_string(),
        title: Some("make".to_string()),
        input: "{}".to_string(),
        status,
        output: output.map(str::to_string),
        diffs: Vec::new(),
        truncated: false,
    }
}

fn assistant(id: &str, text: &str, streaming: bool) -> ChatItem {
    ChatItem::Assistant { id: id.to_string(), text: text.to_string(), streaming, truncated: false }
}

fn turn_end(n: u64, outcome: TurnOutcome) -> ChatItem {
    ChatItem::TurnEnd { id: format!("turn:{n}"), outcome, usage: None }
}

fn only(events: &[ChatEvent]) -> &ChatItem {
    let items = upserts(events);
    assert_eq!(items.len(), 1, "{events:?}");
    items[0]
}

#[test]
fn a_prompt_typed_in_the_terminal_and_one_sent_from_the_chat_are_told_apart() {
    let mut mirror = ChatMirror::default();
    mirror.sent_from_chat("  fix the bug ");
    let origin = |events: &[ChatEvent]| match only(events) {
        ChatItem::User { origin, .. } => *origin,
        other => panic!("{other:?}"),
    };
    assert_eq!(origin(&apply(&mut mirror, prompt("fix the bug"))), ChatOrigin::Chat);
    // Il riconoscimento si consuma: lo stesso testo dal terminale e' del terminale.
    assert_eq!(origin(&apply(&mut mirror, prompt("fix the bug"))), ChatOrigin::Terminal);
}

#[test]
fn each_prompt_starts_a_turn_with_its_own_stable_id() {
    let mut mirror = ChatMirror::default();
    let ids = |events: &[ChatEvent]| upserts(events).iter().map(|i| i.id().to_string()).collect::<Vec<_>>();
    assert_eq!(ids(&apply(&mut mirror, prompt("one"))), ["prompt:1"]);
    assert_eq!(ids(&apply(&mut mirror, prompt("two"))), ["prompt:2"]);
}

#[test]
fn a_tool_goes_from_running_to_done_in_place() {
    let mut mirror = ChatMirror::default();
    assert_eq!(only(&apply(&mut mirror, start("a"))), &tool("a", ToolStatus::Running, None));
    assert_eq!(only(&apply(&mut mirror, done("a", "built"))), &tool("a", ToolStatus::Done, Some("built")));
}

#[test]
fn a_tool_with_a_diff_carries_it() {
    let mut mirror = ChatMirror::default();
    let diff = DiffFrame { path: "a.rs".to_string(), patch: "@@ -1,1 +1,1 @@\n-a\n+b".to_string(), truncated: false };
    let events =
        apply(&mut mirror, HookFrame::ToolDone { call: call("a"), output: None, diffs: vec![diff], truncated: false });
    let ChatItem::Tool { diffs, .. } = only(&events) else { panic!("Tool") };
    assert_eq!(
        *diffs,
        [FileDiff { path: "a.rs".to_string(), patch: "@@ -1,1 +1,1 @@\n-a\n+b".to_string(), truncated: false }]
    );
}

#[test]
fn a_pre_hook_arriving_after_its_post_hook_never_downgrades_the_tool() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, done("a", "built"));
    assert_eq!(apply(&mut mirror, start("a")), []);
    // Un Post duplicato e' solo un altro upsert uguale.
    assert_eq!(only(&apply(&mut mirror, done("a", "built"))), &tool("a", ToolStatus::Done, Some("built")));
}

#[test]
fn a_failure_is_an_error_and_an_interruption_says_so() {
    let mut mirror = ChatMirror::default();
    let failed = |id: &str, interrupt| HookFrame::ToolFailed { call: call(id), error: "exit 2".to_string(), interrupt };
    assert_eq!(only(&apply(&mut mirror, failed("a", false))), &tool("a", ToolStatus::Error, Some("exit 2")));
    assert_eq!(only(&apply(&mut mirror, failed("b", true))), &tool("b", ToolStatus::Error, Some("Interrotto: exit 2")));
}

#[test]
fn a_new_prompt_settles_the_tools_left_running_because_stop_never_fires_on_esc() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    apply(&mut mirror, start("a"));
    let events = apply(&mut mirror, prompt("again"));
    let items = upserts(&events);
    assert_eq!(items[0], &tool("a", ToolStatus::Error, Some("Interrotto")));
    assert!(matches!(items[1], ChatItem::User { id, .. } if id == "prompt:2"));
    // Chiusa una volta, non si richiude.
    assert_eq!(upserts(&apply(&mut mirror, prompt("third"))).len(), 1);
}

#[test]
fn text_batches_are_reassembled_in_order_whatever_the_arrival_order() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    // Il secondo gruppo arriva prima: niente da mostrare finche' manca l'inizio.
    assert_eq!(apply(&mut mirror, batch("m1", 1, "second\n", false)), []);
    assert_eq!(
        only(&apply(&mut mirror, batch("m1", 0, "first\n", false))),
        &assistant("text:m1", "first\nsecond\n", true)
    );
    assert_eq!(
        only(&apply(&mut mirror, batch("m1", 2, "third", true))),
        &assistant("text:m1", "first\nsecond\nthird", false)
    );
}

#[test]
fn duplicated_batches_count_once_and_a_gap_stops_the_text() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, batch("m1", 0, "a\n", false));
    assert_eq!(only(&apply(&mut mirror, batch("m1", 0, "other\n", false))), &assistant("text:m1", "a\n", true));
    assert_eq!(only(&apply(&mut mirror, batch("m1", 2, "c\n", false))), &assistant("text:m1", "a\n", true));
    assert_eq!(only(&apply(&mut mirror, batch("m1", 1, "b\n", false))), &assistant("text:m1", "a\nb\nc\n", true));
}

#[test]
fn a_message_stops_growing_past_its_cap() {
    let mut mirror = ChatMirror::default();
    let big = "x".repeat(200 * 1024);
    assert!(!apply(&mut mirror, batch("m1", 0, &big, false)).is_empty());
    assert!(!apply(&mut mirror, batch("m1", 1, "y", false)).is_empty());
    assert_eq!(apply(&mut mirror, batch("m1", 2, &big, false)), []);
}

#[test]
fn stop_replaces_the_last_text_when_no_tool_followed_it() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    apply(&mut mirror, batch("m1", 0, "partial", false));
    let events = apply(&mut mirror, stop(Some("The final answer.")));
    assert_eq!(upserts(&events), [&assistant("text:m1", "The final answer.", false), &turn_end(1, TurnOutcome::Ok)]);
    // Un gruppo in ritardo non riapre il messaggio.
    assert_eq!(apply(&mut mirror, batch("m1", 1, "late", true)), []);
}

#[test]
fn stop_adds_a_final_item_when_a_tool_came_after_the_last_text() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    apply(&mut mirror, batch("m1", 0, "I will run it.\n", true));
    apply(&mut mirror, start("a"));
    let events = apply(&mut mirror, stop(Some("It built.")));
    assert_eq!(
        upserts(&events),
        [
            &assistant(
                "text:m1",
                "I will run it.
",
                false
            ),
            &assistant("final:1", "It built.", false),
            &turn_end(1, TurnOutcome::Ok)
        ]
    );
}

#[test]
fn stop_with_the_text_already_shown_marks_it_final_without_a_duplicate() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    apply(&mut mirror, batch("m1", 0, "Done.", false));
    let events = apply(&mut mirror, stop(Some("Done.")));
    assert_eq!(upserts(&events), [&assistant("text:m1", "Done.", false), &turn_end(1, TurnOutcome::Ok)]);
}

#[test]
fn two_stops_without_a_prompt_keep_both_answers_and_both_turn_ends() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    apply(&mut mirror, start("a"));
    let first = apply(&mut mirror, stop(Some("First.")));
    assert_eq!(upserts(&first), [&assistant("final:1", "First.", false), &turn_end(1, TurnOutcome::Ok)]);
    // L'agente continua dopo lo Stop bloccato: nuovo testo e nuovi strumenti.
    apply(&mut mirror, batch("m2", 0, "Going on.", false));
    apply(&mut mirror, start("b"));
    let second = apply(&mut mirror, stop(Some("Second.")));
    assert_eq!(
        upserts(&second),
        [
            &assistant("text:m2", "Going on.", false),
            &assistant("final:2", "Second.", false),
            &turn_end(2, TurnOutcome::Ok)
        ]
    );
}

#[test]
fn a_second_stop_with_the_same_text_and_nothing_between_adds_no_assistant_item() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    apply(&mut mirror, start("a"));
    apply(&mut mirror, stop(Some("Done.")));
    let events = apply(&mut mirror, stop(Some("Done.")));
    assert_eq!(upserts(&events), [&turn_end(2, TurnOutcome::Ok)]);
}

#[test]
fn stop_without_a_final_text_only_ends_the_turn_and_closes_streaming_messages() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    apply(&mut mirror, batch("m1", 0, "text", false));
    let events = apply(&mut mirror, stop(None));
    assert_eq!(upserts(&events), [&assistant("text:m1", "text", false), &turn_end(1, TurnOutcome::Ok)]);
    assert_eq!(upserts(&apply(&mut mirror, stop(None))), [&turn_end(2, TurnOutcome::Ok)]);
}

#[test]
fn without_message_display_stop_still_shows_the_answer() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    let events = apply(&mut mirror, stop(Some("Hello")));
    assert_eq!(upserts(&events), [&assistant("final:1", "Hello", false), &turn_end(1, TurnOutcome::Ok)]);
}

#[test]
fn an_api_failure_is_an_error_notice_and_a_failed_turn() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    let failure = |details: Option<&str>| HookFrame::StopFailed {
        error: "rate_limit".to_string(),
        details: details.map(str::to_string),
    };
    let events = apply(&mut mirror, failure(Some("try later")));
    let items = upserts(&events);
    assert_eq!(
        items[0],
        &ChatItem::Notice {
            id: "notice:1".to_string(),
            level: NoticeLevel::Error,
            text: "Errore dell'API: rate_limit \u{2014} try later".to_string(),
        }
    );
    assert_eq!(items[1], &turn_end(1, TurnOutcome::Failed));
    let events = apply(&mut mirror, failure(None));
    assert!(matches!(upserts(&events)[0], ChatItem::Notice { id, text, .. }
        if id == "notice:2" && text == "Errore dell'API: rate_limit"));
}

fn todo_items(events: &[ChatEvent]) -> (String, Vec<TodoEntry>) {
    match only(events) {
        ChatItem::Todo { id, items } => (id.clone(), items.clone()),
        other => panic!("{other:?}"),
    }
}

fn entry(text: &str, status: TodoStatus) -> TodoEntry {
    TodoEntry { text: text.to_string(), status }
}

#[test]
fn the_task_list_is_one_item_per_turn_updated_in_place() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    let (id, items) = todo_items(&apply(&mut mirror, upsert_task("1", Some("Write"), TaskStatus::Pending)));
    assert_eq!((id.as_str(), items), ("todo:1", vec![entry("Write", TodoStatus::Pending)]));
    let (_, items) = todo_items(&apply(&mut mirror, upsert_task("2", Some("Ship"), TaskStatus::Pending)));
    assert_eq!(items.len(), 2);
    let update = HookFrame::Todo {
        change: TodoChange::Upsert { id: "1".to_string(), subject: None, status: Some(TaskStatus::InProgress) },
    };
    let (_, items) = todo_items(&apply(&mut mirror, update));
    assert_eq!(items, [entry("Write", TodoStatus::InProgress), entry("Ship", TodoStatus::Pending)]);
    let (_, items) = todo_items(&apply(&mut mirror, upsert_task("1", None, TaskStatus::Completed)));
    assert_eq!(items[0], entry("Write", TodoStatus::Done));
    let (_, items) = todo_items(&apply(&mut mirror, upsert_task("2", None, TaskStatus::Deleted)));
    assert_eq!(items, [entry("Write", TodoStatus::Done)]);
    // Il turno dopo la lista ricompare in un elemento nuovo.
    apply(&mut mirror, prompt("more"));
    let (id, items) = todo_items(&apply(&mut mirror, upsert_task("3", Some("Next"), TaskStatus::Pending)));
    assert_eq!((id.as_str(), items.len()), ("todo:2", 2));
}

#[test]
fn a_task_updated_before_it_was_seen_gets_a_placeholder_and_todo_write_replaces_the_list() {
    let mut mirror = ChatMirror::default();
    let (_, items) = todo_items(&apply(&mut mirror, upsert_task("7", None, TaskStatus::InProgress)));
    assert_eq!(items, [entry("Attivita' 7", TodoStatus::InProgress)]);
    let replace = HookFrame::Todo {
        change: TodoChange::Replace {
            items: vec![
                TodoItem { text: "a".to_string(), status: TaskStatus::Completed },
                TodoItem { text: "b".to_string(), status: TaskStatus::Pending },
            ],
        },
    };
    let (_, items) = todo_items(&apply(&mut mirror, replace));
    assert_eq!(items, [entry("a", TodoStatus::Done), entry("b", TodoStatus::Pending)]);
}

#[test]
fn interrupting_from_the_chat_settles_the_tools_and_ends_the_open_turn() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("go"));
    apply(&mut mirror, start("a"));
    apply(&mut mirror, batch("m1", 0, "working", false));
    let events = mirror.interrupted();
    assert_eq!(
        upserts(&events),
        [
            &tool("a", ToolStatus::Error, Some("Interrotto")),
            &assistant("text:m1", "working", false),
            &turn_end(1, TurnOutcome::Interrupted),
        ]
    );
    assert_eq!(mirror.interrupted(), []);
}

#[test]
fn history_tools_are_not_duplicated_nor_reopened_by_late_hooks() {
    let mut mirror = ChatMirror::default();
    mirror.seed(&[tool("old", ToolStatus::Done, Some("x")), tool("live", ToolStatus::Running, None)]);
    assert_eq!(apply(&mut mirror, start("old")), []);
    assert_eq!(only(&apply(&mut mirror, done("live", "ok"))), &tool("live", ToolStatus::Done, Some("ok")));
    // Uno strumento ancora in corso al momento dell'apertura si chiude con l'interruzione.
    let mut mirror = ChatMirror::default();
    mirror.seed(&[tool("live", ToolStatus::Running, None)]);
    assert_eq!(upserts(&mirror.interrupted()), [&tool("live", ToolStatus::Error, Some("Interrotto"))]);
}

fn question(call: &str) -> QuestionRequest {
    let plain = QuestionRequest::plain("Quale?".to_string(), vec!["A".to_string()]);
    QuestionRequest { call: Some(call.to_string()), ..plain }
}

fn question_card(call: &str, state: QuestionState) -> ChatItem {
    ChatItem::Question { id: format!("question:{call}"), request: question(call), state }
}

#[test]
fn a_question_shows_up_when_it_is_settled_and_expires_with_the_turn() {
    let mut mirror = ChatMirror::default();
    apply(&mut mirror, prompt("vai"));
    // La card aperta e' di chi trattiene la domanda.
    assert!(apply(&mut mirror, HookFrame::Asked { request: question("c1") }).is_empty());
    let reply = QuestionReply::Answer { answers: Vec::new() };
    let events = apply(&mut mirror, HookFrame::Settled { request: question("c1"), reply: Some(reply.clone()) });
    assert_eq!(upserts(&events), vec![&question_card("c1", QuestionState::Answered { reply })]);
    // Esc sul dialogo non avvisa nessuno: il prompt dopo chiude solo la domanda rimasta.
    apply(&mut mirror, HookFrame::Asked { request: question("c2") });
    let events = apply(&mut mirror, prompt("altro"));
    assert_eq!(upserts(&events)[0], &question_card("c2", QuestionState::Expired));
    let events = apply(&mut mirror, prompt("ancora"));
    assert_eq!(upserts(&events).len(), 1, "gia' chiusa");
}

#[test]
fn an_open_question_of_the_history_expires_too() {
    let mut mirror = ChatMirror::default();
    let answered = QuestionState::Answered { reply: QuestionReply::Cancel };
    mirror.seed(&[question_card("c1", answered), question_card("c2", QuestionState::InTerminal)]);
    let events = apply(&mut mirror, prompt("vai"));
    assert_eq!(upserts(&events)[0], &question_card("c2", QuestionState::Expired));
    assert_eq!(upserts(&events).len(), 2);
}
