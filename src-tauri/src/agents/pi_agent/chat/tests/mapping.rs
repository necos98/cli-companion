//! Lato app: i frame dell'estensione diventano elementi stabili e idempotenti.

use super::{apply_all, frame, last, upserts};
use crate::agents::pi_agent::chat::frame::PiFrame;
use crate::agents::pi_agent::chat::mapping::Mirror;
use crate::chat::{ChatEvent, ChatItem, ChatOrigin, ChatUsage, FileDiff, NoticeLevel, ToolStatus, TurnOutcome};
use serde_json::json;

fn assistant(id: &str, text: &str, streaming: bool) -> ChatItem {
    ChatItem::Assistant { id: id.into(), text: text.into(), streaming, truncated: false }
}

fn upsert(item: ChatItem) -> ChatEvent {
    ChatEvent::Upsert { item }
}

fn tool_parts(item: &ChatItem) -> (&str, ToolStatus, Option<&str>, &[FileDiff]) {
    match item {
        ChatItem::Tool { name, status, output, diffs, .. } => {
            (name.as_str(), *status, output.as_deref(), diffs.as_slice())
        }
        other => panic!("non e' uno strumento: {other:?}"),
    }
}

#[test]
fn a_streamed_answer_becomes_deltas_then_the_final_text_and_the_turn_end() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"msg_start","m":{"role":"user","ts":100,"text":"hello","origin":"chat"}}),
            json!({"t":"delta","ts":200,"i":0,"k":"text","d":"Ciao dal finto"}),
            json!({"t":"delta","ts":200,"i":0,"k":"text","d":" modello."}),
            json!({"t":"msg_end","m":{"role":"assistant","ts":200,"blocks":[{"k":"text","text":"Ciao dal finto modello."}],"stop":"stop","error":"","usage":{"input":11,"output":7}}}),
            json!({"t":"settled","aborted":false}),
        ],
    );
    assert_eq!(
        events,
        [
            upsert(ChatItem::User {
                id: "user:100".into(),
                text: "hello".into(),
                origin: ChatOrigin::Chat,
                truncated: false
            }),
            upsert(assistant("text:200:0", "Ciao dal finto", true)),
            ChatEvent::AppendText { id: "text:200:0".into(), delta: " modello.".into() },
            upsert(assistant("text:200:0", "Ciao dal finto modello.", false)),
            upsert(ChatItem::TurnEnd {
                id: "turn:1".into(),
                outcome: TurnOutcome::Ok,
                usage: Some(ChatUsage { input_tokens: 11, output_tokens: 7 }),
            }),
        ]
    );
}

#[test]
fn reasoning_text_and_a_write_tool_with_the_diff_from_its_arguments() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"delta","ts":300,"i":0,"k":"thinking","d":"Penso al file."}),
            json!({"t":"delta","ts":300,"i":1,"k":"text","d":"Scrivo il file."}),
            json!({"t":"msg_end","m":{"role":"assistant","ts":300,"blocks":[{"k":"thinking","text":"Penso al file."},{"k":"text","text":"Scrivo il file."},{"k":"tool","id":"call_1","name":"write","args":{"path":"out.txt","content":"ciao\nmondo\n"}}],"stop":"toolUse","error":"","usage":{"input":11,"output":7}}}),
            json!({"t":"tool_start","id":"call_1","name":"write","args":{"path":"out.txt","content":"ciao\nmondo\n"}}),
            json!({"t":"tool_end","id":"call_1","name":"write","output":"Successfully wrote to out.txt","error":false}),
            json!({"t":"msg_end","m":{"role":"toolResult","ts":301,"id":"call_1","name":"write","output":"Successfully wrote to out.txt","error":false}}),
        ],
    );
    assert_eq!(
        last(&events, "think:300:0"),
        &ChatItem::Reasoning {
            id: "think:300:0".into(),
            text: "Penso al file.".into(),
            streaming: false,
            truncated: false
        }
    );
    assert_eq!(last(&events, "text:300:1"), &assistant("text:300:1", "Scrivo il file.", false));
    let tools: Vec<_> = upserts(&events).into_iter().filter(|item| item.id() == "tool:call_1").collect();
    let statuses: Vec<_> = tools.iter().map(|item| tool_parts(item).1).collect();
    assert_eq!(statuses, [ToolStatus::Pending, ToolStatus::Running, ToolStatus::Done, ToolStatus::Done]);
    // Il risultato arriva due volte (fine dell'esecuzione e messaggio): lo stesso elemento.
    assert_eq!(tools[2], tools[3]);
    let (name, _, output, diffs) = tool_parts(tools[3]);
    assert_eq!((name, output), ("write", Some("Successfully wrote to out.txt")));
    assert_eq!(
        diffs,
        [FileDiff { path: "out.txt".into(), patch: "@@ -0,0 +1,2 @@\n+ciao\n+mondo".into(), truncated: false }]
    );
    let ChatItem::Tool { title, input, .. } = tools[3] else { unreachable!() };
    assert_eq!(title.as_deref(), Some("out.txt"));
    assert!(input.contains("\"content\""), "{input}");
}

