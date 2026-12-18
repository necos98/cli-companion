//! Domande, piani e moduli di Claude Code: lettura, output degli hook, esiti.
//! I formati sono quelli osservati con la CLI 2.1.352.

use super::*;
use crate::chat::{QuestionAnswer, QuestionInput, QuestionKind, TextFormat};
use serde_json::json;

fn hook(name: &str, tool: &str, input: Value) -> String {
    json!({ "hook_event_name": name, "tool_name": tool, "tool_use_id": "toolu_1", "tool_input": input }).to_string()
}

fn ask(input: Value) -> String {
    hook("PreToolUse", ASK_TOOL, input)
}

fn two_questions() -> Value {
    json!({ "questions": [
        { "question": "Quale database?", "header": "Database", "multiSelect": false, "options": [
            { "label": "SQLite", "description": "Un file" },
            { "label": "Postgres", "description": "Un server", "preview": "CREATE TABLE" },
        ] },
        { "question": "Quali prove?", "header": "Prove", "multiSelect": true, "options": [
            { "label": "Say \"hi\"", "description": "" },
            { "label": "Tests, unit", "description": "x" },
            { "label": "E2E", "description": "y" },
        ] },
    ] })
}

fn answer(key: &str, selected: &[&str], text: Option<&str>) -> QuestionAnswer {
    QuestionAnswer {
        key: key.to_string(),
        selected: selected.iter().map(|value| value.to_string()).collect(),
        text: text.map(str::to_string),
    }
}

fn answers(answers: Vec<QuestionAnswer>) -> QuestionReply {
    QuestionReply::Answer { answers }
}

fn output(raw: &str, reply: &QuestionReply) -> Option<Value> {
    hook_output(raw, reply).map(|line| {
        assert!(!line.contains('\n'), "l'output dell'hook sta su una riga");
        serde_json::from_str::<Value>(&line).unwrap()["hookSpecificOutput"].clone()
    })
}

#[test]
fn questions_keep_titles_descriptions_and_the_kind_of_choice() {
    let request = from_hook(&ask(two_questions())).unwrap();
    assert_eq!((request.ask, request.call.as_deref()), (QuestionKind::Questions, Some("toolu_1")));
    let [first, second] = &request.fields[..] else { panic!("due domande") };
    assert_eq!((first.title.as_deref(), first.prompt.as_str()), (Some("Database"), "Quale database?"));
    let QuestionInput::Choice { options, multiple: false, free_text: true } = &first.input else { panic!() };
    assert_eq!((options[1].label.as_str(), options[1].preview.as_deref()), ("Postgres", Some("CREATE TABLE")));
    let QuestionInput::Choice { options, multiple: true, .. } = &second.input else { panic!() };
    assert_eq!(options[0].description, None, "una descrizione vuota non si mostra");
}

