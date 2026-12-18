//! Le richieste del server come schede e le risposte nella forma del protocollo. I parametri
//! seguono gli schemi che `codex app-server generate-json-schema --experimental` produce.

use super::super::mapping::Conversation;
use super::WORK_DIR;
use crate::chat::{
    ChatEvent, ChatItem, PermissionDecision, PermissionState, QuestionAnswer, QuestionInput, QuestionKind,
    QuestionReply, QuestionRequest, QuestionState,
};
use serde_json::{json, Value};
use PermissionDecision::{Always, Once, Reject};

const THREAD: &str = "thr-1";
const EVERY: [PermissionDecision; 3] = [Once, Always, Reject];

/// Una conversazione con la sola richiesta `method`, e la scheda che ne nasce.
fn asked(method: &str, mut params: Value) -> (Conversation, ChatItem) {
    let mut conversation = Conversation::new();
    conversation.follow(THREAD, Some(WORK_DIR));
    if params.get("conversationId").is_none() {
        params["threadId"] = json!(THREAD);
    }
    let events = conversation.apply_request(&json!(1), method, &params);
    let Some(ChatEvent::Upsert { item }) = events.into_iter().last() else { panic!("nessuna scheda: {method}") };
    (conversation, item)
}

/// Sommario, risorse e risposte di un permesso, con i risultati che il server riceverebbe.
fn consent(method: &str, params: Value) -> (String, Vec<String>, Vec<(PermissionDecision, Value)>) {
    let (conversation, item) = asked(method, params);
    let ChatItem::Permission { id, summary, resources, options, state: PermissionState::Open, .. } = item else {
        panic!("non e' un permesso aperto: {item:?}")
    };
    let pending = conversation.pending_request(&id).expect("richiesta aperta");
    let results = options.into_iter().map(|option| (option, pending.decided(option).expect("risultato"))).collect();
    (summary, resources, results)
}

fn offered(results: &[(PermissionDecision, Value)]) -> Vec<PermissionDecision> {
    results.iter().map(|(option, _)| *option).collect()
}

fn question(method: &str, params: Value) -> (Conversation, QuestionRequest, QuestionState) {
    let (conversation, item) = asked(method, params);
    let ChatItem::Question { request, state, .. } = item else { panic!("non e' una domanda: {item:?}") };
    (conversation, request, state)
}

fn answer(key: &str, selected: &[&str], text: Option<&str>) -> QuestionAnswer {
    let selected = selected.iter().map(|value| value.to_string()).collect();
    QuestionAnswer { key: key.to_string(), selected, text: text.map(str::to_string) }
}

fn result(conversation: &Conversation, reply: &QuestionReply) -> Option<Value> {
    conversation.pending_request("question:1").expect("domanda aperta").replied(reply)
}

/// `base` con i campi di `extra`.
fn with(mut base: Value, extra: Value) -> Value {
    if let (Some(base), Value::Object(extra)) = (base.as_object_mut(), extra) {
        base.extend(extra);
    }
    base
}

// --- permessi aggiuntivi ---

fn every_permission() -> Value {
    json!({ "network": { "enabled": true }, "fileSystem": {
        "read": ["C:\\dati"], "write": ["C:\\out"], "globScanMaxDepth": 3,
        "entries": [
            { "access": "read", "path": { "type": "path", "path": "C:\\dati" } },
            { "access": "write", "path": { "type": "special", "value": { "kind": "project_roots", "subpath": "dist" } } },
            { "access": "deny", "path": { "type": "glob_pattern", "pattern": "**/*.env" } },
            { "access": "write", "path": { "type": "special", "value": { "kind": "root" } } },
        ],
    } })
}