#[test]
fn an_edit_shows_the_planned_diff_then_the_patch_pi_applied() {
    let mut mirror = Mirror::default();
    let args = json!({"path":"out.txt","edits":[{"oldText":"ciao","newText":"salve"}]});
    let started = apply_all(&mut mirror, &[json!({"t":"tool_start","id":"call_e","name":"edit","args":args})]);
    let (_, status, _, planned) = tool_parts(last(&started, "tool:call_e"));
    assert_eq!(status, ToolStatus::Running);
    assert_eq!(planned[0].patch, "@@ -1 +1 @@\n-ciao\n+salve");
    let ended = apply_all(
        &mut mirror,
        &[
            json!({"t":"tool_end","id":"call_e","name":"edit","output":"Successfully replaced 1 block(s) in out.txt.","error":false,"patch":"--- out.txt\n+++ out.txt\n@@ -1,2 +1,2 @@\n-ciao\n+salve\n mondo\n"}),
        ],
    );
    let (_, status, _, diffs) = tool_parts(last(&ended, "tool:call_e"));
    assert_eq!(status, ToolStatus::Done);
    assert_eq!(
        diffs,
        [FileDiff { path: "out.txt".into(), patch: "@@ -1,2 +1,2 @@\n-ciao\n+salve\n mondo".into(), truncated: false }]
    );
}

#[test]
fn a_failed_tool_keeps_its_error_and_drops_the_planned_diff() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"tool_start","id":"c","name":"edit","args":{"path":"a.txt","edits":[{"oldText":"x","newText":"y"}]}}),
            json!({"t":"tool_end","id":"c","name":"edit","output":"Could not find the text","error":true}),
            // Un aggiornamento in ritardo non riporta in corso uno strumento finito.
            json!({"t":"tool_update","id":"c","name":"edit","output":"..."}),
        ],
    );
    let (_, status, output, diffs) = tool_parts(last(&events, "tool:c"));
    assert_eq!((status, output, diffs.len()), (ToolStatus::Error, Some("Could not find the text"), 0));
}

#[test]
fn partial_output_of_a_running_tool_replaces_the_previous_one() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"tool_start","id":"b","name":"bash","args":{"command":"npm   test"}}),
            json!({"t":"tool_update","id":"b","name":"bash","output":"riga 1"}),
            json!({"t":"tool_update","id":"b","name":"bash","output":"riga 1\nriga 2"}),
        ],
    );
    let item = last(&events, "tool:b");
    assert_eq!(tool_parts(item).1, ToolStatus::Running);
    assert_eq!(tool_parts(item).2, Some("riga 1\nriga 2"));
    let ChatItem::Tool { title, .. } = item else { unreachable!() };
    assert_eq!(title.as_deref(), Some("npm test"));
}

