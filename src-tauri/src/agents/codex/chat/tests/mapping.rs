use super::super::mapping::{local_user_id, Conversation};
use super::{apply, conversation_for, feed, kinds, lines, WORK_DIR};
use crate::chat::{
    ChatEvent, ChatItem, ChatOrigin, ChatSessionUsage, ChatUsage, NoticeLevel, PermissionDecision, PermissionState,
    TodoStatus, ToolStatus, TurnOutcome,
};
use serde_json::{json, Value};

const TEXT: &str = include_str!("fixtures/turn_text.jsonl");
const COMMAND: &str = include_str!("fixtures/turn_command.jsonl");
const PATCHES: &str = include_str!("fixtures/turn_patches.jsonl");
const FAILED: &str = include_str!("fixtures/turn_failed.jsonl");

const THREAD: &str = "thr-1";

fn followed() -> Conversation {
    let mut conversation = Conversation::new();
    conversation.follow(THREAD, Some(WORK_DIR));
    conversation
}

fn notify(conversation: &mut Conversation, method: &str, params: Value) -> Vec<ChatEvent> {
    conversation.apply_notification(method, &params)
}

fn find_item<'a>(items: &'a [ChatItem], id: &str) -> &'a ChatItem {
    items.iter().find(|item| item.id() == id).unwrap_or_else(|| panic!("manca {id}: {items:?}"))
}

#[test]
fn a_recorded_turn_becomes_the_message_the_reasoning_the_answer_and_the_end_of_the_turn() {
    let mut conversation = conversation_for(TEXT);
    feed(&mut conversation, TEXT);
    let items = conversation.items();
    assert_eq!(kinds(&items), ["user", "reasoning", "assistant", "turn-end"]);
    // Il messaggio porta l'id della chat (`cli-companion:test-1`): viene dalla chat.
    assert!(matches!(&items[0], ChatItem::User { text, origin: ChatOrigin::Chat, .. } if text == "ciao dal client"));
    assert!(matches!(
        &items[1],
        ChatItem::Reasoning { text, streaming: false, .. } if text == "Ragiono sulla richiesta. "
    ));
    assert!(matches!(
        &items[2],
        ChatItem::Assistant { text, streaming: false, .. } if text == "Risposta di prova dal provider finto, in streaming."
    ));
    assert!(matches!(
        &items[3],
        ChatItem::TurnEnd {
            outcome: TurnOutcome::Ok,
            usage: Some(ChatUsage { input_tokens: 120, output_tokens: 30 }),
            ..
        }
    ));
    assert_eq!(conversation.active_turn(), None);
}