#[test]
fn answers_go_back_in_the_format_of_the_terminal_dialog() {
    let raw = ask(two_questions());
    let reply = answers(vec![answer("0", &["1"], None), answer("1", &["0", "1", "2"], Some("a, b"))]);
    let given = output(&raw, &reply).unwrap();
    assert_eq!(given["hookEventName"], "PreToolUse");
    assert_eq!(given["permissionDecision"], "allow");
    assert_eq!(given["updatedInput"]["questions"], two_questions()["questions"], "le domande restano le sue");
    assert_eq!(
        given["updatedInput"]["answers"],
        json!({ "Quale database?": "Postgres", "Quali prove?": r#""Say \"hi\"", "Tests, unit", E2E, "a, b""# })
    );
    // Un testo libero a una scelta singola va com'e'.
    let free = answers(vec![answer("0", &[], Some("Nessuno, \"per ora\"")), answer("1", &["2"], None)]);
    let given = output(&raw, &free).unwrap();
    assert_eq!(
        given["updatedInput"]["answers"],
        json!({ "Quale database?": "Nessuno, \"per ora\"", "Quali prove?": "E2E" })
    );
}

#[test]
fn a_reply_that_does_not_match_the_question_decides_nothing() {
    let raw = ask(two_questions());
    for reply in [
        answers(vec![answer("0", &["1"], None)]),
        answers(vec![answer("0", &["9"], None), answer("1", &["0"], None)]),
        answers(vec![answer("0", &[], None), answer("1", &["0"], None)]),
        QuestionReply::Decline { note: None },
        QuestionReply::Cancel,
    ] {
        assert_eq!(output(&raw, &reply), None, "{reply:?}");
    }
    // Un altro strumento, un altro hook o uno stdin rotto non ricevono mai un consenso.
    let ok = answers(vec![answer("0", &["1"], None), answer("1", &["0"], None)]);
    for raw in [
        hook("PreToolUse", "Bash", json!({ "command": "rm -rf ." })),
        hook("PermissionRequest", ASK_TOOL, two_questions()),
        hook("PostToolUse", ASK_TOOL, two_questions()),
        "non json".to_string(),
        "{}".to_string(),
    ] {
        assert_eq!(output(&raw, &ok), None, "{raw}");
    }
}

#[test]
fn long_or_malformed_questions_stay_in_the_terminal() {
    let option = json!({ "label": "A", "description": "a" });
    let one = |question: Value, options: Value| json!({ "questions": [{ "question": question, "options": options }] });
    assert!(from_hook(&ask(one(json!("?"), json!([option])))).is_some());
    let long = "x".repeat(64 * 1024);
    for input in [
        json!({}),
        json!({ "questions": "?" }),
        json!({ "questions": [] }),
        one(json!(3), json!([option])),
        one(json!("  "), json!([option])),
        one(json!(long), json!([option])),
        one(json!("?"), json!([])),
        one(json!("?"), json!(["A"])),
        one(json!("?"), json!([{ "label": long, "description": "a" }])),
        // Due domande uguali: la risposta non si saprebbe a quale.
        json!({ "questions": [{ "question": "?", "options": [option] }, { "question": "?", "options": [option] }] }),
    ] {
        let shown = input.to_string().chars().take(80).collect::<String>();
        assert_eq!(from_hook(&ask(input)), None, "{shown}");
    }
}

#[test]
fn the_answers_of_the_tool_are_read_back_wherever_they_were_given() {
    let request = from_hook(&ask(two_questions())).unwrap();
    let result = json!({ "answers": {
        "Quale database?": "Nessuno, \"per ora\"",
        "Quali prove?": r#""Say \"hi\"", "Tests, unit", altro"#,
    } });
    let expected =
        answers(vec![answer("0", &[], Some("Nessuno, \"per ora\"")), answer("1", &["0", "1"], Some("altro"))]);
    assert_eq!(reply_of(&request, Some(&result), None), Some(expected));
    // Rifiutata, o senza un risultato leggibile: nessuna risposta.
    assert_eq!(reply_of(&request, None, Some("declined")), None);
    for result in [json!(null), json!({ "answers": {} }), json!({ "answers": { "Altro?": "x" } })] {
        assert_eq!(reply_of(&request, Some(&result), None), None, "{result}");
    }
    // Virgolette che non chiudono o non separano: si legge il testo com'e'.
    for odd in ["\"a", "\"a\" b", "a \"b\"", "\\"] {
        let result = json!({ "answers": { "Quale database?": "SQLite", "Quali prove?": odd } });
        let expected = answers(vec![answer("0", &["0"], None), answer("1", &[], Some(odd))]);
        assert_eq!(reply_of(&request, Some(&result), None), Some(expected), "{odd}");
    }
}

fn plan_hook() -> String {
    hook("PreToolUse", PLAN_TOOL, json!({ "plan": "# Piano\n1. Fare", "planFilePath": "/p.md" }))
}

#[test]
fn a_plan_is_approved_or_sent_back_with_the_note() {
    let request = from_hook(&plan_hook()).unwrap();
    assert_eq!((request.ask, request.body.as_deref()), (QuestionKind::Plan, Some("# Piano\n1. Fare")));
    let approved = output(&plan_hook(), &answers(Vec::new())).unwrap();
    assert_eq!(approved["permissionDecision"], "allow");
    assert_eq!(approved["updatedInput"], json!({ "plan": "# Piano\n1. Fare", "planFilePath": "/p.md" }));
    for note in [None, Some("Aggiungi i test:\n- unit".to_string())] {
        let reply = QuestionReply::Decline { note: note.clone() };
        let denied = output(&plan_hook(), &reply).unwrap();
        assert_eq!((&denied["permissionDecision"], denied.get("updatedInput")), (&json!("deny"), None));
        let reason = denied["permissionDecisionReason"].as_str().unwrap();
        assert!(reason.contains(note.as_deref().unwrap_or("no feedback")), "{reason}");
        // La nota si ritrova nell'errore che l'agente scrive nella sua storia.
        let error = format!("PreToolUse:ExitPlanMode hook error: {reason}");
        assert_eq!(reply_of(&request, None, Some(&error)), Some(reply));
    }
    assert_eq!(output(&plan_hook(), &QuestionReply::Cancel), None);
    assert_eq!(reply_of(&request, None, Some("no")), Some(QuestionReply::Decline { note: None }));
    assert_eq!(reply_of(&request, None, None), Some(answers(Vec::new())));
}

#[test]
fn a_plan_that_asks_for_more_stays_in_the_terminal() {
    let with = |extra: Value| {
        let raw = hook("PreToolUse", PLAN_TOOL, json!({ "plan": "# Piano", "allowedPrompts": extra }));
        (from_hook(&raw).is_some(), output(&raw, &answers(Vec::new())).is_some())
    };
    assert_eq!(with(json!([])), (true, true));
    // Approvarlo dalla chat concederebbe permessi che la scheda non mostra.
    assert_eq!(with(json!([{ "tool": "Bash", "prompt": "run anything" }])), (false, false));
    assert_eq!(from_hook(&hook("PreToolUse", PLAN_TOOL, json!({ "plan": " " }))), None);
    assert_eq!(from_hook(&hook("PreToolUse", PLAN_TOOL, json!({}))), None);
}

#[test]
fn a_finished_plan_is_read_from_the_result() {
    let finished = from_finished(PLAN_TOOL, "toolu_1", &json!({}), &json!({ "plan": "# Piano" })).unwrap();
    assert_eq!((finished.body.as_deref(), finished.call.as_deref()), (Some("# Piano"), Some("toolu_1")));
    assert_eq!(from_finished("Bash", "toolu_1", &json!({}), &json!({ "plan": "# Piano" })), None);
    assert_eq!(from_finished(PLAN_TOOL, "toolu_1", &json!({}), &json!("errore")), None);
}

fn form(properties: &str, required: Value) -> String {
    format!(
        r#"{{"hook_event_name":"Elicitation","mcp_server_name":"demo","message":"Dati","mode":"form",
            "requested_schema":{{"type":"object","properties":{properties},"required":{required}}}}}"#
    )
}