#[test]
fn an_abort_closes_running_tools_and_ends_the_turn_as_interrupted() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"delta","ts":400,"i":0,"k":"text","d":"parola0 "}),
            json!({"t":"msg_end","m":{"role":"assistant","ts":400,"blocks":[{"k":"text","text":"parola0 "},{"k":"tool","id":"t1","name":"bash","args":{"command":"sleep 9"}},{"k":"tool","id":"t2","name":"bash","args":{"command":"ls"}}],"stop":"toolUse"}}),
            json!({"t":"tool_start","id":"t1","name":"bash","args":{"command":"sleep 9"}}),
            json!({"t":"settled","aborted":true}),
        ],
    );
    assert_eq!(tool_parts(last(&events, "tool:t1")).1, ToolStatus::Error);
    assert_eq!(tool_parts(last(&events, "tool:t1")).2, Some("Interrotto"));
    assert_eq!(tool_parts(last(&events, "tool:t2")).2, Some("Non eseguito"));
    let ChatItem::TurnEnd { outcome, .. } = last(&events, "turn:1") else { panic!("fine turno attesa") };
    assert_eq!(*outcome, TurnOutcome::Interrupted);
}

#[test]
fn an_aborted_stream_is_closed_by_its_final_message() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"delta","ts":5,"i":0,"k":"text","d":"parola0 parola1 "}),
            json!({"t":"msg_end","m":{"role":"assistant","ts":5,"blocks":[{"k":"text","text":"parola0 parola1 "}],"stop":"aborted","error":"Request was aborted"}}),
        ],
    );
    assert_eq!(last(&events, "text:5:0"), &assistant("text:5:0", "parola0 parola1 ", false));
    // Dal vivo la fine del turno la porta `settled`, non il messaggio.
    assert!(upserts(&events).iter().all(|item| !matches!(item, ChatItem::TurnEnd { .. })));
}

#[test]
fn a_provider_error_is_a_notice_and_fails_the_turn_unless_a_retry_succeeds() {
    let error =
        json!({"t":"msg_end","m":{"role":"assistant","ts":1,"blocks":[],"stop":"error","error":"529 overloaded"}});
    let ok = json!({"t":"msg_end","m":{"role":"assistant","ts":2,"blocks":[{"k":"text","text":"ok"}],"stop":"stop"}});
    let settled = json!({"t":"settled","aborted":false});

    let mut mirror = Mirror::default();
    let events = apply_all(&mut mirror, &[error.clone(), settled.clone()]);
    assert_eq!(
        upserts(&events)[0],
        &ChatItem::Notice {
            id: "notice:1".into(),
            level: NoticeLevel::Error,
            text: "Errore del modello: 529 overloaded".into()
        }
    );
    let ChatItem::TurnEnd { outcome, usage, .. } = last(&events, "turn:1") else { panic!() };
    assert_eq!((*outcome, *usage), (TurnOutcome::Failed, None));

    let mut mirror = Mirror::default();
    let events = apply_all(&mut mirror, &[error, ok, settled]);
    let ChatItem::TurnEnd { outcome, .. } = last(&events, "turn:1") else { panic!() };
    assert_eq!(*outcome, TurnOutcome::Ok);
}