#[test]
fn extra_permissions_list_everything_they_grant_and_give_back_exactly_that() {
    let params = json!({ "cwd": "C:\\work", "reason": "Serve la rete", "permissions": every_permission() });
    let (summary, resources, results) = consent("item/permissions/requestApproval", params);
    assert_eq!(summary, "Permessi aggiuntivi\nServe la rete");
    assert_eq!(
        resources,
        [
            "Rete: accesso consentito",
            "Lettura: C:\\dati",
            "Scrittura: C:\\out",
            "Scrittura: dist nelle cartelle del progetto",
            "Nessun accesso: i file che corrispondono a **/*.env",
            "Scrittura: tutto il disco",
            "Profondità massima della ricerca dei file: 3",
            "Cartella di lavoro: C:\\work",
        ]
    );
    assert_eq!(
        results,
        [
            (Once, json!({ "permissions": every_permission(), "scope": "turn" })),
            (Always, json!({ "permissions": every_permission(), "scope": "session" })),
            (Reject, json!({ "permissions": {}, "scope": "turn" })),
        ]
    );
}

#[test]
fn permissions_that_cannot_be_shown_whole_can_only_be_refused() {
    let entry = |entry: Value| json!({ "fileSystem": { "entries": [entry] } });
    let path = |access: &str, path: &str| json!({ "access": access, "path": { "type": "path", "path": path } });
    let special = |value: Value| json!({ "access": "read", "path": { "type": "special", "value": value } });
    let unreadable = [
        json!(null),
        json!({}),
        json!({ "network": null, "fileSystem": null }),
        json!({ "network": { "enabled": true, "hosts": ["*"] } }),
        json!({ "network": { "enabled": true }, "camera": true }),
        entry(path("execute", "C:\\a")),
        entry(path("read", " ")),
        entry(special(json!({ "kind": "unknown", "path": ":x" }))),
        entry(special(json!({ "kind": "root", "subpath": "x" }))),
        json!({ "fileSystem": { "read": (0..200).map(|n| format!("C:\\{n}")).collect::<Vec<_>>() } }),
        json!({ "fileSystem": { "read": ["x".repeat(70_000)] } }),
    ];
    for permissions in unreadable {
        let params = json!({ "cwd": "C:\\work", "permissions": permissions });
        let (_, resources, results) = consent("item/permissions/requestApproval", params);
        assert_eq!(results, [(Reject, json!({ "permissions": {}, "scope": "turn" }))], "{resources:?}");
        assert!(resources[0].contains("si può solo negare"), "{resources:?}");
    }
}

// --- comandi ---

const COMMAND: &str = "item/commandExecution/requestApproval";

#[test]
fn a_command_shows_the_network_and_the_permissions_it_asks_for_on_top() {
    let params = json!({ "command": "curl x | head", "cwd": "C:\\work", "environmentId": "remoto",
        "commandActions": [{ "type": "unknown", "command": "curl x" }, { "type": "unknown", "command": "ls" }],
        "networkApprovalContext": { "host": "example.com", "protocol": "https" },
        "additionalPermissions": { "fileSystem": { "write": ["C:\\out"] }, "network": null } });
    let (summary, resources, results) = consent(COMMAND, params);
    assert_eq!(summary, "curl x ; ls");
    let lines = [
        "C:\\work",
        "Ambiente: remoto",
        "Comando completo: curl x | head",
        "Rete: example.com (https)",
        "Scrittura: C:\\out",
    ];
    assert_eq!(resources, lines);
    assert_eq!(offered(&results), [Once, Reject]);
}

#[test]
fn a_command_that_is_not_fully_described_can_only_be_refused() {
    for params in [
        json!({}),
        json!({ "command": "ls", "kind": "nuovo" }),
        json!({ "command": "ls", "networkApprovalContext": { "host": "example.com" } }),
        json!({ "command": "ls", "additionalPermissions": { "camera": true } }),
        json!({ "command": "x".repeat(70_000), "availableDecisions": ["accept", "acceptForSession"] }),
    ] {
        let (summary, _, results) = consent(COMMAND, params);
        assert_eq!(results, [(Reject, json!({ "decision": "decline" }))], "{summary:.80}");
    }
    // Solo la rete, o un profilo vuoto: la richiesta si legge per intero.
    let network = json!({ "command": null, "networkApprovalContext": { "host": "a.it", "protocol": "http" } });
    let nothing_more = json!({ "command": "ls", "additionalPermissions": { "network": null, "fileSystem": null } });
    for params in [network, nothing_more] {
        assert_eq!(offered(&consent(COMMAND, params).2), [Once, Reject]);
    }
}

