//! La storia dal transcript JSONL: formato interno, quindi letto con tolleranza.

use crate::agents::claude_code::chat::transcript::parse_history;
use crate::agents::claude_code::chat::transcript_file::read_tail;
use crate::agents::claude_code::chat::transcript_lines::for_each_line;
use crate::chat::{ChatItem, ChatOrigin, FileDiff, TodoEntry, TodoStatus, ToolStatus, TurnOutcome, MAX_ITEMS};
use crate::chat::{QuestionAnswer, QuestionReply, QuestionState};
use serde_json::{json, Value};
use std::io::Cursor;
use std::path::PathBuf;

fn lines(values: &[Value]) -> String {
    values.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")
}

fn history(text: &str) -> Vec<ChatItem> {
    parse_history(Cursor::new(text.as_bytes())).expect("la lettura da memoria non fallisce")
}

fn user(uuid: &str, content: Value) -> Value {
    json!({ "type": "user", "uuid": uuid, "isSidechain": false, "message": { "role": "user", "content": content } })
}

fn assistant(uuid: &str, content: Value) -> Value {
    json!({ "type": "assistant", "uuid": uuid, "isSidechain": false, "message": { "id": "msg_1", "content": content } })
}

fn tool_result(uuid: &str, tool_use_id: &str, content: &str, structured: Value) -> Value {
    let mut line = user(uuid, json!([{ "type": "tool_result", "tool_use_id": tool_use_id, "content": content }]));
    line["toolUseResult"] = structured;
    line
}

