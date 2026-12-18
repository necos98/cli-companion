//! Lato client: lo stdin di ogni hook diventa il suo frame, limitato e senza panico.

use super::{frame_of, stdin};
use crate::agents::claude_code::chat::diff::DiffFrame;
use crate::agents::claude_code::chat::frame::{HookFrame, ToolCall};
use crate::agents::claude_code::chat::todo::{TaskStatus, TodoChange, TodoItem};
use crate::agents::claude_code::ClaudeCode;
use crate::agents::ChatBridge;
use crate::chat::{QuestionAnswer, QuestionReply};
use serde_json::{json, Value};

const KIB: usize = 1024;

fn call(id: &str, name: &str, title: Option<&str>, input: &Value) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        name: name.to_string(),
        title: title.map(str::to_string),
        input: serde_json::to_string_pretty(input).unwrap(),
    }
}

fn bridge(raw: &str) -> Option<Value> {
    ClaudeCode.hook_frame(raw)
}

#[test]
fn a_prompt_becomes_a_prompt_frame() {
    let frame = frame_of("UserPromptSubmit", json!({ "prompt": "/review src" }));
    assert_eq!(frame, HookFrame::Prompt { text: "/review src".to_string() });
}

#[test]
fn pre_tool_use_carries_the_call_with_a_one_line_title() {
    let input = json!({ "command": "ls  -la\n  /tmp", "description": "list" });
    let frame = frame_of("PreToolUse", json!({ "tool_name": "Bash", "tool_input": input, "tool_use_id": "toolu_1" }));
    assert_eq!(frame, HookFrame::ToolStart { call: call("toolu_1", "Bash", Some("ls -la /tmp"), &input) });
}

#[test]
fn a_bash_result_shows_stdout_and_stderr() {
    let frame = frame_of(
        "PostToolUse",
        json!({
            "tool_name": "Bash", "tool_input": { "command": "make" }, "tool_use_id": "toolu_1",
            "tool_response": { "stdout": "built", "stderr": "warn: x", "interrupted": false, "isImage": false },
        }),
    );
    let HookFrame::ToolDone { output, diffs, truncated, .. } = frame else { panic!("ToolDone") };
    assert_eq!(output.as_deref(), Some("built\nwarn: x"));
    assert!(diffs.is_empty() && !truncated);
}

#[test]
fn an_edit_result_becomes_a_unified_diff_without_the_whole_file() {
    let frame = frame_of(
        "PostToolUse",
        json!({
            "tool_name": "Edit", "tool_use_id": "toolu_2",
            "tool_input": { "file_path": "src/a.rs", "old_string": "old", "new_string": "new" },
            "tool_response": {
                "filePath": "src/a.rs", "originalFile": "the whole file",
                "structuredPatch": [
                    { "oldStart": 3, "oldLines": 2, "newStart": 3, "newLines": 2, "lines": ["-old", "+new", " ctx"] },
                    { "oldStart": 9, "oldLines": 1, "newStart": 9, "newLines": 1, "lines": ["-a", "+b"] },
                ],
            },
        }),
    );
    let HookFrame::ToolDone { output, diffs, .. } = frame else { panic!("ToolDone") };
    assert_eq!(output, None);
    assert_eq!(
        diffs,
        [DiffFrame {
            path: "src/a.rs".to_string(),
            patch: "@@ -3,2 +3,2 @@\n-old\n+new\n ctx\n@@ -9,1 +9,1 @@\n-a\n+b".to_string(),
            truncated: false,
        }]
    );
}

#[test]
fn a_created_file_is_shown_as_all_added_lines() {
    let frame = frame_of(
        "PostToolUse",
        json!({
            "tool_name": "Write", "tool_use_id": "toolu_3",
            "tool_input": { "file_path": "new.txt", "content": "one\ntwo\n" },
            "tool_response": { "type": "create", "filePath": "new.txt", "structuredPatch": [] },
        }),
    );
    let HookFrame::ToolDone { diffs, .. } = frame else { panic!("ToolDone") };
    assert_eq!(diffs[0].patch, "@@ -0,0 +1,2 @@\n+one\n+two");
}

#[test]
fn other_tool_responses_are_shown_as_text() {
    let done = |response: Value| {
        let frame = frame_of(
            "PostToolUse",
            json!({ "tool_name": "mcp__x__y", "tool_input": {}, "tool_use_id": "t", "tool_response": response }),
        );
        let HookFrame::ToolDone { output, .. } = frame else { panic!("ToolDone") };
        output
    };
    assert_eq!(done(json!("plain text")).as_deref(), Some("plain text"));
    assert_eq!(
        done(json!([{ "type": "text", "text": "a" }, { "type": "text", "text": "b" }])).as_deref(),
        Some("a\nb")
    );
    assert_eq!(done(json!({ "k": 1 })).as_deref(), Some("{\n  \"k\": 1\n}"));
    assert_eq!(done(json!(null)), None);
    assert_eq!(done(json!("  ")), None);
}