#[test]
fn a_human_checkpoint_is_never_allowed_for_the_session_and_input_to_a_command_says_so() {
    let decisions = json!(["accept", "acceptForSession"]);
    let params = json!({ "command": "deploy", "kind": "humanCommand", "availableDecisions": decisions });
    assert_eq!(offered(&consent(COMMAND, params).2), [Once, Reject]);
    let (summary, ..) = consent(COMMAND, json!({ "command": "yes", "kind": "writeStdin" }));
    assert_eq!(summary, "Scrive a un comando già avviato: yes");
}

#[test]
fn a_file_change_the_conversation_does_not_show_can_only_be_refused() {
    let params = json!({ "itemId": "mai-vista", "reason": "Serve", "grantRoot": "C:\\work" });
    assert_eq!(offered(&consent("item/fileChange/requestApproval", params).2), [Reject]);
}

// --- approvazioni nella forma vecchia ---

fn review(decision: Value) -> Value {
    json!({ "decision": decision })
}

#[test]
fn an_old_command_approval_is_a_card_with_the_old_answers() {
    let params = json!({ "conversationId": THREAD, "callId": "c1", "command": ["git", "commit", "-m", "due parole"],
        "cwd": "C:\\work", "parsedCmd": [], "reason": "Salva" });
    let (summary, resources, results) = consent("execCommandApproval", params);
    assert_eq!(summary, "git commit -m \"due parole\"\nSalva");
    assert_eq!(resources, ["C:\\work"]);
    assert_eq!(
        results,
        [
            (Once, review(json!("approved"))),
            (Always, review(json!("approved_for_session"))),
            (Reject, review(json!({ "denied": { "rejection": "rejected by user" } }))),
        ]
    );
    for command in [json!(null), json!([]), json!(["a", 1]), json!("ls")] {
        let params = json!({ "conversationId": THREAD, "command": command });
        assert_eq!(offered(&consent("execCommandApproval", params).2), [Reject]);
    }
}

#[test]
fn an_old_patch_approval_carries_the_whole_change() {
    let changes = json!({
        "C:\\work\\proj\\new.txt": { "type": "add", "content": "uno\ndue\n" },
        "old.txt": { "type": "update", "unified_diff": "@@ -1 +1 @@\n-a\n+b\n", "move_path": "moved.txt" },
    });
    let params = json!({ "conversationId": THREAD, "callId": "c1", "fileChanges": changes, "grantRoot": "C:\\work" });
    let (summary, resources, results) = consent("applyPatchApproval", params);
    assert_eq!(summary, "Modifiche ai file");
    assert_eq!(
        resources,
        [
            "--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,2 @@\n+uno\n+due\n",
            "--- a/old.txt\n+++ b/moved.txt\n@@ -1 +1 @@\n-a\n+b\n",
            "Scrittura in tutta la cartella fino a fine sessione: C:\\work",
        ]
    );
    assert_eq!(offered(&results), EVERY);
    let huge = json!({ "big.txt": { "type": "add", "content": "x".repeat(70_000) } });
    let odd = json!({ "a.txt": { "type": "chmod", "mode": 7 } });
    for changes in [json!(null), json!({}), huge, odd] {
        let params = json!({ "conversationId": THREAD, "fileChanges": changes });
        assert_eq!(offered(&consent("applyPatchApproval", params).2), [Reject]);
    }
}

#[test]
fn an_old_approval_of_another_conversation_is_ignored() {
    let mut conversation = Conversation::new();
    conversation.follow(THREAD, None);
    let params = json!({ "conversationId": "altra", "command": ["ls"] });
    assert!(conversation.apply_request(&json!(1), "execCommandApproval", &params).is_empty());
}

// --- domande ---

const ASK: &str = "item/tool/requestUserInput";

fn questions() -> Value {
    json!({ "itemId": "i", "turnId": "t", "isBlocking": true, "autoResolutionMs": null, "questions": [
        { "id": "a", "header": "Motore", "question": "Quale motore?", "isOther": true, "isSecret": false,
          "options": [{ "label": "SQLite", "description": "Un file" }, { "label": "Postgres", "description": "" }] },
        { "id": "b", "header": "", "question": "Procedo?", "options": [{ "label": "Sì", "description": "" }] },
        { "id": "c", "header": "Nome", "question": "Come lo chiamo?", "isOther": true, "options": null },
        { "id": "apiToken", "header": "Accesso", "question": "Incolla qui", "options": [] },
    ] })
}

