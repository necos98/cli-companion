//! I moduli dei server MCP (`elicitation/create`), in comune fra le integrazioni che li
//! portano alla chat. Si gestiscono i campi semplici: testo, numero, si'/no, scelta singola
//! e multipla. Uno schema con altro resta al terminale: la chat non deve accettare cio' che
//! non sa mostrare.

use super::form_values::{
    any_count_fits, choice_input, text_format, whole_limit, yes_no, FieldChoice, FieldValue, FormValues,
};
use crate::chat::{looks_secret, QuestionField, QuestionInput, QuestionKind, QuestionReply, QuestionRequest};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Number, Value};
use std::fmt;

/// Lo schema di un modulo. Una parola chiave sconosciuta puo' essere un vincolo: non si gestisce.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct McpSchema {
    #[serde(rename = "type")]
    kind: String,
    properties: Properties,
    required: Option<Vec<String>>,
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
    items: Option<Items>,
    min_items: Option<u64>,
    max_items: Option<u64>,
}

/// Le voci fra cui scegliere in un elenco.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Items {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "enum")]
    values: Option<Vec<String>>,
    any_of: Option<Vec<Titled>>,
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

/// Un modulo che la chat sa mostrare, e come si scrive la risposta.
#[derive(Debug, Clone)]
pub(super) struct McpForm {
    pub request: QuestionRequest,
    values: FormValues,
}

fn plain_choice(value: String, label: Option<String>) -> FieldChoice {
    FieldChoice { label: label.unwrap_or_else(|| value.clone()), value: value.into(), description: None }
}

fn titled_choices(options: Vec<Titled>) -> Vec<FieldChoice> {
    options.into_iter().map(|option| plain_choice(option.value, option.title)).collect()
}

impl Property {
    fn many(&mut self) -> Option<(QuestionInput, FieldValue)> {
        let items = self.items.take()?;
        if items.kind.is_some_and(|kind| kind != "string") {
            return None;
        }
        let choices = match (items.values, items.any_of) {
            (Some(values), None) => values.into_iter().map(|value| plain_choice(value, None)).collect(),
            (None, Some(options)) => titled_choices(options),
            _ => return None,
        };
        any_count_fits(self.min_items, self.max_items, choices.len()).then(|| choice_input(choices, true, false))
    }

    fn one(&mut self) -> Option<Vec<FieldChoice>> {
        if let Some(options) = self.one_of.take() {
            return Some(titled_choices(options));
        }
        let names = self.enum_names.take().unwrap_or_default();
        let values = self.values.take()?.into_iter().enumerate();
        Some(values.map(|(at, value)| plain_choice(value, names.get(at).cloned())).collect())
    }

    fn input(&mut self) -> Option<(QuestionInput, FieldValue)> {
        if self.kind == "array" {
            return self.many();
        }
        if self.items.is_some() || self.min_items.is_some() || self.max_items.is_some() {
            return None;
        }
        if self.kind == "boolean" {
            return Some(choice_input(yes_no(), false, false));
        }
        if let Some(choices) = self.one() {
            return (self.kind == "string").then(|| choice_input(choices, false, false));
        }
        match self.kind.as_str() {
            "string" => {
                let format = text_format(self.format.as_deref()).ok()?;
                let input = QuestionInput::Text { min_length: self.min_length, max_length: self.max_length, format };
                Some((input, FieldValue::Text))
            }
            "number" | "integer" => {
                let integer = self.kind == "integer";
                let (min, max) = (whole_limit(self.minimum.as_ref()).ok()?, whole_limit(self.maximum.as_ref()).ok()?);
                let value = if integer { FieldValue::Integer } else { FieldValue::Number };
                Some((QuestionInput::Number { integer, min, max }, value))
            }
            _ => None,
        }
    }

    fn into_field(mut self, name: &str, required: bool) -> Option<(QuestionField, FieldValue)> {
        let (input, value) = self.input()?;
        let secret =
            looks_secret([Some(name), self.title.as_deref(), self.description.as_deref()].into_iter().flatten());
        let initial = self.default.as_ref().and_then(|default| value.initial(default)).filter(|_| !secret);
        let some_text = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        let title = some_text(self.title).unwrap_or_else(|| name.to_string());
        let (title, prompt) = match some_text(self.description) {
            Some(description) => (Some(title), description),
            None => (None, title),
        };
        Some((QuestionField { key: name.to_string(), title, prompt, input, required, secret, initial }, value))
    }
}

impl McpSchema {
    /// Il modulo chiesto da `source` con il testo `message`, se e' fatto solo di campi gestiti.
    pub fn into_form(self, source: Option<String>, message: Option<String>) -> Option<McpForm> {
        if self.kind != "object" {
            return None;
        }
        let required = self.required.unwrap_or_default();
        let (mut fields, mut values) = (Vec::new(), FormValues::default());
        for (name, property) in self.properties.0 {
            let (field, value) = property.into_field(&name, required.contains(&name))?;
            fields.push(field);
            values.push(name, value);
        }
        // Un campo richiesto che non esiste non si potrebbe mai dare.
        if !required.iter().all(|name| values.has(name)) {
            return None;
        }
        let request = QuestionRequest { ask: QuestionKind::Form, call: None, source, body: message, fields };
        Some(McpForm { request, values })
    }
}

impl McpForm {
    /// La risposta per il server: `action` e, se si accetta, `content`.
    pub fn answer(&self, reply: &QuestionReply) -> Option<Value> {
        Some(match reply {
            QuestionReply::Answer { answers } => {
                json!({ "action": "accept", "content": self.values.content(answers)? })
            }
            QuestionReply::Decline { .. } => json!({ "action": "decline" }),
            QuestionReply::Cancel => json!({ "action": "cancel" }),
        })
    }
}