const SIMPLE: &str = r#"{
    "zeta": {"type":"string","title":"Nome","description":"Come ti chiami","minLength":2,"maxLength":20},
    "age": {"type":"integer","minimum":18,"maximum":99.0},
    "ratio": {"type":"number","default":0.5},
    "ok": {"type":"boolean","default":true},
    "color": {"type":"string","enum":["r","g"],"enumNames":["Rosso","Verde"],"default":"g"},
    "size": {"type":"string","oneOf":[{"const":"s","title":"Piccola"},{"const":"l","title":"Grande"}]},
    "mail": {"type":"string","format":"email"},
    "apiToken": {"type":"string","default":"abc"}
}"#;

#[test]
fn a_simple_form_keeps_the_order_and_the_limits_of_its_fields() {
    let request = from_hook(&form(SIMPLE, json!(["zeta", "age"]))).unwrap();
    assert_eq!((request.ask, request.source.as_deref()), (QuestionKind::Form, Some("demo")));
    let keys: Vec<_> = request.fields.iter().map(|field| (field.key.as_str(), field.required)).collect();
    assert_eq!(keys[..3], [("zeta", true), ("age", true), ("ratio", false)]);
    let field = |key: &str| request.fields.iter().find(|field| field.key == key).unwrap();
    assert_eq!((field("zeta").title.as_deref(), field("zeta").prompt.as_str()), (Some("Nome"), "Come ti chiami"));
    assert_eq!(field("age").input, QuestionInput::Number { integer: true, min: Some(18), max: Some(99) });
    assert_eq!(field("ratio").initial.as_deref(), Some("0.5"));
    assert_eq!((field("ok").initial.as_deref(), field("color").initial.as_deref()), (Some("0"), Some("1")));
    assert!(matches!(field("mail").input, QuestionInput::Text { format: Some(TextFormat::Email), .. }));
    // Un segreto si riconosce dal nome, e il suo valore proposto non entra nella card.
    let secrets: Vec<_> = request.fields.iter().filter(|field| field.secret).collect();
    assert_eq!(secrets.len(), 1);
    assert_eq!((secrets[0].key.as_str(), &secrets[0].initial), ("apiToken", &None));
}