#[test]
fn every_question_is_shown_with_its_kind_of_answer() {
    let (_, request, state) = question(ASK, questions());
    assert_eq!((request.ask, state, request.fields.len()), (QuestionKind::Questions, QuestionState::Open, 4));
    let choice = |at: usize| match &request.fields[at].input {
        QuestionInput::Choice { options, multiple: false, free_text } => (options.len(), *free_text),
        other => panic!("{other:?}"),
    };
    assert_eq!((choice(0), choice(1)), ((2, true), (1, false)));
    assert!(matches!(request.fields[2].input, QuestionInput::Text { .. }));
    assert_eq!((request.fields[0].title.as_deref(), request.fields[1].title.as_deref()), (Some("Motore"), None));
    let secrets: Vec<_> = request.fields.iter().map(|field| field.secret).collect();
    assert_eq!(secrets, [false, false, false, true]);
}

#[test]
fn answers_have_the_shape_the_terminal_of_codex_sends() {
    let (conversation, ..) = question(ASK, questions());
    let reply = |answers: Vec<QuestionAnswer>| result(&conversation, &QuestionReply::Answer { answers });
    let rest =
        || vec![answer("b", &["0"], None), answer("c", &[], Some(" pippo ")), answer("apiToken", &[], Some("k"))];
    let first = |first: QuestionAnswer| reply([vec![first], rest()].concat());
    let expected = |first: Value| {
        Some(json!({ "answers": {
            "a": { "answers": first }, "b": { "answers": ["Sì"] },
            "c": { "answers": ["user_note: pippo"] }, "apiToken": { "answers": ["user_note: k"] },
        } }))
    };
    assert_eq!(first(answer("a", &["1"], None)), expected(json!(["Postgres"])));
    assert_eq!(first(answer("a", &[], Some("MySQL"))), expected(json!(["None of the above", "user_note: MySQL"])));
    // Una risposta che non corrisponde non parte.
    assert_eq!(reply(rest()), None);
    assert_eq!(first(answer("a", &["9"], None)), None);
    assert_eq!(result(&conversation, &QuestionReply::Cancel), None);
}

#[test]
fn questions_that_cannot_be_shown_whole_are_left_to_the_terminal() {
    let many: Vec<Value> = (0..60).map(|n| json!({ "label": n.to_string(), "description": "" })).collect();
    for questions in [
        json!([]),
        json!([{ "question": "Senza id?", "options": null }]),
        json!([{ "id": "a", "question": " ", "options": null }]),
        json!([{ "id": "a", "question": "Uno?" }, { "id": "a", "question": "Due?" }]),
        json!([{ "id": "a", "question": "Troppe?", "options": many }]),
    ] {
        let (conversation, request, state) = question(ASK, json!({ "questions": questions }));
        assert_eq!(state, QuestionState::InTerminal, "{request:?}");
        assert!(conversation.pending_request("question:1").is_none());
    }
}

// --- moduli e consensi dei server MCP ---

const ELICITATION: &str = "mcpServer/elicitation/request";

fn elicitation(schema: Value, extra: Value) -> Value {
    let params = json!({ "serverName": "demo", "turnId": null, "_meta": null, "mode": "form",
        "message": "Servono dei dati", "requestedSchema": schema });
    with(params, extra)
}

fn schema(properties: Value) -> Value {
    json!({ "type": "object", "properties": properties, "required": ["name"] })
}