#[test]
fn a_failure_and_an_interruption_carry_the_error() {
    let fields = |interrupt: Value| {
        json!({
            "tool_name": "Bash", "tool_input": { "command": "sleep 9" }, "tool_use_id": "toolu_4",
            "error": "Command failed", "is_interrupt": interrupt,
        })
    };
    let input = json!({ "command": "sleep 9" });
    assert_eq!(
        frame_of("PostToolUseFailure", fields(json!(false))),
        HookFrame::ToolFailed {
            call: call("toolu_4", "Bash", Some("sleep 9"), &input),
            error: "Command failed".to_string(),
            interrupt: false,
        }
    );
    let HookFrame::ToolFailed { interrupt, .. } = frame_of("PostToolUseFailure", fields(json!(true))) else {
        panic!("ToolFailed")
    };
    assert!(interrupt);
}

#[test]
fn stop_carries_the_final_message_when_there_is_one() {
    assert_eq!(
        frame_of("Stop", json!({ "last_assistant_message": "All done.", "stop_hook_active": false })),
        HookFrame::Stop { text: Some("All done.".to_string()) }
    );
    assert_eq!(frame_of("Stop", json!({})), HookFrame::Stop { text: None });
    assert_eq!(frame_of("Stop", json!({ "last_assistant_message": "  " })), HookFrame::Stop { text: None });
}

#[test]
fn stop_failure_carries_error_and_details() {
    assert_eq!(
        frame_of("StopFailure", json!({ "error": "rate_limit", "error_details": "429 Too Many Requests" })),
        HookFrame::StopFailed { error: "rate_limit".to_string(), details: Some("429 Too Many Requests".to_string()) }
    );
    assert_eq!(
        frame_of("StopFailure", json!({ "error": "server_error" })),
        HookFrame::StopFailed { error: "server_error".to_string(), details: None }
    );
    assert_eq!(bridge(&stdin("StopFailure", json!({}))), None);
}

#[test]
fn task_hooks_and_task_tools_become_list_changes() {
    let upsert = |id: &str, subject: Option<&str>, status| HookFrame::Todo {
        change: TodoChange::Upsert { id: id.to_string(), subject: subject.map(str::to_string), status: Some(status) },
    };
    assert_eq!(
        frame_of("TaskCreated", json!({ "task_id": "1", "task_subject": "Write tests", "task_description": "d" })),
        upsert("1", Some("Write tests"), TaskStatus::Pending)
    );
    assert_eq!(
        frame_of("TaskCompleted", json!({ "task_id": 2, "task_subject": "Ship" })),
        upsert("2", Some("Ship"), TaskStatus::Completed)
    );
    assert_eq!(
        frame_of(
            "PostToolUse",
            json!({
                "tool_name": "TaskUpdate", "tool_use_id": "t",
                "tool_input": { "taskId": "3", "status": "in_progress" }, "tool_response": {},
            })
        ),
        upsert("3", None, TaskStatus::InProgress)
    );
    assert_eq!(
        frame_of(
            "PostToolUse",
            json!({
                "tool_name": "TodoWrite", "tool_use_id": "t", "tool_response": {},
                "tool_input": { "todos": [
                    { "content": "a", "status": "completed" }, { "content": "b", "status": "pending" }, { "status": "pending" },
                ] },
            })
        ),
        HookFrame::Todo {
            change: TodoChange::Replace {
                items: vec![
                    TodoItem { text: "a".to_string(), status: TaskStatus::Completed },
                    TodoItem { text: "b".to_string(), status: TaskStatus::Pending },
                ],
            }
        }
    );
}

#[test]
fn the_task_tools_are_not_shown_as_tools() {
    for tool in ["TaskCreate", "TaskUpdate", "TodoWrite"] {
        let raw = |event: &str| {
            stdin(event, json!({ "tool_name": tool, "tool_input": {}, "tool_use_id": "t", "tool_response": {} }))
        };
        assert_eq!(bridge(&raw("PreToolUse")), None, "{tool}");
        assert_eq!(bridge(&raw("PostToolUseFailure")), None, "{tool}");
    }
    let create = stdin(
        "PostToolUse",
        json!({ "tool_name": "TaskCreate", "tool_input": { "subject": "x" }, "tool_use_id": "t", "tool_response": {} }),
    );
    assert_eq!(bridge(&create), None);
}