#[test]
fn the_history_becomes_one_snapshot_and_what_it_leaves_open_is_closed_when_pi_is_idle() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"hist_begin"}),
            json!({"t":"hist","m":{"role":"user","ts":100,"text":"hello"}}),
            json!({"t":"hist","m":{"role":"assistant","ts":200,"blocks":[{"k":"text","text":"Ciao"}],"stop":"stop","usage":{"input":1,"output":1}}}),
            json!({"t":"hist","m":{"role":"user","ts":300,"text":"please tool"}}),
            json!({"t":"hist","m":{"role":"assistant","ts":400,"blocks":[{"k":"thinking","text":""},{"k":"tool","id":"call_x","name":"read","args":{"path":"a.rs"}}],"stop":"toolUse"}}),
            json!({"t":"hist","m":{"role":"summary","ts":450,"text":"riassunto"}}),
            json!({"t":"hist","m":{"role":"assistant","ts":500,"blocks":[{"k":"text","text":"parz"}],"stop":"aborted","error":"Request was aborted"}}),
            json!({"t":"hist","m":{"role":"futuro","ts":600}}),
            json!({"t":"hist_end","busy":false}),
        ],
    );
    let [ChatEvent::Snapshot { items }] = events.as_slice() else { panic!("atteso un solo snapshot: {events:?}") };
    let ids: Vec<_> = items.iter().map(ChatItem::id).collect();
    assert_eq!(ids, ["user:100", "text:200:0", "user:300", "tool:call_x", "summary:450", "text:500:0", "turn:h:500"]);
    let ChatItem::User { origin, .. } = &items[0] else { panic!() };
    assert_eq!(*origin, ChatOrigin::Terminal);
    assert_eq!(tool_parts(&items[3]).1, ToolStatus::Error);
    assert_eq!(tool_parts(&items[3]).2, Some("Non eseguito"));
    let ChatItem::TurnEnd { outcome, .. } = &items[6] else { panic!() };
    assert_eq!(*outcome, TurnOutcome::Interrupted);
}

#[test]
fn a_history_sent_while_pi_streams_keeps_the_partial_answer_open() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"hist_begin"}),
            json!({"t":"hist","m":{"role":"user","ts":100,"text":"hello"}}),
            json!({"t":"msg_start","m":{"role":"assistant","ts":200,"blocks":[{"k":"text","text":"Ciao"}]}}),
            json!({"t":"tool_start","id":"r","name":"bash","args":{"command":"ls"}}),
            json!({"t":"hist_end","busy":true}),
        ],
    );
    let [ChatEvent::Snapshot { items }] = events.as_slice() else { panic!("{events:?}") };
    assert_eq!(items[1], assistant("text:200:0", "Ciao", true));
    assert_eq!(tool_parts(&items[2]).1, ToolStatus::Running);
    let more = apply_all(&mut mirror, &[json!({"t":"delta","ts":200,"i":0,"k":"text","d":" mondo"})]);
    assert_eq!(more, [ChatEvent::AppendText { id: "text:200:0".into(), delta: " mondo".into() }]);
}

#[test]
fn a_new_history_replaces_the_previous_state() {
    let mut mirror = Mirror::default();
    apply_all(&mut mirror, &[json!({"t":"tool_start","id":"old","name":"bash","args":{"command":"ls"}})]);
    let events = apply_all(&mut mirror, &[json!({"t":"hist_begin"}), json!({"t":"hist_end","busy":false})]);
    assert_eq!(events, [ChatEvent::Snapshot { items: Vec::new() }]);
    // Lo strumento della sessione precedente non e' piu' seguito: non torna come interrotto.
    let settled = apply_all(&mut mirror, &[json!({"t":"settled","aborted":true})]);
    assert!(upserts(&settled).iter().all(|item| item.id() != "tool:old"));
}