#[test]
fn a_form_of_an_mcp_server_is_filled_refused_or_cancelled_from_the_chat() {
    let fields = json!({
        "name": { "type": "string", "title": "Nome", "minLength": 2 },
        "age": { "type": "integer", "minimum": 18.0 },
        "ok": { "type": "boolean", "default": false },
        "tags": { "type": "array", "maxItems": 2, "items": { "type": "string", "enum": ["x", "y"] }, "default": ["y"] },
        "size": { "type": "array", "items": { "anyOf": [{ "const": "s", "title": "Piccola" }] } },
    });
    let (conversation, request, state) = question(ELICITATION, elicitation(schema(fields), json!({})));
    assert_eq!((request.ask, state), (QuestionKind::Form, QuestionState::Open));
    assert_eq!((request.source.as_deref(), request.body.as_deref()), (Some("demo"), Some("Servono dei dati")));
    let initial = |key: &str| request.fields.iter().find(|field| field.key == key).unwrap().initial.clone();
    assert_eq!((initial("ok").as_deref(), initial("tags").as_deref()), (Some("1"), Some("1")));
    let answers = vec![
        answer("name", &[], Some("Ada")),
        answer("age", &[], Some("42")),
        answer("ok", &["0"], None),
        answer("tags", &["0", "1"], None),
    ];
    assert_eq!(
        result(&conversation, &QuestionReply::Answer { answers }),
        Some(json!({ "action": "accept", "content": { "name": "Ada", "age": 42, "ok": true, "tags": ["x", "y"] } }))
    );
    assert_eq!(result(&conversation, &QuestionReply::Decline { note: None }), Some(json!({ "action": "decline" })));
    assert_eq!(result(&conversation, &QuestionReply::Cancel), Some(json!({ "action": "cancel" })));
}

#[test]
fn what_is_not_a_simple_form_is_left_to_the_terminal() {
    let simple = || schema(json!({ "name": { "type": "string" } }));
    let many = |extra: Value| {
        let field = json!({ "type": "array", "items": { "type": "string", "enum": ["x", "y", "z"] } });
        elicitation(schema(json!({ "name": with(field, extra) })), json!({}))
    };
    for params in [
        elicitation(simple(), json!({ "mode": "openai/form" })),
        elicitation(simple(), json!({ "mode": "nuovo" })),
        // Dei metadati possono dire che accettare significa altro.
        elicitation(simple(), json!({ "_meta": { "codex_approval_kind": "browser_auth" } })),
        elicitation(simple(), json!({ "_meta": { "codex_approval_kind": "mcp_tool_call", "tool_name": "x" } })),
        elicitation(schema(json!({ "name": { "type": "string", "format": "date-time" } })), json!({})),
        many(json!({ "minItems": 2 })),
        many(json!({ "maxItems": 2 })),
        many(json!({ "items": { "type": "string" } })),
        json!({ "serverName": "demo", "message": "Servono dei dati" }),
    ] {
        let (_, request, state) = question(ELICITATION, params.clone());
        assert_eq!(state, QuestionState::InTerminal, "{params}");
        assert_eq!(request.fields[0].prompt, "Servono dei dati");
    }
    let open = json!({ "serverName": "demo", "mode": "url", "message": "Accedi", "url": "https://example.com/a" });
    let (_, request, _) = question(ELICITATION, open);
    assert_eq!(request.fields[0].prompt, "Accedi\nhttps://example.com/a");
}

#[test]
fn the_consent_to_an_mcp_tool_is_a_permission_that_shows_its_parameters() {
    let meta = |extra: Value| {
        let meta = json!({ "codex_approval_kind": "mcp_tool_call", "tool_name": "delete_repo",
            "tool_description": "Elimina un repository", "tool_params": { "repo": "demo" } });
        elicitation(json!({ "type": "object", "properties": {} }), json!({ "_meta": with(meta, extra) }))
    };
    let (_, item) = asked(ELICITATION, meta(json!({})));
    assert!(matches!(&item, ChatItem::Permission { tool, .. } if tool == "mcp__demo__delete_repo"), "{item:?}");
    let (summary, resources, results) = consent(ELICITATION, meta(json!({ "persist": "always" })));
    assert_eq!(summary, "Servono dei dati");
    assert_eq!(resources, ["Elimina un repository", "Parametri: {\n  \"repo\": \"demo\"\n}"]);
    // Un consenso che resta anche nelle prossime sessioni non si offre.
    assert_eq!(results, [(Once, json!({ "action": "accept" })), (Reject, json!({ "action": "decline" }))]);
    let (.., results) = consent(ELICITATION, meta(json!({ "persist": ["session", "always"] })));
    assert_eq!(offered(&results), EVERY);
    assert_eq!(results[1].1, json!({ "action": "accept", "_meta": { "persist": "session" } }));
    let (.., results) = consent(ELICITATION, meta(json!({ "tool_name": null })));
    assert_eq!(offered(&results), [Reject]);
}

