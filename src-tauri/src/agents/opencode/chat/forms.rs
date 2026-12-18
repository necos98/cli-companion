//! I moduli di OpenCode (`Form.Info`: domande dell'agente, richieste dei plugin e dei server
//! MCP), tradotti nella richiesta neutra della chat, e la risposta nella forma di
//! `POST .../form/{id}/reply`. I campi seguono lo schema OpenAPI del server: cio' che la chat
//! non sa mostrare o controllare (indirizzi da aprire, campi nascosti o condizionati, testi con
//! un modello da rispettare) lascia tutto il modulo al terminale.

use super::wire::is_safe_id;
use crate::agents::form_values::{
    any_count_fits, choice_input, text_format, whole_limit, yes_no, FieldChoice, FieldValue, FormValues,
};
use crate::chat::{
    check_request, looks_secret, QuestionAnswer, QuestionField, QuestionInput, QuestionKind, QuestionRequest,
};
use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Deserialize)]
struct Form {
    id: String,
    title: String,
    fields: Vec<Field>,
}

/// Un campo. Una chiave sconosciuta puo' essere un vincolo: non si gestisce.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Field {
    key: String,
    #[serde(rename = "type")]
    kind: String,
    title: Option<String>,
    description: Option<String>,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    hidden: bool,
    when: Option<Vec<Value>>,
    default: Option<Value>,
    options: Option<Vec<Choice>>,
    #[serde(default)]
    custom: bool,
    format: Option<String>,
    min_length: Option<u32>,
    max_length: Option<u32>,
    pattern: Option<String>,
    /// Solo un suggerimento: la scheda non lo mostra.
    #[serde(rename = "placeholder")]
    _placeholder: Option<String>,
    minimum: Option<Value>,
    maximum: Option<Value>,
    min_items: Option<u64>,
    max_items: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    value: String,
    label: String,
    description: Option<String>,
}

/// Un modulo a cui si puo' rispondere dalla chat.
#[derive(Debug, Clone)]
pub(super) struct OpenForm {
    /// L'id del modulo per il server.
    pub id: String,
    pub request: QuestionRequest,
    values: FormValues,
}

/// Un limite numerico; il server scrive quelli infiniti come testo. `None` = non gestito.
fn limit(value: Option<&Value>) -> Option<Option<i64>> {
    match value {
        None => Some(None),
        Some(Value::Number(number)) => whole_limit(Some(number)).ok(),
        Some(_) => None,
    }
}

fn choices_of(options: Vec<Choice>) -> Vec<FieldChoice> {
    let choice = |option: Choice| FieldChoice {
        value: option.value.into(),
        label: option.label,
        description: option.description,
    };
    options.into_iter().map(choice).collect()
}

impl Field {
    fn input(&mut self) -> Option<(QuestionInput, FieldValue)> {
        let options = self.options.take().map(choices_of);
        match (self.kind.as_str(), options) {
            ("string", Some(options)) => {
                // Dei limiti sul testo scritto fuori dalle opzioni la scheda non sa dire.
                let free = self.format.is_none() && self.min_length.is_none() && self.max_length.is_none();
                free.then(|| choice_input(options, false, self.custom))
            }
            ("string", None) => {
                let format = text_format(self.format.as_deref()).ok()?;
                let input = QuestionInput::Text { min_length: self.min_length, max_length: self.max_length, format };
                Some((input, FieldValue::Text))
            }
            ("multiselect", Some(options)) => {
                let most = options.len() + usize::from(self.custom);
                any_count_fits(self.min_items, self.max_items, most).then(|| choice_input(options, true, self.custom))
            }
            ("boolean", None) => Some(choice_input(yes_no(), false, false)),
            ("number" | "integer", None) => {
                let integer = self.kind == "integer";
                let (min, max) = (limit(self.minimum.as_ref())?, limit(self.maximum.as_ref())?);
                let value = if integer { FieldValue::Integer } else { FieldValue::Number };
                Some((QuestionInput::Number { integer, min, max }, value))
            }
            _ => None,
        }
    }

    fn into_field(mut self) -> Option<(QuestionField, FieldValue)> {
        if self.hidden || self.pattern.is_some() || self.when.as_ref().is_some_and(|when| !when.is_empty()) {
            return None;
        }
        let (input, value) = self.input()?;
        let texts = [Some(self.key.as_str()), self.title.as_deref(), self.description.as_deref()];
        let secret = looks_secret(texts.into_iter().flatten());
        let initial = self.default.as_ref().and_then(|default| value.initial(default)).filter(|_| !secret);
        let some_text = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        let title = some_text(self.title).unwrap_or_else(|| self.key.clone());
        let (title, prompt) = match some_text(self.description) {
            Some(description) => (Some(title), description),
            None => (None, title),
        };
        Some((QuestionField { key: self.key, title, prompt, input, required: self.required, secret, initial }, value))
    }
}

impl OpenForm {
    /// Il modulo `form` del server, se la chat lo sa mostrare per intero.
    pub fn read(form: &Value) -> Option<Self> {
        let form = Form::deserialize(form).ok().filter(|form| is_safe_id(&form.id))?;
        let (mut fields, mut values) = (Vec::new(), FormValues::default());
        for field in form.fields {
            let (field, value) = field.into_field()?;
            values.push(field.key.clone(), value);
            fields.push(field);
        }
        let body = Some(form.title).filter(|title| !title.trim().is_empty());
        let request = QuestionRequest { ask: QuestionKind::Form, call: None, source: None, body, fields };
        (!request.fields.is_empty() && check_request(&request)).then_some(Self { id: form.id, request, values })
    }

    /// I valori da mandare al server, per chiave del campo. `None` se non corrispondono al modulo.
    pub fn answer(&self, answers: &[QuestionAnswer]) -> Option<Map<String, Value>> {
        self.values.content(answers)
    }
}
