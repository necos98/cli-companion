//! I campi dei moduli degli agenti e i valori da restituire, in comune fra le integrazioni:
//! le opzioni viaggiano con la loro posizione, cosi' la risposta ritrova il valore originale
//! (testo, numero, si'/no) qualunque cosa contenga.

use crate::chat::{QuestionAnswer, QuestionInput, QuestionOption, TextFormat};
use serde_json::{Map, Number, Value};

/// Un'opzione di una scelta: il valore per chi ha chiesto e cosa legge l'utente.
#[derive(Debug, Clone)]
pub(super) struct FieldChoice {
    pub value: Value,
    pub label: String,
    pub description: Option<String>,
}

/// Il tipo del valore da restituire per un campo.
#[derive(Debug, Clone)]
pub(super) enum FieldValue {
    Text,
    Integer,
    Number,
    /// Uno dei valori, nell'ordine in cui si mostrano le opzioni, o il testo scritto se il campo lo ammette.
    OneOf(Vec<Value>),
    /// Un elenco di valori, con in coda il testo scritto.
    AnyOf(Vec<Value>),
}

/// Le opzioni sì e no di un campo booleano.
pub(super) fn yes_no() -> Vec<FieldChoice> {
    let choice =
        |value: bool, label: &str| FieldChoice { value: value.into(), label: label.to_string(), description: None };
    vec![choice(true, "Sì"), choice(false, "No")]
}

/// Una scelta fra `choices` e come se ne rilegge la risposta.
pub(super) fn choice_input(choices: Vec<FieldChoice>, multiple: bool, free_text: bool) -> (QuestionInput, FieldValue) {
    let values = choices.iter().map(|choice| choice.value.clone()).collect();
    let option = |(at, choice): (usize, FieldChoice)| QuestionOption {
        value: at.to_string(),
        label: choice.label,
        description: choice.description.filter(|text| !text.trim().is_empty()),
        preview: None,
    };
    let options = choices.into_iter().enumerate().map(option).collect();
    let value = if multiple { FieldValue::AnyOf(values) } else { FieldValue::OneOf(values) };
    (QuestionInput::Choice { options, multiple, free_text }, value)
}

/// Un limite intero; uno con decimali non si sa mostrare. `Err` = non gestito.
pub(super) fn whole_limit(limit: Option<&Number>) -> Result<Option<i64>, ()> {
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

/// Il formato di un testo. `Err` = la chat non lo sa controllare.
pub(super) fn text_format(format: Option<&str>) -> Result<Option<TextFormat>, ()> {
    match format {
        None => Ok(None),
        Some("email") => Ok(Some(TextFormat::Email)),
        Some("uri") => Ok(Some(TextFormat::Uri)),
        Some("date") => Ok(Some(TextFormat::Date)),
        Some(_) => Err(()),
    }
}

/// I limiti di quante opzioni scegliere valgono comunque? Un campo senza scelte non si
/// manda, quindi un minimo di una e' sempre rispettato.
pub(super) fn any_count_fits(min: Option<u64>, max: Option<u64>, choices: usize) -> bool {
    min.is_none_or(|min| min <= 1) && max.is_none_or(|max| max >= choices as u64)
}

impl FieldValue {
    /// Il valore proposto, come lo porta la scheda. Di piu' scelte proposte insieme la scheda non sa dire.
    pub fn initial(&self, default: &Value) -> Option<String> {
        let position =
            |values: &[Value], default: &Value| values.iter().position(|v| v == default).map(|at| at.to_string());
        match (self, default) {
            (Self::OneOf(values), default) => position(values, default),
            (Self::AnyOf(values), Value::Array(defaults)) => match &defaults[..] {
                [only] => position(values, only),
                _ => None,
            },
            (Self::Text, Value::String(text)) => Some(text.clone()),
            (Self::Integer | Self::Number, Value::Number(number)) => Some(number.to_string()),
            _ => None,
        }
    }

    fn of(&self, answer: &QuestionAnswer) -> Option<Value> {
        let chosen = |values: &[Value]| -> Option<Vec<Value>> {
            let value = |at: &String| values.get(at.parse::<usize>().ok()?).cloned();
            let mut chosen = answer.selected.iter().map(value).collect::<Option<Vec<_>>>()?;
            chosen.extend(answer.text.clone().map(Value::from));
            Some(chosen)
        };
        match self {
            Self::OneOf(values) => chosen(values)?.into_iter().next(),
            Self::AnyOf(values) => chosen(values).map(Value::from),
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

/// Nome e tipo di ogni campo di un modulo.
#[derive(Debug, Clone, Default)]
pub(super) struct FormValues(Vec<(String, FieldValue)>);

impl FormValues {
    pub fn push(&mut self, name: String, value: FieldValue) {
        self.0.push((name, value));
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|(known, _)| known == name)
    }

    /// I valori delle risposte, per nome del campo. `None` se una non corrisponde al modulo.
    pub fn content(&self, answers: &[QuestionAnswer]) -> Option<Map<String, Value>> {
        let mut content = Map::new();
        for answer in answers {
            let (name, value) = self.0.iter().find(|(name, _)| *name == answer.key)?;
            content.insert(name.clone(), value.of(answer)?);
        }
        Some(content)
    }
}
