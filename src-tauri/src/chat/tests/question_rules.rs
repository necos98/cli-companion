//! Le regole delle domande: cosa si puo' mostrare, quali risposte valgono, cosa resta.

use crate::chat::limits::{MAX_ANSWER_BYTES, MAX_QUESTION_FIELDS, MAX_QUESTION_TEXT_BYTES, MAX_REPLY_BYTES};
use crate::chat::question_rules::{check_request, looks_secret, validate_reply, without_secrets};
use crate::chat::{
    QuestionAnswer, QuestionField, QuestionInput, QuestionKind, QuestionReply, QuestionRequest, TextFormat,
};

fn choices(prompt: &str, labels: &[&str]) -> QuestionRequest {
    QuestionRequest::plain(prompt.to_string(), labels.iter().map(|label| label.to_string()).collect())
}

fn multiple(mut request: QuestionRequest) -> QuestionRequest {
    if let QuestionInput::Choice { multiple, .. } = &mut request.fields[0].input {
        *multiple = true;
    }
    request
}

fn plan() -> QuestionRequest {
    let body = Some("# Piano".to_string());
    QuestionRequest { ask: QuestionKind::Plan, body, fields: Vec::new(), ..choices("", &[]) }
}

fn form(input: QuestionInput, required: bool) -> QuestionRequest {
    let field = QuestionField {
        key: "campo".to_string(),
        title: None,
        prompt: "Campo".to_string(),
        input,
        required,
        secret: false,
        initial: None,
    };
    QuestionRequest { ask: QuestionKind::Form, fields: vec![field], ..choices("", &[]) }
}

fn text(format: Option<TextFormat>) -> QuestionInput {
    QuestionInput::Text { min_length: Some(3), max_length: Some(12), format }
}

fn answer(key: &str, selected: &[&str], text: Option<&str>) -> QuestionAnswer {
    QuestionAnswer {
        key: key.to_string(),
        selected: selected.iter().map(|value| value.to_string()).collect(),
        text: text.map(str::to_string),
    }
}

fn given(key: &str, selected: &[&str], text: Option<&str>) -> QuestionReply {
    QuestionReply::Answer { answers: vec![answer(key, selected, text)] }
}

#[test]
fn only_a_request_that_fits_whole_is_shown() {
    assert!(check_request(&choices("Quale?", &["A", "B"])) && check_request(&plan()));
    assert!(check_request(&form(text(None), false)));
    assert!(!check_request(&choices("Quale?", &[])), "una scelta senza opzioni");
    assert!(!check_request(&choices(" ", &["A"])));
    assert!(!check_request(&choices(&"x".repeat(MAX_QUESTION_TEXT_BYTES + 1), &["A"])));
    assert!(!check_request(&choices("Quale?", &["A", " "])));
    let mut many = choices("Quale?", &["A"]);
    many.fields =
        (0..=MAX_QUESTION_FIELDS).map(|n| QuestionField { key: n.to_string(), ..many.fields[0].clone() }).collect();
    assert!(!check_request(&many));
    many.fields.truncate(2);
    assert!(check_request(&many));
    many.fields[1].key = many.fields[0].key.clone();
    assert!(!check_request(&many), "due campi con la stessa chiave");
    assert!(!check_request(&QuestionRequest { body: None, ..plan() }));
    assert!(!check_request(&QuestionRequest { fields: Vec::new(), ..choices("Quale?", &["A"]) }));
}

#[test]
fn a_question_accepts_an_offered_option_or_a_text() {
    let request = choices("Quale?", &["A", "B"]);
    assert_eq!(validate_reply(&request, given("0", &["1"], None)), Ok(given("0", &["1"], None)));
    assert_eq!(validate_reply(&request, given("0", &[], Some("  altro\u{7} "))), Ok(given("0", &[], Some("altro"))));
    for (reply, reason) in [
        (given("0", &["7"], None), "non prevista"),
        (given("0", &["0", "1"], None), "una sola"),
        (given("0", &["0"], Some("e altro")), "una sola"),
        (given("0", &[], Some("  ")), "Manca"),
        (given("9", &["0"], None), "non corrisponde"),
        (QuestionReply::Answer { answers: Vec::new() }, "Manca"),
        (QuestionReply::Answer { answers: vec![answer("0", &["0"], None); 2] }, "non corrisponde"),
        (given("0", &[], Some(&"x".repeat(MAX_ANSWER_BYTES + 1))), "troppo lunga"),
        (QuestionReply::Decline { note: None }, "non prevista"),
        (QuestionReply::Cancel, "non prevista"),
    ] {
        let error = validate_reply(&request, reply).unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
    }
}

#[test]
fn a_multiple_choice_keeps_the_order_of_the_options() {
    let request = multiple(choices("Quali?", &["A", "B", "C"]));
    let reply = validate_reply(&request, given("0", &["2", "0", "2"], Some("altro")));
    assert_eq!(reply, Ok(given("0", &["0", "2"], Some("altro"))));
}

