//! Le domande di Codex (`item/tool/requestUserInput`) e i moduli dei server MCP
//! (`mcpServer/elicitation/request`), tradotti nella richiesta neutra della chat, e la risposta
//! nella forma che il server aspetta.

use super::wire::str_of;
use crate::agents::form_values::{choice_input, FieldChoice, FieldValue};
use crate::agents::mcp_form::{McpForm, McpSchema};
use crate::chat::{
    check_request, looks_secret, QuestionAnswer, QuestionField, QuestionInput, QuestionKind, QuestionReply,
    QuestionRequest,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// Come il TUI di Codex scrive una risposta fuori dalle opzioni: questa voce e il testo, con il
/// suo prefisso. Il modello legge la stessa cosa da qualunque parte si risponda.
const NONE_OF_THE_ABOVE: &str = "None of the above";
const NOTE_PREFIX: &str = "user_note: ";
/// I moduli con altri nomi (`openai/form`, `url`...) li sa gestire solo il terminale.
const FORM_MODE: &str = "form";
const APPROVAL_KIND: &str = "codex_approval_kind";
const TOOL_CALL: &str = "mcp_tool_call";

#[derive(Deserialize)]
struct Asked {
    questions: Vec<AskedQuestion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AskedQuestion {
    id: String,
    header: Option<String>,
    question: String,
    #[serde(default)]
    is_other: bool,
    #[serde(default)]
    is_secret: bool,
    options: Option<Vec<AskedOption>>,
}

#[derive(Deserialize)]
struct AskedOption {
    label: String,
    description: Option<String>,
}

/// Come si scrive la risposta per il server.
#[derive(Debug, Clone)]
pub(super) enum ReplyShape {
    /// Le domande di Codex: per ognuna, l'id e le etichette delle opzioni.
    Questions(Vec<(String, Option<FieldValue>)>),
    Form(McpForm),
}

fn note(text: &str) -> Value {
    format!("{NOTE_PREFIX}{}", text.trim()).into()
}

/// Le voci della risposta a una domanda; `labels` sono le sue opzioni, se ne ha.
fn entries(labels: Option<&FieldValue>, answer: &QuestionAnswer) -> Option<Vec<Value>> {
    match (labels, answer.selected.as_slice(), answer.text.as_deref()) {
        (None, [], Some(text)) => Some(vec![note(text)]),
        (Some(_), [], Some(text)) => Some(vec![NONE_OF_THE_ABOVE.into(), note(text)]),
        (Some(FieldValue::OneOf(labels)), [chosen], None) => {
            Some(vec![labels.get(chosen.parse::<usize>().ok()?)?.clone()])
        }
        _ => None,
    }
}

impl ReplyShape {
    /// Il risultato JSON-RPC di `reply`; `None` se non corrisponde alla richiesta.
    pub fn result(&self, reply: &QuestionReply) -> Option<Value> {
        let questions = match self {
            Self::Form(form) => return form.answer(reply),
            Self::Questions(questions) => questions,
        };
        let QuestionReply::Answer { answers } = reply else { return None };
        let mut given = Map::new();
        for (id, labels) in questions {
            let answer = answers.iter().find(|answer| answer.key == *id)?;
            given.insert(id.clone(), json!({ "answers": entries(labels.as_ref(), answer)? }));
        }
        Some(json!({ "answers": given }))
    }
}

/// Una richiesta da mostrare come domanda e come si risponde.
#[derive(Debug, Clone)]
pub(super) struct Asking {
    pub request: QuestionRequest,
    pub shape: ReplyShape,
}

fn field_of(question: AskedQuestion) -> (QuestionField, Option<FieldValue>) {
    let header = question.header.filter(|header| !header.trim().is_empty());
    let options = question.options.filter(|options| !options.is_empty());
    let (input, labels) = match options {
        Some(options) => {
            let choice = |option: AskedOption| FieldChoice {
                value: option.label.clone().into(),
                label: option.label,
                description: option.description,
            };
            let choices = options.into_iter().map(choice).collect();
            let (input, labels) = choice_input(choices, false, question.is_other);
            (input, Some(labels))
        }
        None => (QuestionInput::Text { min_length: None, max_length: None, format: None }, None),
    };
    // Un testo libero puo' chiedere un segreto anche senza che Codex lo dica.
    let guessed = labels.is_none() && looks_secret([question.id.as_str()].into_iter().chain(header.as_deref()));
    let field = QuestionField {
        key: question.id,
        title: header,
        prompt: question.question,
        input,
        required: true,
        secret: question.is_secret || guessed,
        initial: None,
    };
    (field, labels)
}

/// Tutte le domande di `item/tool/requestUserInput`; `None` se non si mostrano per intero.
pub(super) fn user_input(params: &Value) -> Option<Asking> {
    let asked = Asked::deserialize(params).ok()?;
    let (fields, labels): (Vec<_>, Vec<_>) = asked.questions.into_iter().map(field_of).unzip();
    let shape = ReplyShape::Questions(fields.iter().map(|field| field.key.clone()).zip(labels).collect());
    let request = QuestionRequest { ask: QuestionKind::Questions, call: None, source: None, body: None, fields };
    check_request(&request).then_some(Asking { request, shape })
}

/// I metadati della richiesta di un server MCP, se ne ha.
fn meta_of(params: &Value) -> Option<&Value> {
    params.get("_meta").filter(|meta| !meta.is_null() && meta.as_object().is_none_or(|meta| !meta.is_empty()))
}

fn is_form(params: &Value) -> bool {
    str_of(params, "mode") == Some(FORM_MODE)
}

/// I metadati del consenso a uno strumento MCP, quando la richiesta e' quello: un modulo senza campi.
pub(super) fn tool_call_meta(params: &Value) -> Option<&Value> {
    let meta = meta_of(params).filter(|meta| str_of(meta, APPROVAL_KIND) == Some(TOOL_CALL))?;
    let properties = params.get("requestedSchema")?.get("properties")?.as_object()?;
    (is_form(params) && properties.is_empty()).then_some(meta)
}

/// Il modulo di un server MCP. Con dei metadati puo' significare altro (un consenso, un accesso):
/// non si accetta senza poterlo dire, e resta al terminale.
pub(super) fn elicitation(params: &Value) -> Option<Asking> {
    if !is_form(params) || meta_of(params).is_some() {
        return None;
    }
    let schema = McpSchema::deserialize(params.get("requestedSchema")?).ok()?;
    let text = |key: &str| str_of(params, key).map(str::to_string);
    let form = schema.into_form(text("serverName"), text("message"))?;
    let request = form.request.clone();
    check_request(&request).then_some(Asking { request, shape: ReplyShape::Form(form) })
}