#[test]
fn message_display_carries_the_batch() {
    assert_eq!(
        frame_of(
            "MessageDisplay",
            json!({ "turn_id": "t", "message_id": "msg_1", "index": 2, "final": true, "delta": "last line" })
        ),
        HookFrame::Text { message_id: "msg_1".to_string(), index: 2, delta: "last line".to_string(), last: true }
    );
    // Il gruppo finale puo' essere vuoto e `final` puo' mancare.
    assert_eq!(
        frame_of("MessageDisplay", json!({ "message_id": "msg_1", "index": 0 })),
        HookFrame::Text { message_id: "msg_1".to_string(), index: 0, delta: String::new(), last: false }
    );
}

#[test]
fn the_bridge_returns_the_frame_as_json_without_the_transcript_path() {
    let wire = bridge(&stdin("UserPromptSubmit", json!({ "prompt": "hi" }))).unwrap();
    assert_eq!(wire, json!({ "k": "prompt", "text": "hi" }));
    assert!(!wire.to_string().contains("transcript"));
}

#[test]
fn subagent_events_are_not_shown() {
    let from_subagent = stdin(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_input": {}, "tool_use_id": "t", "agent_id": "agent-7", "agent_type": "explorer" }),
    );
    assert_eq!(bridge(&from_subagent), None);
    let empty_agent = stdin("UserPromptSubmit", json!({ "prompt": "hi", "agent_id": "" }));
    assert!(bridge(&empty_agent).is_some());
}

#[test]
fn malformed_unknown_or_incomplete_stdin_gives_nothing() {
    for raw in ["", "not json", "[1]", "null", "{}", "\"x\"", "{\"hook_event_name\":3}"] {
        assert_eq!(bridge(raw), None, "{raw:?}");
    }
    for event in ["SessionStart", "Notification", "SomethingNew"] {
        assert_eq!(bridge(&stdin(event, json!({}))), None, "{event}");
    }
    let cases = [
        ("UserPromptSubmit", json!({ "prompt": "  " })),
        ("UserPromptSubmit", json!({ "prompt": 5 })),
        ("PreToolUse", json!({ "tool_name": "Bash" })),
        ("PreToolUse", json!({ "tool_use_id": "t" })),
        ("PreToolUse", json!({ "tool_name": "Bash", "tool_use_id": "x".repeat(101) })),
        ("MessageDisplay", json!({ "index": 0 })),
        ("MessageDisplay", json!({ "message_id": "m", "index": -1 })),
        ("MessageDisplay", json!({ "message_id": "m", "index": "0" })),
        ("TaskCreated", json!({ "task_subject": "x" })),
    ];
    for (event, fields) in cases {
        assert_eq!(bridge(&stdin(event, fields.clone())), None, "{event} {fields}");
    }
}

#[test]
fn a_byte_order_mark_is_tolerated() {
    let raw = format!("\u{feff}{}", stdin("UserPromptSubmit", json!({ "prompt": "hi" })));
    assert!(bridge(&raw).is_some());
}

#[test]
fn every_text_is_cut_on_a_character_boundary() {
    // Tre byte per carattere: il tetto cade a meta' di un carattere.
    let long = "\u{20ac}".repeat(40_000);
    let prompt = frame_of("UserPromptSubmit", json!({ "prompt": long }));
    assert_eq!(prompt, HookFrame::Prompt { text: "\u{20ac}".repeat(32 * KIB / 3) });

    let input = json!({ "note": long, "command": long });
    let output = json!({ "stdout": long, "stderr": "" });
    let HookFrame::ToolDone { call, output, truncated, .. } = frame_of(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": input, "tool_use_id": "t", "tool_response": output }),
    ) else {
        panic!("ToolDone")
    };
    assert!((16 * KIB - 3..=16 * KIB).contains(&call.input.len()));
    assert_eq!(call.title.unwrap().chars().count(), 200);
    assert!((32 * KIB - 3..=32 * KIB).contains(&output.unwrap().len()));
    assert!(truncated);

    let HookFrame::Text { delta, .. } =
        frame_of("MessageDisplay", json!({ "message_id": "m", "index": 0, "delta": long }))
    else {
        panic!("Text")
    };
    assert!((16 * KIB - 3..=16 * KIB).contains(&delta.len()));
    let HookFrame::ToolFailed { error, .. } = frame_of(
        "PostToolUseFailure",
        json!({ "tool_name": "Bash", "tool_input": {}, "tool_use_id": "t", "error": long }),
    ) else {
        panic!("ToolFailed")
    };
    assert!((4 * KIB - 3..=4 * KIB).contains(&error.len()));
}