#[test]
fn origins_dialogs_compaction_and_user_commands() {
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"msg_start","m":{"role":"user","ts":1,"text":"continua","origin":"automation"}}),
            json!({"t":"msg_start","m":{"role":"user","ts":2,"text":"   "}}),
            json!({"t":"prompt","title":"Scegli un file"}),
            json!({"t":"prompt_end"}),
            json!({"t":"compaction","ok":true,"reason":"threshold"}),
            json!({"t":"compaction","ok":false,"reason":"manual","error":"modello non disponibile"}),
            json!({"t":"msg_start","m":{"role":"bashExecution","ts":3,"command":"git status","output":"fatal","exit":128,"cancelled":false}}),
            json!({"t":"msg_start","m":{"role":"custom","ts":4,"text":"Promemoria"}}),
            json!({"t":"error","text":"Messaggio non consegnato a Pi: busy"}),
        ],
    );
    let ChatItem::User { origin, .. } = last(&events, "user:1") else { panic!() };
    assert_eq!(*origin, ChatOrigin::Automation);
    assert!(upserts(&events).iter().all(|item| item.id() != "user:2"), "messaggio vuoto mostrato");
    assert_eq!(
        last(&events, "question:1"),
        &ChatItem::terminal_question("question:1".into(), "Scegli un file".into(), Vec::new())
    );
    assert!(events.contains(&ChatEvent::Remove { id: "question:1".into() }));
    let notices: Vec<_> = upserts(&events)
        .into_iter()
        .filter_map(|item| match item {
            ChatItem::Notice { level, text, .. } => Some((*level, text.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        notices,
        [
            (NoticeLevel::Info, "Contesto compattato (soglia del contesto)"),
            (NoticeLevel::Warn, "Compattazione del contesto non riuscita: modello non disponibile"),
            (NoticeLevel::Info, "Promemoria"),
            (NoticeLevel::Error, "Messaggio non consegnato a Pi: busy"),
        ]
    );
    let (name, status, output, _) = tool_parts(last(&events, "bash:3"));
    assert_eq!((name, status, output), ("bash", ToolStatus::Error, Some("fatal")));
}

#[test]
fn an_open_dialog_is_removed_when_pi_settles() {
    let mut mirror = Mirror::default();
    let events = apply_all(&mut mirror, &[json!({"t":"prompt"}), json!({"t":"settled","aborted":false})]);
    let ChatItem::Question { request, .. } = last(&events, "question:1") else { panic!() };
    assert_eq!(request.fields[0].prompt, "Pi aspetta una risposta");
    assert!(events.contains(&ChatEvent::Remove { id: "question:1".into() }));
}

#[test]
fn a_dialog_still_open_comes_back_with_the_history_and_closes_when_it_ends() {
    let mut mirror = Mirror::default();
    let history = [
        json!({"t":"hist_begin"}),
        json!({"t":"hist","m":{"role":"user","ts":1,"text":"ciao"}}),
        json!({"t":"prompt","title":"Scegli un file"}),
    ];
    // Il dialogo di un comando si apre anche con Pi fermo.
    for busy in [true, false] {
        apply_all(&mut mirror, &history);
        let events = apply_all(&mut mirror, &[json!({"t":"hist_end","busy":busy})]);
        let [ChatEvent::Snapshot { items }] = &events[..] else { panic!("una storia: {events:?}") };
        let open = items.last().unwrap();
        assert!(open.is_left_to_terminal(), "{items:?}");
        let closed = apply_all(&mut mirror, &[json!({"t":"prompt_end"})]);
        assert_eq!(closed, [ChatEvent::Remove { id: open.id().to_string() }]);
    }
}

#[test]
fn unknown_or_malformed_frames_are_ignored() {
    for line in [
        "",
        "non json",
        "[]",
        r#"{"t":"nuovo_evento","x":1}"#,
        r#"{"t":"delta","ts":1}"#,
        r#"{"t":"msg_end","m":{"role":"assistant"}}"#,
        r#"{"t":"tool_start"}"#,
    ] {
        assert!(PiFrame::parse(line).is_none(), "{line}");
    }
    // Campi in piu' e ruoli o blocchi sconosciuti si tollerano.
    let mut mirror = Mirror::default();
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"hist","m":{"role":"futuro","ts":1},"extra":true}),
            json!({"t":"msg_end","m":{"role":"assistant","ts":2,"blocks":[{"k":"immagine","data":"x"},{"k":"text","text":"ok","sig":"s"}]}}),
        ],
    );
    assert_eq!(events, [upsert(assistant("text:2:1", "ok", false))]);
    assert!(frame(json!({"t":"settled","aborted":false,"nuovo":1})) == PiFrame::Settled { aborted: false });
}

#[test]
fn tool_ids_out_of_bounds_are_ignored() {
    let mut mirror = Mirror::default();
    let long = "x".repeat(101);
    let events = apply_all(
        &mut mirror,
        &[
            json!({"t":"tool_start","id":"","name":"bash"}),
            json!({"t":"tool_start","id":long,"name":"bash"}),
            json!({"t":"tool_end","id":long,"name":"bash","output":"x"}),
        ],
    );
    assert!(events.is_empty(), "{events:?}");
}