/// Una conversazione con un po' di tutto, righe rotte comprese.
fn conversation() -> String {
    let hunk = json!({ "oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 2, "lines": ["-old", "+new", " ctx"] });
    let mut text = lines(&[
        json!({ "type": "file-history-snapshot", "snapshot": {} }),
        json!({ "type": "mode", "mode": "default" }),
        json!({ "type": "user", "uuid": "m1", "isMeta": true, "message": { "role": "user", "content": "meta" } }),
        user("i1", json!("<command-name>/clear</command-name>")),
        user("i2", json!("<local-command-stdout>ok</local-command-stdout>")),
        user("u1", json!("Fix the bug")),
        assistant(
            "a1",
            json!([
                { "type": "thinking", "thinking": "" },
                { "type": "thinking", "thinking": "Plan it" },
                { "type": "text", "text": "I will edit." },
                { "type": "tool_use", "id": "toolu_1", "name": "Edit", "input": { "file_path": "a.rs", "old_string": "old" } },
            ]),
        ),
    ]);
    text.push_str("\nthis is { not json\n");
    text.push_str(&lines(&[
        tool_result("r1", "toolu_1", "The file has been updated", json!({ "filePath": "a.rs", "structuredPatch": [hunk] })),
        assistant("a2", json!([{ "type": "tool_use", "id": "toolu_2", "name": "Bash", "input": { "command": "ls  -la\n" } }])),
        tool_result("r2", "toolu_2", "file1\nfile2", json!({ "stdout": "file1\nfile2", "stderr": "" })),
        assistant(
            "a3",
            json!([
                { "type": "tool_use", "id": "toolu_3", "name": "TaskCreate", "input": { "subject": "Write tests" } },
                { "type": "tool_use", "id": "toolu_4", "name": "TaskUpdate", "input": { "taskId": "1", "status": "in_progress" } },
            ]),
        ),
        json!({ "type": "assistant", "uuid": "s1", "isSidechain": true, "message": { "content": [{ "type": "text", "text": "hidden" }] } }),
        user("u2", json!([{ "type": "text", "text": "[Request interrupted by user]" }])),
        assistant("a5", json!([{ "type": "text", "text": "Done." }])),
    ]));
    text.push_str("\n{\"type\":\"assistant\",\"uuid\":\"cut\",\"message\":{\"content\":[{\"type\":\"te");
    text
}

fn ids(items: &[ChatItem]) -> Vec<&str> {
    items.iter().map(ChatItem::id).collect()
}

#[test]
fn a_conversation_becomes_its_items() {
    let items = history(&conversation());
    assert_eq!(
        ids(&items),
        [
            "prompt:t:u1",
            "think:t:a1:1",
            "text:t:a1:2",
            "tool:toolu_1",
            "tool:toolu_2",
            "todo:t:1",
            "turn:t:u2",
            "text:t:a5:0",
        ]
    );
    assert_eq!(
        items[0],
        ChatItem::User {
            id: "prompt:t:u1".to_string(),
            text: "Fix the bug".to_string(),
            origin: ChatOrigin::Terminal,
            truncated: false,
        }
    );
    assert!(matches!(&items[1], ChatItem::Reasoning { text, streaming: false, .. } if text == "Plan it"));
    assert!(matches!(&items[2], ChatItem::Assistant { text, streaming: false, .. } if text == "I will edit."));
    assert_eq!(
        items[6],
        ChatItem::TurnEnd { id: "turn:t:u2".to_string(), outcome: TurnOutcome::Interrupted, usage: None }
    );
}

#[test]
fn tools_are_completed_by_their_results_with_the_same_formatting_as_the_hooks() {
    let items = history(&conversation());
    let ChatItem::Tool { name, title, status, output, diffs, .. } = &items[3] else { panic!("Tool") };
    assert_eq!((name.as_str(), title.as_deref(), *status), ("Edit", Some("a.rs"), ToolStatus::Done));
    assert_eq!(*output, None);
    assert_eq!(
        *diffs,
        [FileDiff {
            path: "a.rs".to_string(),
            patch: "@@ -1,2 +1,2 @@\n-old\n+new\n ctx".to_string(),
            truncated: false
        }]
    );
    let ChatItem::Tool { title, status, output, diffs, .. } = &items[4] else { panic!("Tool") };
    assert_eq!(
        (title.as_deref(), *status, output.as_deref()),
        (Some("ls -la"), ToolStatus::Done, Some("file1\nfile2"))
    );
    assert!(diffs.is_empty());
}

#[test]
fn task_tools_make_one_list_per_turn() {
    let items = history(&conversation());
    assert_eq!(
        items[5],
        ChatItem::Todo {
            id: "todo:t:1".to_string(),
            items: vec![TodoEntry { text: "Write tests".to_string(), status: TodoStatus::InProgress }],
        }
    );
}

#[test]
fn a_tool_without_result_stays_running_and_a_failed_one_is_an_error() {
    let mut failed = tool_result("r1", "toolu_2", "boom", json!({}));
    failed["message"]["content"][0]["is_error"] = json!(true);
    let text = lines(&[
        assistant(
            "a1",
            json!([{ "type": "tool_use", "id": "toolu_1", "name": "Bash", "input": { "command": "sleep 9" } }]),
        ),
        assistant(
            "a2",
            json!([{ "type": "tool_use", "id": "toolu_2", "name": "Bash", "input": { "command": "false" } }]),
        ),
        failed,
    ]);
    let items = history(&text);
    assert!(matches!(&items[0], ChatItem::Tool { status: ToolStatus::Running, .. }));
    assert!(
        matches!(&items[1], ChatItem::Tool { status: ToolStatus::Error, output, .. } if output.as_deref() == Some("boom"))
    );
}

#[test]
fn user_content_blocks_and_missing_uuids_are_handled() {
    let text = lines(&[
        json!({ "type": "user", "message": { "content": [{ "type": "text", "text": "first" }, { "type": "text", "text": "second" }] } }),
        json!({ "type": "user", "message": { "content": 7 } }),
        json!({ "type": "assistant", "message": { "content": "not an array" } }),
        json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": "  " }, 3, { "type": "image" }] } }),
    ]);
    let items = history(&text);
    assert_eq!(ids(&items), ["prompt:t:n1"]);
    assert!(matches!(&items[0], ChatItem::User { text, .. } if text == "first\nsecond"));
}

#[test]
fn only_the_last_items_are_kept() {
    let all: Vec<Value> = (0..MAX_ITEMS + 5).map(|n| user(&format!("u{n}"), json!(format!("m{n}")))).collect();
    let items = history(&lines(&all));
    assert_eq!(items.len(), MAX_ITEMS);
    assert_eq!(items[0].id(), "prompt:t:u5");
    assert_eq!(items[MAX_ITEMS - 1].id(), format!("prompt:t:u{}", MAX_ITEMS + 4));
}

#[test]
fn an_unknown_format_gives_an_empty_history_not_an_error() {
    let text = "{\"v\":2,\"events\":[1,2,3]}\n[]\n\"x\"\nnull\n42\n\u{1}\u{2}\n{\"type\":\"user\"}\n{\"type\":\"assistant\",\"message\":null}\n";
    assert_eq!(history(text), []);
    assert_eq!(history(""), []);
}

#[test]
fn lines_over_the_cap_are_skipped_without_losing_the_next_ones() {
    let mut seen = Vec::new();
    let text = format!("ok1\n{}\nok2\r\n{}", "x".repeat(50), "tail");
    for_each_line(Cursor::new(text.as_bytes()), 10, |line| seen.push(line.to_string())).unwrap();
    assert_eq!(seen, ["ok1", "ok2", "tail"]);
    // Una riga di esattamente il tetto passa; invalid UTF-8 si salta.
    let mut seen = Vec::new();
    for_each_line(Cursor::new(&b"0123456789\n\xff\xfe\nok\n"[..]), 10, |line| seen.push(line.to_string())).unwrap();
    assert_eq!(seen, ["0123456789", "ok"]);
}

fn tmp_file(name: &str, content: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mc-chat-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("s.jsonl");
    std::fs::write(&path, content).unwrap();
    path
}

#[test]
fn reading_a_big_file_keeps_only_the_tail_and_skips_its_partial_first_line() {
    let all: Vec<Value> = (0..20).map(|n| user(&format!("u{n:02}"), json!(format!("message {n:02}")))).collect();
    let text = lines(&all);
    let path = tmp_file("tail", &text);
    let one_line = text.lines().next().unwrap().len() as u64 + 1;
    // Quattro righe e mezza: la mezza e' la prima e si scarta.
    let items = read_tail(&path, one_line * 4 + one_line / 2).unwrap();
    assert_eq!(ids(&items), ["prompt:t:u16", "prompt:t:u17", "prompt:t:u18", "prompt:t:u19"]);
    assert_eq!(read_tail(&path, u64::MAX).unwrap().len(), 20);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_missing_transcript_is_an_italian_error() {
    let missing = std::env::temp_dir().join("mc-chat-does-not-exist").join("s.jsonl");
    let error = read_tail(&missing, 1024).unwrap_err();
    assert!(error.starts_with("Transcript non leggibile"), "{error}");
}

fn states(items: &[ChatItem]) -> Vec<(&str, &QuestionState)> {
    items
        .iter()
        .filter_map(|item| match item {
            ChatItem::Question { id, state, .. } => Some((id.as_str(), state)),
            _ => None,
        })
        .collect()
}

#[test]
fn questions_and_plans_keep_the_answer_after_a_restart() {
    let ask = |id: &str| {
        let options = json!([{ "label": "A", "description": "a" }, { "label": "B", "description": "b" }]);
        let input = json!({ "questions": [{ "question": "Quale?", "options": options }] });
        assistant(id, json!([{ "type": "tool_use", "id": id, "name": "AskUserQuestion", "input": input }]))
    };
    let plan = |id: &str, input: Value| {
        assistant(id, json!([{ "type": "tool_use", "id": id, "name": "ExitPlanMode", "input": input }]))
    };
    let refused = |id: &str, reason: &str| {
        let block = json!({ "type": "tool_result", "tool_use_id": id, "is_error": true, "content": reason });
        user(&format!("r-{id}"), json!([block]))
    };
    let items = history(&lines(&[
        user("u1", json!("vai")),
        ask("q1"),
        tool_result("r1", "q1", "ok", json!({ "answers": { "Quale?": "B" } })),
        plan("p1", json!({ "plan": "# Piano" })),
        refused("p1", "PreToolUse:ExitPlanMode hook error: altro"),
        plan("p2", json!({ "plan": "# Piano 2" })),
        tool_result("r3", "p2", "ok", json!({ "plan": "# Piano 2" })),
        // Claude Code riscrive la chiamata senza l'input: non e' un altro piano.
        plan("p2", json!({})),
        ask("q2"),
        user("u2", json!("lascia stare")),
        ask("q3"),
    ]));
    let picked = QuestionAnswer { key: "0".to_string(), selected: vec!["1".to_string()], text: None };
    let answered = |answers| QuestionState::Answered { reply: QuestionReply::Answer { answers } };
    assert_eq!(
        states(&items),
        [
            ("question:q1", &answered(vec![picked])),
            ("question:p1", &QuestionState::Answered { reply: QuestionReply::Decline { note: None } }),
            ("question:p2", &answered(Vec::new())),
            ("question:q2", &QuestionState::Expired),
            ("question:q3", &QuestionState::InTerminal),
        ]
    );
    assert!(!items.iter().any(|item| matches!(item, ChatItem::Tool { .. })));
}
