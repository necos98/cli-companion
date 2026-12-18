//! I moduli dei server MCP (hook `Elicitation`). Si gestiscono i campi semplici: testo,
//! numero, si'/no e scelta singola. Uno schema con altro, e le richieste che aprono un
//! indirizzo, restano al terminale: la chat non deve accettare cio' che non sa mostrare.

use crate::chat::{
    looks_secret, QuestionAnswer, QuestionField, QuestionInput, QuestionKind, QuestionOption, QuestionReply,
    QuestionRequest, TextFormat,
};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Map, Number, Value};
use std::fmt;

const FORM_MODE: &str = "form";

#[derive(Deserialize)]
struct Elicitation {
    mcp_server_name: Option<String>,
    message: Option<String>,
    mode: Option<String>,
    url: Option<Value>,
    requested_schema: Schema,
}

/// Una parola chiave sconosciuta puo' essere un vincolo: lo schema non si gestisce.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Schema {
    #[serde(rename = "type")]
    kind: String,
    properties: Properties,
    #[serde(default)]
    required: Vec<String>,
    #[serde(rename = "$schema")]
    _schema: Option<Value>,
    #[serde(rename = "title")]
    _title: Option<Value>,
    #[serde(rename = "description")]
    _description: Option<Value>,
    #[serde(rename = "additionalProperties")]
    _additional: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Property {
    #[serde(rename = "type")]
    kind: String,
    title: Option<String>,
    description: Option<String>,
    default: Option<Value>,
    #[serde(rename = "enum")]
    values: Option<Vec<String>>,
    enum_names: Option<Vec<String>>,
    one_of: Option<Vec<Titled>>,
    min_length: Option<u32>,
    max_length: Option<u32>,
    format: Option<String>,
    minimum: Option<Number>,
    maximum: Option<Number>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Titled {
    #[serde(rename = "const")]
    value: String,
    title: Option<String>,
}

/// I campi nell'ordine in cui il server li ha scritti (una mappa li riordinerebbe).
struct Properties(Vec<(String, Property)>);

impl<'de> Deserialize<'de> for Properties {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InOrder;
        impl<'de> Visitor<'de> for InOrder {
            type Value = Properties;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("i campi di un modulo")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Properties, A::Error> {
                let mut fields = Vec::new();
                while let Some(field) = map.next_entry()? {
                    fields.push(field);
                }
                Ok(Properties(fields))
            }
        }
        deserializer.deserialize_map(InOrder)
    }
}

/// Il tipo del valore da restituire al server per un campo.
enum Returns {
    Text,
    Integer,
    Number,
    /// I valori delle opzioni, nell'ordine in cui si mostrano.
    OneOf(Vec<Value>),
}

pub(super) struct Form {
    pub request: QuestionRequest,
    /// Nome e tipo di ogni campo, nell'ordine di `request.fields`.
    fields: Vec<(String, Returns)>,
}

/// Un limite intero; uno con decimali non si sa mostrare. `Err` = non gestito.
fn whole(limit: Option<&Number>) -> Result<Option<i64>, ()> {
    let Some(limit) = limit else { return Ok(None) };
    if let Some(limit) = limit.as_i64() {
        return Ok(Some(limit));
    }
    // Fin qui un numero in virgola mobile rappresenta ogni intero.
    const EXACT: f64 = 9_007_199_254_740_992.0;
    match limit.as_f64() {
        Some(limit) if limit.fract() == 0.0 && limit.abs() <= EXACT => Ok(Some(limit as i64)),
        _ => Err(()),
    }
}

fn text_format(format: Option<&str>) -> Result<Option<TextFormat>, ()> {
    match format {
        None => Ok(None),
        Some("email") => Ok(Some(TextFormat::Email)),
        Some("uri") => Ok(Some(TextFormat::Uri)),
        Some("date") => Ok(Some(TextFormat::Date)),
        Some(_) => Err(()),
    }
}

impl Property {
    /// Valori ed etichette di una scelta, se il campo lo e'.
    fn choices(&self) -> Option<Vec<(Value, String)>> {
        if self.kind == "boolean" {
            return Some(vec![(Value::Bool(true), "Sì".to_string()), (Value::Bool(false), "No".to_string())]);
        }
        if let Some(options) = &self.one_of {
            let label = |option: &Titled| option.title.clone().unwrap_or_else(|| option.value.clone());
            return Some(options.iter().map(|option| (json!(option.value), label(option))).collect());
        }
        let names = self.enum_names.as_deref().unwrap_or_default();
        let label = |(at, value): (usize, &String)| (json!(value), names.get(at).unwrap_or(value).clone());
        Some(self.values.as_ref()?.iter().enumerate().map(label).collect())
    }