#[test]
fn streamed_text_is_one_upsert_then_appended_deltas() {
    let mut conversation = conversation_for(TEXT);
    let events = feed(&mut conversation, TEXT);
    let appended: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            ChatEvent::AppendText { id, delta } if id.starts_with("text:") => Some(delta.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(appended, ["di ", "prova ", "dal ", "provider ", "finto, ", "in ", "streaming."]);
    let first_text = events
        .iter()
        .find_map(|event| match event {
            ChatEvent::Upsert { item: ChatItem::Assistant { text, streaming: true, .. } } => Some(text.as_str()),
            _ => None,
        })
        .expect("il testo nasce in streaming");
    assert_eq!(first_text, "Risposta ");
}

#[test]
fn messages_typed_in_the_terminal_are_marked_as_such() {
    let mut conversation = conversation_for(COMMAND);
    feed(&mut conversation, COMMAND);
    let origins: Vec<ChatOrigin> = conversation
        .items()
        .iter()
        .filter_map(|item| match item {
            ChatItem::User { origin, .. } => Some(*origin),
            _ => None,
        })
        .collect();
    assert_eq!(origins, [ChatOrigin::Terminal, ChatOrigin::Terminal]);
}

#[test]
fn a_command_shows_what_a_person_would_read_and_its_outcome() {
    let mut conversation = conversation_for(COMMAND);
    feed(&mut conversation, COMMAND);
    let items = conversation.items();
    let ChatItem::Tool { id, name, title, input, status, output, .. } = find_item(&items, "tool:call_18") else {
        panic!("{items:?}")
    };
    assert_eq!((id.as_str(), name.as_str()), ("tool:call_18", "exec_command"));
    assert_eq!(title.as_deref(), Some("echo ciao > out1.txt"));
    // L'input e' la riga vera, con la shell che Codex ha scelto.
    assert!(input.contains("pwsh.exe") && input.contains("echo ciao > out1.txt"), "{input}");
    assert_eq!((*status, output.as_deref()), (ToolStatus::Done, None));
    // Un comando rifiutato e' un errore con il motivo.
    let ChatItem::Tool { status, output, .. } = find_item(&items, "tool:call_20") else { panic!("{items:?}") };
    assert_eq!((*status, output.as_deref()), (ToolStatus::Error, Some("Rifiutato")));
}

#[test]
fn a_command_approval_is_a_card_with_the_offered_answers_closed_when_answered_elsewhere() {
    let mut conversation = conversation_for(COMMAND);
    let messages = lines(COMMAND);
    let mut seen = Vec::new();
    for message in &messages {
        let events = apply(&mut conversation, message);
        if message["method"] == "item/commandExecution/requestApproval" {
            let ChatEvent::Upsert { item } = &events[0] else { panic!("{events:?}") };
            seen.push(item.clone());
        }
    }
    let ChatItem::Permission { id, tool, summary, resources, options, state } = &seen[0] else { panic!("{seen:?}") };
    assert_eq!((id.as_str(), tool.as_str()), ("permission:0", "exec_command"));
    assert_eq!(summary, "echo ciao > out1.txt");
    assert_eq!(resources, &[WORK_DIR.to_string()]);
    // `accept` e' offerto, `acceptForSession` no (le regole persistenti non si mostrano).
    assert_eq!(options, &[PermissionDecision::Once, PermissionDecision::Reject]);
    assert_eq!(*state, PermissionState::Open);
    // Il flusso registrato la chiude con `serverRequest/resolved`, senza una risposta della chat.
    let items = conversation.items();
    assert!(matches!(find_item(&items, "permission:0"), ChatItem::Permission { state: PermissionState::Expired, .. }));
    assert!(matches!(find_item(&items, "permission:1"), ChatItem::Permission { state: PermissionState::Expired, .. }));
}

#[test]
fn answering_from_the_chat_marks_the_card_and_the_later_resolution_changes_nothing() {
    let mut conversation = followed();
    let params = json!({ "threadId": THREAD, "itemId": "c1", "command": "ls", "cwd": WORK_DIR,
        "availableDecisions": ["accept", "acceptForSession", "cancel"] });
    let events = conversation.apply_request(&json!(5), "item/commandExecution/requestApproval", &params);
    let ChatEvent::Upsert { item: ChatItem::Permission { options, .. } } = &events[0] else { panic!("{events:?}") };
    assert_eq!(options, &[PermissionDecision::Once, PermissionDecision::Always, PermissionDecision::Reject]);
    let pending = conversation.pending_request("permission:5").expect("richiesta aperta");
    assert_eq!(pending.rpc_id, json!(5));
    let answered = conversation.answered("permission:5", PermissionDecision::Always);
    assert!(matches!(
        &answered[0],
        ChatEvent::Upsert {
            item: ChatItem::Permission {
                state: PermissionState::Answered { decision: PermissionDecision::Always },
                ..
            }
        }
    ));
    assert!(conversation.pending_request("permission:5").is_none());
    let resolved = notify(&mut conversation, "serverRequest/resolved", json!({ "threadId": THREAD, "requestId": 5 }));
    assert!(resolved.is_empty(), "{resolved:?}");
}

#[test]
fn a_file_approval_offers_the_session_answer_and_names_the_files() {
    let mut conversation = conversation_for(PATCHES);
    let mut card = None;
    for message in lines(PATCHES) {
        let events = apply(&mut conversation, &message);
        if card.is_none() && message["method"] == "item/fileChange/requestApproval" {
            card = events.into_iter().find_map(|event| match event {
                ChatEvent::Upsert { item } => Some(item),
                _ => None,
            });
        }
    }
    let ChatItem::Permission { tool, summary, resources, options, .. } = card.expect("la card") else { panic!() };
    assert_eq!((tool.as_str(), summary.as_str()), ("apply_patch", "Modifiche ai file"));
    assert_eq!(resources, ["new.txt"]);
    assert_eq!(options, [PermissionDecision::Once, PermissionDecision::Always, PermissionDecision::Reject]);
}

#[test]
fn file_changes_become_unified_diffs_with_paths_relative_to_the_working_folder() {
    let mut conversation = conversation_for(PATCHES);
    feed(&mut conversation, PATCHES);
    let items = conversation.items();
    let diffs: Vec<(String, String)> = items
        .iter()
        .filter_map(|item| match item {
            ChatItem::Tool { name, diffs, status: ToolStatus::Done, .. } if name == "apply_patch" => {
                Some(diffs.iter().map(|diff| (diff.path.clone(), diff.patch.clone())).collect::<Vec<_>>())
            }
            _ => None,
        })
        .flatten()
        .collect();
    let paths: Vec<&str> = diffs.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(paths, ["new.txt", "edit.txt", "del.txt"]);
    assert_eq!(diffs[0].1, "--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,1 @@\n+contenuto-nuovo\n");
    assert_eq!(diffs[1].1, "--- a/edit.txt\n+++ b/edit.txt\n@@ -1,3 +1,3 @@\n prima\n-alfa\n+BETA\n ultima\n");
    assert_eq!(diffs[2].1, "--- a/del.txt\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-da cancellare\n");
}

#[test]
fn a_failed_turn_has_one_retry_notice_one_error_and_a_failed_end() {
    let mut conversation = conversation_for(FAILED);
    feed(&mut conversation, FAILED);
    let items = conversation.items();
    // Cinque tentativi sono un solo avviso, che si aggiorna.
    assert_eq!(kinds(&items), ["user", "notice", "notice", "turn-end"]);
    let ChatItem::Notice { level, text, .. } = &items[1] else { panic!("{items:?}") };
    assert_eq!((*level, text.as_str()), (NoticeLevel::Warn, "Reconnecting... 5/5"));
    let ChatItem::Notice { level, text, .. } = &items[2] else { panic!("{items:?}") };
    assert_eq!(*level, NoticeLevel::Error);
    assert_eq!(text, "stream disconnected before completion: Errore simulato dal provider finto");
    assert!(matches!(&items[3], ChatItem::TurnEnd { outcome: TurnOutcome::Failed, usage: None, .. }));
}

#[test]
fn the_same_messages_applied_twice_leave_the_same_conversation() {
    let mut once = conversation_for(PATCHES);
    feed(&mut once, PATCHES);
    let mut twice = conversation_for(PATCHES);
    feed(&mut twice, PATCHES);
    feed(&mut twice, PATCHES);
    // Gli id sono stabili: le notifiche ripetute sostituiscono (i permessi tornano chiusi dal `resolved`).
    assert_eq!(once.items(), twice.items());
}

#[test]
fn deltas_for_an_item_that_is_already_complete_are_ignored() {
    let mut conversation = followed();
    let done = json!({ "item": { "type": "agentMessage", "id": "m1", "text": "Fatto." }, "threadId": THREAD });
    notify(&mut conversation, "item/completed", done);
    let late = json!({ "threadId": THREAD, "itemId": "m1", "delta": " di nuovo" });
    assert!(notify(&mut conversation, "item/agentMessage/delta", late).is_empty());
    assert!(matches!(&conversation.items()[0], ChatItem::Assistant { text, .. } if text == "Fatto."));
}

#[test]
fn reasoning_parts_are_separated_and_the_raw_text_yields_to_the_summary() {
    let mut conversation = followed();
    let summary =
        |index: i64, text: &str| json!({ "threadId": THREAD, "itemId": "r1", "delta": text, "summaryIndex": index });
    let raw = json!({ "threadId": THREAD, "itemId": "r1", "delta": "testo grezzo", "contentIndex": 0 });
    notify(&mut conversation, "item/reasoning/summaryTextDelta", summary(0, "Prima parte."));
    assert!(notify(&mut conversation, "item/reasoning/textDelta", raw).is_empty());
    let events = notify(&mut conversation, "item/reasoning/summaryTextDelta", summary(1, "Seconda."));
    assert_eq!(events, [ChatEvent::AppendText { id: "reasoning:r1".to_string(), delta: "\n\nSeconda.".to_string() }]);
    let items = conversation.items();
    assert!(
        matches!(&items[0], ChatItem::Reasoning { text, streaming: true, .. } if text == "Prima parte.\n\nSeconda.")
    );
}

#[test]
fn an_empty_reasoning_or_message_shows_nothing_and_a_finished_empty_one_removes_the_started_one() {
    let mut conversation = followed();
    let started =
        json!({ "item": { "type": "reasoning", "id": "r2", "summary": [], "content": [] }, "threadId": THREAD });
    assert!(notify(&mut conversation, "item/started", started.clone()).is_empty());
    assert!(conversation.items().is_empty());
    // Un riassunto che arriva a flusso e poi si chiude vuoto (testo cifrato) sparisce.
    notify(
        &mut conversation,
        "item/reasoning/summaryTextDelta",
        json!({ "threadId": THREAD, "itemId": "r2", "delta": "x", "summaryIndex": 0 }),
    );
    assert_eq!(conversation.items().len(), 1);
    let events = notify(&mut conversation, "item/completed", started);
    assert_eq!(events, [ChatEvent::Remove { id: "reasoning:r2".to_string() }]);
    assert!(conversation.items().is_empty());
}

#[test]
fn a_message_sent_from_the_chat_shows_at_once_and_the_server_copy_replaces_it() {
    let mut conversation = followed();
    let (local, events) = conversation.sent_from_chat("cli-companion:1-0", "ciao");
    assert_eq!(local, local_user_id("cli-companion:1-0"));
    assert!(matches!(&events[0], ChatEvent::Upsert { item: ChatItem::User { origin: ChatOrigin::Chat, .. } }));
    let echoed = json!({ "item": { "type": "userMessage", "id": "u1", "clientId": "cli-companion:1-0",
        "content": [{ "type": "text", "text": "ciao" }] }, "threadId": THREAD });
    let events = notify(&mut conversation, "item/started", echoed);
    assert_eq!(events[0], ChatEvent::Remove { id: local.clone() });
    let items = conversation.items();
    assert_eq!(items.len(), 1);
    assert!(
        matches!(&items[0], ChatItem::User { id, text, origin: ChatOrigin::Chat, .. } if id == "user:u1" && text == "ciao")
    );
    // Un invio non riuscito toglie l'anteprima.
    let (local, _) = conversation.sent_from_chat("cli-companion:1-1", "ancora");
    assert_eq!(conversation.unsent(&local), [ChatEvent::Remove { id: local.clone() }]);
}

#[test]
fn the_plan_becomes_a_todo_list() {
    let mut conversation = followed();
    let plan = json!({ "threadId": THREAD, "turnId": "t1", "explanation": null, "plan": [
        { "step": "Leggere", "status": "completed" },
        { "step": "Scrivere", "status": "inProgress" },
        { "step": "Provare", "status": "pending" } ] });
    notify(&mut conversation, "turn/plan/updated", plan);
    let items = conversation.items();
    let ChatItem::Todo { id, items: entries } = &items[0] else { panic!("{items:?}") };
    assert_eq!(id, "todo:t1");
    let statuses: Vec<TodoStatus> = entries.iter().map(|entry| entry.status).collect();
    assert_eq!(statuses, [TodoStatus::Done, TodoStatus::InProgress, TodoStatus::Pending]);
}

#[test]
fn a_turn_that_ends_early_closes_what_it_left_open() {
    let mut conversation = followed();
    notify(
        &mut conversation,
        "turn/started",
        json!({ "threadId": THREAD, "turn": { "id": "t9", "status": "inProgress" } }),
    );
    assert_eq!(conversation.active_turn(), Some("t9"));
    let running = json!({ "item": { "type": "commandExecution", "id": "c9", "command": "sleep 99", "status": "inProgress" }, "threadId": THREAD });
    notify(&mut conversation, "item/started", running);
    notify(&mut conversation, "item/agentMessage/delta", json!({ "threadId": THREAD, "itemId": "m9", "delta": "Sto" }));
    conversation.apply_request(
        &json!(9),
        "item/fileChange/requestApproval",
        &json!({ "threadId": THREAD, "itemId": "x" }),
    );
    conversation.apply_request(
        &json!(10),
        "item/tool/requestUserInput",
        &json!({ "threadId": THREAD,
        "questions": [{ "question": "Quale?", "options": [{ "label": "A" }, { "label": "B" }] }] }),
    );
    let choices = vec!["A".to_string(), "B".to_string()];
    let card = ChatItem::terminal_question("question:10".to_string(), "Quale?".to_string(), choices);
    assert!(conversation.items().contains(&card));
    notify(
        &mut conversation,
        "turn/completed",
        json!({ "threadId": THREAD, "turn": { "id": "t9", "status": "interrupted" } }),
    );
    let items = conversation.items();
    assert_eq!(kinds(&items), ["tool", "assistant", "permission", "turn-end"]);
    assert!(
        matches!(&items[0], ChatItem::Tool { status: ToolStatus::Error, output: Some(text), .. } if text == "Interrotto")
    );
    assert!(matches!(&items[1], ChatItem::Assistant { streaming: false, .. }));
    assert!(matches!(&items[2], ChatItem::Permission { state: PermissionState::Expired, .. }));
    assert!(matches!(&items[3], ChatItem::TurnEnd { outcome: TurnOutcome::Interrupted, .. }));
    assert_eq!(conversation.active_turn(), None);
    assert!(conversation.pending_request("permission:9").is_none());
}

#[test]
fn other_threads_and_unknown_notifications_are_ignored() {
    let mut conversation = followed();
    let foreign = json!({ "item": { "type": "agentMessage", "id": "m", "text": "altro" }, "threadId": "altro-thread" });
    assert!(notify(&mut conversation, "item/completed", foreign).is_empty());
    assert!(notify(&mut conversation, "item/novita/boh", json!({ "threadId": THREAD, "x": 1 })).is_empty());
    assert!(notify(&mut conversation, "item/completed", json!({ "threadId": THREAD })).is_empty());
    let unknown_item = json!({ "item": { "type": "tipoNuovo", "id": "z" }, "threadId": THREAD });
    assert!(notify(&mut conversation, "item/completed", unknown_item).is_empty());
    // Una richiesta a cui risponde il programma, o di un altro thread.
    assert!(conversation.apply_request(&json!(1), "item/tool/call", &json!({ "threadId": THREAD })).is_empty());
    assert!(conversation
        .apply_request(&json!(2), "item/commandExecution/requestApproval", &json!({ "threadId": "altro" }))
        .is_empty());
    assert!(conversation.items().is_empty());
}

#[test]
fn a_repeated_warning_is_shown_once_and_an_unknown_one_without_thread_is_welcome() {
    let mut conversation = followed();
    let warning = json!({ "message": "Metadati del modello non trovati" });
    assert_eq!(notify(&mut conversation, "warning", warning.clone()).len(), 1);
    assert!(notify(&mut conversation, "warning", warning).is_empty());
    let other = json!({ "threadId": "altro", "message": "di un altro thread" });
    assert!(notify(&mut conversation, "warning", other).is_empty());
}

#[test]
fn following_another_thread_starts_the_conversation_over() {
    let mut conversation = followed();
    notify(
        &mut conversation,
        "item/completed",
        json!({ "item": { "type": "agentMessage", "id": "m", "text": "uno" }, "threadId": THREAD }),
    );
    assert!(!conversation.follow(THREAD, None));
    assert_eq!(conversation.items().len(), 1);
    assert!(conversation.follow("thr-2", Some("D:\\altro")));
    assert!(conversation.items().is_empty());
    assert_eq!((conversation.thread(), conversation.cwd()), (Some("thr-2"), Some("D:\\altro")));
}

#[test]
fn the_tokens_of_a_turn_are_the_growth_of_the_thread_total() {
    let mut conversation = conversation_for(COMMAND);
    feed(&mut conversation, COMMAND);
    let usages: Vec<ChatUsage> = conversation
        .items()
        .iter()
        .filter_map(|item| match item {
            ChatItem::TurnEnd { usage, .. } => *usage,
            _ => None,
        })
        .collect();
    // Due richieste al modello per turno, da 120 + 30 token: il secondo turno non somma il primo.
    assert_eq!(usages, [ChatUsage { input_tokens: 240, output_tokens: 60 }; 2]);
}

#[test]
fn command_output_grows_while_running_and_the_final_text_takes_over() {
    let command = |status: &str, exit: Value, output: Value| {
        json!({ "item": { "type": "commandExecution", "id": "c1", "command": "echo x", "status": status,
            "exitCode": exit, "aggregatedOutput": output, "commandActions": [] }, "threadId": THREAD })
    };
    let delta = |text: &str| json!({ "threadId": THREAD, "itemId": "c1", "delta": text });
    let mut conversation = followed();
    notify(&mut conversation, "item/started", command("inProgress", json!(null), json!(null)));
    notify(&mut conversation, "item/commandExecution/outputDelta", delta("hello-output"));
    let events = notify(&mut conversation, "item/commandExecution/outputDelta", delta("\r\n"));
    assert!(matches!(
        &events[0],
        ChatEvent::Upsert { item: ChatItem::Tool { output: Some(text), status: ToolStatus::Running, .. } }
            if text == "hello-output\r\n"
    ));
    // Se il completamento non porta l'output resta quello raccolto; se lo porta, vale quello.
    notify(&mut conversation, "item/completed", command("completed", json!(0), json!(null)));
    let items = conversation.items();
    assert!(matches!(
        &items[0],
        ChatItem::Tool { output: Some(text), status: ToolStatus::Done, .. } if text == "hello-output\r\n"
    ));
    notify(&mut conversation, "item/completed", command("completed", json!(0), json!("tutto\r\n")));
    assert!(matches!(&conversation.items()[0], ChatItem::Tool { output: Some(text), .. } if text == "tutto\r\n"));
    // Un comando gia' finito non riceve altri pezzi.
    assert!(notify(&mut conversation, "item/commandExecution/outputDelta", delta("tardi")).is_empty());
}

#[test]
fn a_long_command_output_is_not_resent_at_every_chunk() {
    let mut conversation = followed();
    let started = json!({ "item": { "type": "commandExecution", "id": "c2", "command": "build", "status": "inProgress" },
        "threadId": THREAD });
    notify(&mut conversation, "item/started", started);
    let chunk = json!({ "threadId": THREAD, "itemId": "c2", "delta": "x".repeat(9000) });
    assert!(notify(&mut conversation, "item/commandExecution/outputDelta", chunk).is_empty());
}

#[test]
fn usage_reports_latest_context_and_cumulative_thread_tokens() {
    let mut conversation = conversation_for(COMMAND);
    let events = feed(&mut conversation, COMMAND);
    assert_eq!(
        events.iter().rev().find(|event| matches!(event, ChatEvent::UsageUpdated { .. })),
        Some(&ChatEvent::UsageUpdated {
            usage: ChatSessionUsage {
                input_tokens: Some(480),
                output_tokens: Some(120),
                context_tokens: Some(150),
                context_window: Some(258400),
            },
        }),
    );
}