#[test]
fn a_form_is_accepted_with_typed_values_declined_or_cancelled() {
    let raw = form(SIMPLE, json!(["zeta"]));
    let reply = answers(vec![
        answer("zeta", &[], Some("Ada")),
        answer("age", &[], Some("42")),
        answer("ratio", &[], Some("1.5")),
        answer("ok", &["1"], None),
        answer("color", &["1"], None),
        answer("size", &["0"], None),
    ]);
    assert_eq!(
        output(&raw, &reply).unwrap(),
        json!({ "hookEventName": "Elicitation", "action": "accept", "content": {
            "zeta": "Ada", "age": 42, "ratio": 1.5, "ok": false, "color": "g", "size": "s",
        } })
    );
    for (reply, action) in [(QuestionReply::Decline { note: None }, "decline"), (QuestionReply::Cancel, "cancel")] {
        let given = output(&raw, &reply).unwrap();
        assert_eq!(given, json!({ "hookEventName": "Elicitation", "action": action }));
    }
    for wrong in [answer("altro", &[], Some("x")), answer("age", &[], Some("x")), answer("ok", &["7"], None)] {
        assert_eq!(output(&raw, &answers(vec![wrong.clone()])), None, "{wrong:?}");
    }
}

#[test]
fn a_schema_that_is_not_simple_stays_in_the_terminal() {
    for properties in [
        r#"{"a":{"type":"array","items":{"type":"string"}}}"#,
        r#"{"a":{"type":"object","properties":{}}}"#,
        r#"{"a":{"type":"string","pattern":"^x$"}}"#,
        r#"{"a":{"type":"string","format":"date-time"}}"#,
        r#"{"a":{"type":"number","minimum":0.5}}"#,
        r#"{"a":{"type":["string","null"]}}"#,
        r#"{"a":{"type":"integer","enum":["1"]}}"#,
        r#"{"a":{}}"#,
        r#"{"a":{"type":"string"},"a":{"type":"string"}}"#,
        "[]",
    ] {
        assert_eq!(from_hook(&form(properties, json!([]))), None, "{properties}");
    }
    // Un campo richiesto che non c'e', un indirizzo da aprire, una modalita' sconosciuta.
    assert_eq!(from_hook(&form("{}", json!(["a"]))), None);
    let simple = form(r#"{"a":{"type":"string"}}"#, json!([]));
    assert!(from_hook(&simple).is_some());
    for mode in [r#""mode":"url""#, r#""mode":"form","url":"https://example.com""#] {
        assert_eq!(from_hook(&simple.replace(r#""mode":"form""#, mode)), None, "{mode}");
    }
}

#[test]
fn the_matcher_lists_exactly_the_tools_that_ask() {
    assert!(QUESTION_TOOLS_MATCHER.split('|').all(is_question_tool));
    assert_eq!(QUESTION_TOOLS_MATCHER.split('|').count(), 2);
    assert!(!is_question_tool("Bash"));
}