    fn input(&self) -> Option<(QuestionInput, Returns)> {
        if let Some(choices) = self.choices() {
            let (values, labels): (Vec<_>, Vec<_>) = choices.into_iter().unzip();
            let option = |(at, label): (usize, String)| QuestionOption {
                value: at.to_string(),
                label,
                description: None,
                preview: None,
            };
            let options = labels.into_iter().enumerate().map(option).collect();
            let returns = Returns::OneOf(values);
            return matches!(self.kind.as_str(), "boolean" | "string")
                .then_some((QuestionInput::Choice { options, multiple: false, free_text: false }, returns));
        }
        match self.kind.as_str() {
            "string" => {
                let format = text_format(self.format.as_deref()).ok()?;
                let input = QuestionInput::Text { min_length: self.min_length, max_length: self.max_length, format };
                Some((input, Returns::Text))
            }
            "number" | "integer" => {
                let integer = self.kind == "integer";
                let (min, max) = (whole(self.minimum.as_ref()).ok()?, whole(self.maximum.as_ref()).ok()?);
                let returns = if integer { Returns::Integer } else { Returns::Number };
                Some((QuestionInput::Number { integer, min, max }, returns))
            }
            _ => None,
        }
    }

    fn initial(&self, returns: &Returns) -> Option<String> {
        let default = self.default.as_ref()?;
        match (returns, default) {
            (Returns::OneOf(values), default) => values.iter().position(|v| v == default).map(|at| at.to_string()),
            (Returns::Text, Value::String(text)) => Some(text.clone()),
            (Returns::Integer | Returns::Number, Value::Number(number)) => Some(number.to_string()),
            _ => None,
        }
    }

    fn into_field(self, name: &str, required: bool) -> Option<(QuestionField, Returns)> {
        let (input, returns) = self.input()?;
        let secret =
            looks_secret([Some(name), self.title.as_deref(), self.description.as_deref()].into_iter().flatten());
        let initial = self.initial(&returns).filter(|_| !secret);
        let some_text = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        let title = some_text(self.title).unwrap_or_else(|| name.to_string());
        let (title, prompt) = match some_text(self.description) {
            Some(description) => (Some(title), description),
            None => (None, title),
        };
        Some((QuestionField { key: name.to_string(), title, prompt, input, required, secret, initial }, returns))
    }
}

/// Il modulo nello stdin dell'hook, se e' fatto solo di campi gestiti.
pub(super) fn parse(raw: &str) -> Option<Form> {
    let asked: Elicitation = serde_json::from_str(raw).ok()?;
    let schema = asked.requested_schema;
    let is_form = asked.mode.as_deref().is_none_or(|mode| mode == FORM_MODE) && asked.url.is_none();
    if !is_form || schema.kind != "object" {
        return None;
    }
    let mut fields = Vec::new();
    let mut returns = Vec::new();
    for (name, property) in schema.properties.0 {
        let (field, kind) = property.into_field(&name, schema.required.contains(&name))?;
        fields.push(field);
        returns.push((name, kind));
    }
    // Un campo richiesto che non esiste non si potrebbe mai dare.
    if schema.required.iter().any(|name| !returns.iter().any(|(known, _)| known == name)) {
        return None;
    }
    let request = QuestionRequest {
        ask: QuestionKind::Form,
        call: None,
        source: asked.mcp_server_name,
        body: asked.message,
        fields,
    };
    Some(Form { request, fields: returns })
}

impl Returns {
    fn value(&self, answer: &QuestionAnswer) -> Option<Value> {
        match self {
            Self::OneOf(values) => values.get(answer.selected.first()?.parse::<usize>().ok()?).cloned(),
            Self::Text => answer.text.clone().map(Value::from),
            Self::Integer => answer.text.as_ref()?.parse::<i64>().ok().map(Value::from),
            Self::Number => {
                let text = answer.text.as_ref()?;
                let whole = text.parse::<i64>().ok().map(Value::from);
                whole.or_else(|| Number::from_f64(text.parse().ok()?).map(Value::from))
            }
        }
    }
}

impl Form {
    /// L'azione da restituire al server, senza il nome dell'hook.
    pub fn answer(&self, reply: &QuestionReply) -> Option<Value> {
        match reply {
            QuestionReply::Answer { answers } => {
                let mut content = Map::new();
                for answer in answers {
                    let (name, returns) = self.fields.iter().find(|(name, _)| *name == answer.key)?;
                    content.insert(name.clone(), returns.value(answer)?);
                }
                Some(json!({ "action": "accept", "content": content }))
            }
            QuestionReply::Decline { .. } => Some(json!({ "action": "decline" })),
            QuestionReply::Cancel => Some(json!({ "action": "cancel" })),
        }
    }
}