#[test]
fn every_question_needs_an_answer() {
    let mut request = choices("Prima?", &["A"]);
    request.fields.push(QuestionField { key: "1".into(), required: false, ..request.fields[0].clone() });
    assert!(validate_reply(&request, given("0", &["0"], None)).is_err());
    let reply = |keys: [&str; 2]| QuestionReply::Answer { answers: keys.map(|key| answer(key, &["0"], None)).into() };
    assert_eq!(validate_reply(&request, reply(["1", "0"])), Ok(reply(["0", "1"])));
}

#[test]
fn a_plan_is_approved_or_sent_back_with_a_note() {
    let approved = QuestionReply::Answer { answers: Vec::new() };
    assert_eq!(validate_reply(&plan(), approved.clone()), Ok(approved));
    let note = |text: &str| QuestionReply::Decline { note: Some(text.to_string()) };
    assert_eq!(validate_reply(&plan(), note("più test")), Ok(note("più test")));
    assert_eq!(validate_reply(&plan(), note(" \n ")), Ok(QuestionReply::Decline { note: None }));
    assert!(validate_reply(&plan(), QuestionReply::Cancel).is_err());
    assert!(validate_reply(&plan(), given("0", &[], Some("x"))).is_err());
}

#[test]
fn the_fields_of_a_form_respect_their_type() {
    let check =
        |input: QuestionInput, value: &str| validate_reply(&form(input, true), given("campo", &[], Some(value)));
    assert!(check(text(None), "abc").is_ok());
    assert!(check(text(None), "ab").unwrap_err().contains("corto"));
    assert!(check(text(None), &"à".repeat(12)).is_ok(), "il limite e' in caratteri");
    assert!(check(text(None), &"a".repeat(13)).unwrap_err().contains("lungo"));
    for (format, good, bad) in [
        (TextFormat::Email, "a@b.it", ["a@b", "a b@c.it", "@b.it"]),
        (TextFormat::Uri, "http://a", ["nessuno", "1a:b", "a: b"]),
        (TextFormat::Date, "2028-02-29", ["2027-02-29", "2027-13-01", "27-1-1"]),
    ] {
        assert!(check(text(Some(format)), good).is_ok(), "{good}");
        for bad in bad {
            assert!(check(text(Some(format)), bad).is_err(), "{bad}");
        }
    }
    let number = |integer| QuestionInput::Number { integer, min: Some(1), max: Some(9) };
    assert_eq!(check(number(true), " 5 "), Ok(given("campo", &[], Some("5"))));
    for bad in ["0", "10", "1.5", "cinque", "NaN"] {
        assert!(check(number(true), bad).is_err(), "{bad}");
    }
    assert!(check(number(false), "1.5").is_ok());
    for bad in ["inf", "NaN", "9.1"] {
        assert!(check(number(false), bad).is_err(), "{bad}");
    }
}

#[test]
fn an_optional_field_can_stay_empty_and_a_form_can_be_refused() {
    let empty = QuestionReply::Answer { answers: Vec::new() };
    assert_eq!(validate_reply(&form(text(None), false), given("campo", &[], Some(""))), Ok(empty));
    assert!(validate_reply(&form(text(None), true), given("campo", &[], Some(""))).is_err());
    for reply in [QuestionReply::Decline { note: None }, QuestionReply::Cancel] {
        assert_eq!(validate_reply(&form(text(None), true), reply.clone()), Ok(reply));
    }
}

#[test]
fn a_reply_that_does_not_fit_the_channel_is_refused() {
    let mut request = choices("Quale?", &["A"]);
    let long = "\"".repeat(MAX_ANSWER_BYTES);
    let count = MAX_REPLY_BYTES / MAX_ANSWER_BYTES;
    request.fields = (0..count).map(|n| QuestionField { key: n.to_string(), ..request.fields[0].clone() }).collect();
    let answers = (0..count).map(|n| answer(&n.to_string(), &[], Some(&long))).collect();
    assert!(validate_reply(&request, QuestionReply::Answer { answers }).unwrap_err().contains("troppo lunga"));
}

#[test]
fn secrets_are_recognised_and_never_kept() {
    for name in ["password", "API_KEY", "apiKey", "Access Token", "userPassword", "PIN", "Codice OTP", "client-secret"]
    {
        assert!(looks_secret([name]), "{name}");
    }
    for name in ["nome", "shipping", "spinner", "Opzione", "email"] {
        assert!(!looks_secret([name]), "{name}");
    }
    let mut request = form(text(None), true);
    request.fields.push(QuestionField { key: "segreto".into(), secret: true, ..request.fields[0].clone() });
    let visible = answer("campo", &[], Some("visibile"));
    let reply = QuestionReply::Answer { answers: vec![visible.clone(), answer("segreto", &[], Some("hunter2"))] };
    let kept = QuestionReply::Answer { answers: vec![visible, answer("segreto", &[], None)] };
    assert_eq!(without_secrets(&request, &reply), kept);
}