// --- richieste registrate ---

/// Le richieste di un `codex app-server` vero (modello finto), con le risposte che ha accettato.
const RECORDED: &str = include_str!("fixtures/requests.jsonl");

#[test]
fn the_recorded_requests_are_all_answered_from_the_chat() {
    let mut conversation = Conversation::new();
    conversation.follow(THREAD, Some(WORK_DIR));
    let requests: Vec<Value> = RECORDED.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    for request in &requests {
        conversation.apply_request(&request["id"], request["method"].as_str().unwrap(), &request["params"]);
    }
    let pending = |card: &str| conversation.pending_request(card).expect(card);
    let answers = |answers: Vec<QuestionAnswer>| QuestionReply::Answer { answers };
    assert_eq!(
        pending("question:0").replied(&answers(vec![answer("db", &["1"], None), answer("nome", &[], Some("pippo"))])),
        Some(json!({ "answers": {
            "db": { "answers": ["Postgres"] }, "nome": { "answers": ["None of the above", "user_note: pippo"] },
        } }))
    );
    let profile = &requests[1]["params"]["permissions"];
    let granted = json!({ "permissions": profile, "scope": "session" });
    assert_eq!(pending("permission:1").decided(Always), Some(granted));
    let persisted = json!({ "action": "accept", "_meta": { "persist": "session" } });
    assert_eq!(pending("permission:2").decided(Always), Some(persisted));
    let form =
        vec![answer("name", &[], Some("Ada")), answer("age", &[], Some("42")), answer("tags", &["0", "1"], None)];
    let content = json!({ "age": 42, "name": "Ada", "tags": ["x", "y"] });
    let accepted = json!({ "action": "accept", "content": content });
    assert_eq!(pending("question:3").replied(&answers(form)), Some(accepted));
    let offered: Vec<_> = conversation
        .items()
        .into_iter()
        .filter_map(|item| match item {
            ChatItem::Permission { resources, options, .. } => Some((resources, options)),
            _ => None,
        })
        .collect();
    let [(granted, first), (_, second)] = &offered[..] else { panic!("{offered:?}") };
    assert_eq!(granted[..2], ["Rete: accesso consentito", "Scrittura: C:\\work\\out"]);
    assert_eq!((&first[..], &second[..]), (&EVERY[..], &EVERY[..]));
}

// --- fine delle richieste ---

#[test]
fn a_new_turn_closes_the_open_requests_and_keeps_what_was_answered() {
    let (mut conversation, _) = asked(ASK, questions());
    let reply = QuestionReply::Answer { answers: vec![answer("apiToken", &[], Some("segreto"))] };
    conversation.question_answered("question:1", &reply);
    let ask = |conversation: &mut Conversation, id: u64, method: &str, params: Value| {
        conversation.apply_request(&json!(id), method, &with(params, json!({ "threadId": THREAD })));
    };
    ask(&mut conversation, 2, ASK, questions());
    let permissions = json!({ "permissions": every_permission() });
    ask(&mut conversation, 3, "item/permissions/requestApproval", permissions);
    ask(&mut conversation, 4, "richiesta/nuova", json!({}));
    conversation.apply_notification("turn/started", &json!({ "threadId": THREAD, "turn": { "id": "t2" } }));
    let items = conversation.items();
    let card = |id: &str| items.iter().find(|item| item.id() == id);
    let Some(ChatItem::Question { state: QuestionState::Answered { reply }, .. }) = card("question:1") else {
        panic!("{items:?}")
    };
    assert_eq!(*reply, QuestionReply::Answer { answers: vec![answer("apiToken", &[], None)] });
    assert!(matches!(card("question:2"), Some(ChatItem::Question { state: QuestionState::Expired, .. })));
    assert!(matches!(card("permission:3"), Some(ChatItem::Permission { state: PermissionState::Expired, .. })));
    assert_eq!(card("question:4"), None);
    for id in ["question:1", "question:2", "permission:3"] {
        assert!(conversation.pending_request(id).is_none(), "{id}");
    }
}
