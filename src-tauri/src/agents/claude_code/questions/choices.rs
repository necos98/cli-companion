//! Le domande di `AskUserQuestion`. Le opzioni viaggiano con la loro posizione, cosi'
//! la risposta ritrova l'etichetta originale qualunque testo contenga.

use crate::chat::{
    QuestionAnswer, QuestionField, QuestionInput, QuestionKind, QuestionOption, QuestionReply, QuestionRequest,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

/// Separatore delle risposte di una scelta multipla.
const SEPARATOR: &str = ", ";

#[derive(Deserialize)]
struct Asked {
    questions: Vec<AskedQuestion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AskedQuestion {
    question: String,
    header: Option<String>,
    options: Vec<AskedOption>,
    #[serde(default)]
    multi_select: bool,
}

#[derive(Deserialize)]
struct AskedOption {
    label: String,
    description: Option<String>,
    preview: Option<String>,
}

fn some_text(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

fn asked(input: &Value) -> Option<Vec<AskedQuestion>> {
    let questions = Asked::deserialize(input).ok()?.questions;
    // Le risposte si legano al testo della domanda: due uguali non si distinguono.
    let mut seen = HashSet::new();
    questions.iter().all(|question| seen.insert(question.question.as_str())).then_some(())?;
    Some(questions)
}

pub(super) fn parse(input: &Value) -> Option<QuestionRequest> {
    let option = |(at, option): (usize, AskedOption)| QuestionOption {
        value: at.to_string(),
        label: option.label,
        description: some_text(option.description),
        preview: some_text(option.preview),
    };
    let field = |(at, question): (usize, AskedQuestion)| QuestionField {
        key: at.to_string(),
        title: some_text(question.header),
        prompt: question.question,
        input: QuestionInput::Choice {
            options: question.options.into_iter().enumerate().map(option).collect(),
            multiple: question.multi_select,
            free_text: true,
        },
        required: true,
        secret: false,
        initial: None,
    };
    Some(QuestionRequest {
        ask: QuestionKind::Questions,
        call: None,
        source: None,
        body: None,
        fields: asked(input)?.into_iter().enumerate().map(field).collect(),
    })
}

pub(super) fn is_choices(request: &QuestionRequest) -> bool {
    request.ask == QuestionKind::Questions
}

/// Una voce di una risposta multipla: fra virgolette se contiene cio' che le separa.
fn quoted(item: &str) -> String {
    if item.contains([',', '"', '\\', '\n']) {
        Value::from(item).to_string()
    } else {
        item.to_string()
    }
}

/// La risposta a una domanda come la scrive il dialogo di Claude Code.
fn answer_text(question: &AskedQuestion, answer: &QuestionAnswer) -> Option<String> {
    let label = |value: &String| Some(question.options.get(value.parse::<usize>().ok()?)?.label.as_str());
    let mut items = answer.selected.iter().map(label).collect::<Option<Vec<_>>>()?;
    items.extend(answer.text.as_deref());
    match items[..] {
        [] => None,
        [only] if !question.multi_select => Some(only.to_string()),
        _ => Some(items.into_iter().map(quoted).collect::<Vec<_>>().join(SEPARATOR)),
    }
}

/// Lo strumento riparte con le sue domande e le risposte gia' date: il dialogo non compare.
pub(super) fn decision(input: &Value, reply: &QuestionReply) -> Option<Value> {
    let QuestionReply::Answer { answers } = reply else { return None };
    let mut texts = Map::new();
    for (at, question) in asked(input)?.iter().enumerate() {
        let answer = answers.iter().find(|answer| answer.key == at.to_string())?;
        texts.insert(question.question.clone(), Value::from(answer_text(question, answer)?));
    }
    let mut updated = input.clone();
    updated["answers"] = Value::Object(texts);
    Some(json!({ "permissionDecision": "allow", "updatedInput": updated }))
}

/// Divide una risposta multipla nelle sue voci, togliendo le virgolette.
fn split_items(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut quoted = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        if let (true, Some(Ok(item))) = (rest.starts_with('"'), quoted.next()) {
            let after = &rest[quoted.byte_offset()..];
            if after.is_empty() || after.starts_with(SEPARATOR) {
                items.push(item);
                rest = after.strip_prefix(SEPARATOR).unwrap_or_default();
                continue;
            }
        }
        let (item, after) = rest.split_once(SEPARATOR).unwrap_or((rest, ""));
        items.push(item.to_string());
        rest = after;
    }
    items
}

fn read_answer(field: &QuestionField, text: &str) -> QuestionAnswer {
    let QuestionInput::Choice { options, multiple, .. } = &field.input else {
        return QuestionAnswer { key: field.key.clone(), selected: Vec::new(), text: Some(text.to_string()) };
    };
    let items = if *multiple { split_items(text) } else { vec![text.to_string()] };
    let mut selected = Vec::new();
    let mut free = Vec::new();
    for item in items {
        match options.iter().find(|option| option.label == item) {
            Some(option) => selected.push(option.value.clone()),
            None => free.push(item),
        }
    }
    let text = (!free.is_empty()).then(|| free.join(SEPARATOR));
    QuestionAnswer { key: field.key.clone(), selected, text }
}

/// Le risposte nel risultato dello strumento, date dalla chat o dal terminale.
pub(super) fn reply_of(request: &QuestionRequest, result: &Value) -> Option<QuestionReply> {
    let given = result.get("answers")?.as_object()?;
    let answers: Vec<_> = request
        .fields
        .iter()
        .filter_map(|field| Some(read_answer(field, given.get(&field.prompt)?.as_str()?)))
        .collect();
    (!answers.is_empty()).then_some(QuestionReply::Answer { answers })
}