#[test]
fn a_huge_diff_is_capped() {
    let lines: Vec<String> = (0..5000).map(|n| format!("+line number {n} {}", "x".repeat(60))).collect();
    let frame = frame_of(
        "PostToolUse",
        json!({
            "tool_name": "Edit", "tool_input": {}, "tool_use_id": "t",
            "tool_response": { "filePath": "big.rs", "structuredPatch": [
                { "oldStart": 1, "oldLines": 0, "newStart": 1, "newLines": 5000, "lines": lines },
            ] },
        }),
    );
    let HookFrame::ToolDone { diffs, .. } = frame else { panic!("ToolDone") };
    assert!(diffs[0].truncated);
    assert!(diffs[0].patch.len() <= 96 * KIB);
    assert!(diffs[0].patch.starts_with("@@ -1,0 +1,5000 @@\n+line number 0"));
}

#[test]
fn a_frame_over_the_total_cap_drops_its_diffs_and_says_so() {
    // Ogni carattere di controllo pesa 6 byte serializzato in JSON: un diff entro
    // il suo tetto (96 KiB) porta il frame a ~576 KiB, oltre il tetto totale.
    let noisy = format!("+{}", "\u{1}".repeat(30 * KIB));
    let raw = stdin(
        "PostToolUse",
        json!({
            "tool_name": "Edit", "tool_input": {}, "tool_use_id": "t",
            "tool_response": { "filePath": "a.rs", "structuredPatch": [
                { "oldStart": 1, "oldLines": 0, "newStart": 1, "newLines": 4, "lines": [noisy, noisy, noisy, noisy] },
            ] },
        }),
    );
    let wire = bridge(&raw).unwrap();
    assert!(wire.to_string().len() <= 384 * KIB);
    assert_eq!(wire["diffs"], json!([]));
    assert_eq!(wire["truncated"], true);
    assert_eq!(wire["call"]["id"], "t");
}

fn plan_tool(event: &str, extra: Value) -> HookFrame {
    let mut fields = json!({ "tool_name": "ExitPlanMode", "tool_input": {}, "tool_use_id": "toolu_p" });
    fields.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    frame_of(event, fields)
}

#[test]
fn a_question_is_asked_and_settled_instead_of_shown_as_a_tool() {
    let input = json!({ "questions": [{ "question": "Quale?", "options": [{ "label": "A", "description": "a" }] }] });
    let tool = json!({ "tool_name": "AskUserQuestion", "tool_input": input, "tool_use_id": "toolu_q" });
    let HookFrame::Asked { request } = frame_of("PreToolUse", tool.clone()) else { panic!("domanda attesa") };
    assert_eq!((request.call.as_deref(), request.fields.len()), (Some("toolu_q"), 1));
    let mut done = tool.clone();
    done["tool_response"] = json!({ "answers": { "Quale?": "A" } });
    let picked = QuestionAnswer { key: "0".to_string(), selected: vec!["0".to_string()], text: None };
    let reply = Some(QuestionReply::Answer { answers: vec![picked] });
    assert_eq!(frame_of("PostToolUse", done), HookFrame::Settled { request: request.clone(), reply });
    let mut failed = tool;
    failed["error"] = json!("declined");
    assert_eq!(frame_of("PostToolUseFailure", failed), HookFrame::Settled { request, reply: None });
    // Una domanda che la chat non sa mostrare resta uno strumento come gli altri.
    let odd = json!({ "tool_name": "AskUserQuestion", "tool_input": {}, "tool_use_id": "toolu_q" });
    assert!(matches!(frame_of("PreToolUse", odd), HookFrame::ToolStart { .. }));
}

#[test]
fn a_plan_is_approved_by_its_result_and_sent_back_by_an_error() {
    let plan = json!({ "tool_input": { "plan": "# Piano" } });
    assert!(matches!(plan_tool("PreToolUse", plan.clone()), HookFrame::Asked { .. }));
    let approved = plan_tool("PostToolUse", json!({ "tool_response": { "plan": "# Piano" } }));
    let HookFrame::Settled { request, reply } = approved else { panic!("piano atteso") };
    assert_eq!(
        (request.body.as_deref(), reply),
        (Some("# Piano"), Some(QuestionReply::Answer { answers: Vec::new() }))
    );
    let failed = |interrupt: bool| {
        let mut fields = plan.clone();
        fields["error"] = json!("no");
        fields["is_interrupt"] = json!(interrupt);
        plan_tool("PostToolUseFailure", fields)
    };
    let HookFrame::Settled { reply, .. } = failed(false) else { panic!("piano atteso") };
    assert_eq!(reply, Some(QuestionReply::Decline { note: None }));
    assert!(matches!(failed(true), HookFrame::Settled { reply: None, .. }), "un'interruzione non e' una scelta");
}
