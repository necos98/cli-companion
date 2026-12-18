//! Le regole delle richieste all'utente, logica pura: quali si possono mostrare
//! nella chat (`check_request`), quali risposte sono ammesse (`validate_reply`) e
//! cosa resta di una risposta nella conversazione (`without_secrets`).

use super::limits::{
    MAX_ANSWER_BYTES, MAX_CHOICES, MAX_ID_BYTES, MAX_QUESTION_FIELDS, MAX_QUESTION_TEXT_BYTES, MAX_REPLY_BYTES,
    MAX_TEXT_BYTES,
};
use super::question::{
    QuestionAnswer, QuestionField, QuestionInput, QuestionKind, QuestionOption, QuestionReply, QuestionRequest,
    QuestionState, TextFormat,
};
use std::collections::HashSet;

/// Parole che fanno pensare a un segreto, nel nome o nel titolo di un campo.
const SECRET_WORDS: [&str; 17] = [
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "pwd",
    "secret",
    "segreto",
    "token",
    "apikey",
    "credential",
    "credenziali",
    "privatekey",
    "accesskey",
    "otp",
    "pin",
    "cvv",
    "cvc",
];
/// Parole di `SECRET_WORDS` cosi' corte che valgono solo intere (`pin`, non `shipping`).
const WHOLE_WORD_MAX: usize = 4;

/// Uno dei testi (nome, titolo, descrizione di un campo) fa pensare a un segreto?
/// Nel dubbio si': il costo e' solo una risposta che non resta nella conversazione.
pub fn looks_secret<'a>(texts: impl IntoIterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|text| {
        let mut words: Vec<String> = Vec::new();
        let mut previous_lower = false;
        for c in text.chars() {
            let boundary = !c.is_alphanumeric() || (c.is_uppercase() && previous_lower);
            if boundary || words.is_empty() {
                words.push(String::new());
            }
            if let (true, Some(word)) = (c.is_alphanumeric(), words.last_mut()) {
                word.extend(c.to_lowercase());
            }
            previous_lower = c.is_lowercase();
        }
        let joined = words.concat();
        SECRET_WORDS.iter().any(|secret| {
            if secret.len() <= WHOLE_WORD_MAX {
                words.iter().any(|word| word == secret)
            } else {
                joined.contains(secret)
            }
        })
    })
}

fn fits(text: &str, max: usize) -> bool {
    text.len() <= max
}

fn fits_if_any(text: Option<&String>, max: usize) -> bool {
    text.is_none_or(|text| fits(text, max))
}

fn all_different<'a>(mut texts: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = HashSet::new();
    texts.all(|text| seen.insert(text))
}

fn option_is_shown_whole(option: &QuestionOption) -> bool {
    !option.value.is_empty()
        && fits(&option.value, MAX_QUESTION_TEXT_BYTES)
        && !option.label.trim().is_empty()
        && fits(&option.label, MAX_QUESTION_TEXT_BYTES)
        && fits_if_any(option.description.as_ref(), MAX_QUESTION_TEXT_BYTES)
        && fits_if_any(option.preview.as_ref(), MAX_TEXT_BYTES)
}

fn field_is_shown_whole(field: &QuestionField) -> bool {
    let input = match &field.input {
        QuestionInput::Choice { options, .. } => {
            !options.is_empty()
                && options.len() <= MAX_CHOICES
                && options.iter().all(option_is_shown_whole)
                && all_different(options.iter().map(|option| option.value.as_str()))
        }
        QuestionInput::Text { min_length, max_length, .. } => {
            min_length.zip(*max_length).is_none_or(|(min, max)| min <= max)
        }
        QuestionInput::Number { min, max, .. } => min.zip(*max).is_none_or(|(min, max)| min <= max),
    };
    input
        && !field.key.is_empty()
        && fits(&field.key, MAX_ID_BYTES)
        && !field.prompt.trim().is_empty()
        && fits(&field.prompt, MAX_QUESTION_TEXT_BYTES)
        && fits_if_any(field.title.as_ref(), MAX_QUESTION_TEXT_BYTES)
        && fits_if_any(field.initial.as_ref(), MAX_QUESTION_TEXT_BYTES)
}

/// La richiesta si puo' mostrare per intero e rispondere dalla chat? Non si taglia
/// nulla: chi risponde deve aver letto tutto. Altrimenti resta al terminale.
pub fn check_request(request: &QuestionRequest) -> bool {
    let shape = match request.ask {
        QuestionKind::Questions => !request.fields.is_empty(),
        QuestionKind::Plan => {
            request.fields.is_empty() && request.body.as_ref().is_some_and(|plan| !plan.trim().is_empty())
        }
        QuestionKind::Form => true,
    };
    shape
        && request.call.as_ref().is_none_or(|call| !call.is_empty() && fits(call, MAX_ID_BYTES / 2))
        && fits_if_any(request.source.as_ref(), MAX_QUESTION_TEXT_BYTES)
        && fits_if_any(request.body.as_ref(), MAX_TEXT_BYTES)
        && request.fields.len() <= MAX_QUESTION_FIELDS
        && request.fields.iter().all(field_is_shown_whole)
        && all_different(request.fields.iter().map(|field| field.key.as_str()))
}

/// Il testo senza caratteri di controllo (restano a capo e tabulazioni); `None` se e' vuoto.
fn clean(text: Option<String>) -> Result<Option<String>, String> {
    let Some(text) = text else { return Ok(None) };
    let text: String =
        text.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    if text.len() > MAX_ANSWER_BYTES {
        return Err(format!("La risposta è troppo lunga (massimo {MAX_ANSWER_BYTES} byte)"));
    }
    Ok((!text.trim().is_empty()).then_some(text))
}

fn name_of(field: &QuestionField) -> &str {
    field.title.as_deref().unwrap_or(&field.prompt)
}

fn has_format(text: &str, format: TextFormat) -> bool {
    match format {
        TextFormat::Email => {
            let domain_ok = |domain: &str| domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.');
            !text.contains(char::is_whitespace)
                && text
                    .split_once('@')
                    .is_some_and(|(user, domain)| !user.is_empty() && !domain.contains('@') && domain_ok(domain))
        }
        TextFormat::Uri => {
            let scheme_ok = |scheme: &str| {
                scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                    && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            };
            !text.contains(char::is_whitespace)
                && text.split_once(':').is_some_and(|(scheme, rest)| scheme_ok(scheme) && !rest.is_empty())
        }
        TextFormat::Date => {
            let parts: Vec<&str> = text.split('-').collect();
            let number = |part: &str, digits: usize| {
                (part.len() == digits && part.bytes().all(|b| b.is_ascii_digit())).then(|| part.parse::<u32>().ok())?
            };
            let [year, month, day] = parts[..] else { return false };
            match (number(year, 4), number(month, 2), number(day, 2)) {
                (Some(year), Some(month), Some(day)) => (1..=days_in(year, month)).contains(&day),
                _ => false,
            }
        }
    }
}

/// Giorni del mese; 0 per un mese che non esiste.
fn days_in(year: u32, month: u32) -> u32 {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    }
}

fn check_text(
    field: &QuestionField,
    text: &str,
    (min, max): (Option<u32>, Option<u32>),
    format: Option<TextFormat>,
) -> Result<(), String> {
    let name = name_of(field);
    let length = text.chars().count();
    if min.is_some_and(|min| length < min as usize) {
        return Err(format!("«{name}» è troppo corto (minimo {} caratteri)", min.unwrap_or_default()));
    }
    if max.is_some_and(|max| length > max as usize) {
        return Err(format!("«{name}» è troppo lungo (massimo {} caratteri)", max.unwrap_or_default()));
    }
    match format.filter(|format| !has_format(text, *format)) {
        None => Ok(()),
        Some(TextFormat::Email) => Err(format!("«{name}» non è un indirizzo email valido")),
        Some(TextFormat::Uri) => Err(format!("«{name}» non è un indirizzo valido")),
        Some(TextFormat::Date) => Err(format!("«{name}» non è una data valida (AAAA-MM-GG)")),
    }
}

fn check_number(
    field: &QuestionField,
    text: &str,
    integer: bool,
    (min, max): (Option<i64>, Option<i64>),
) -> Result<(), String> {
    let name = name_of(field);
    let value = if integer { text.parse::<i64>().ok().map(|n| n as f64) } else { text.parse::<f64>().ok() };
    let Some(value) = value.filter(|value| value.is_finite()) else {
        let what = if integer { "un numero intero" } else { "un numero" };
        return Err(format!("«{name}» deve essere {what}"));
    };
    if let Some(min) = min.filter(|min| value < *min as f64) {
        return Err(format!("«{name}» deve essere almeno {min}"));
    }
    if let Some(max) = max.filter(|max| value > *max as f64) {
        return Err(format!("«{name}» deve essere al massimo {max}"));
    }
    Ok(())
}

/// La risposta di `field` ripulita e controllata; `None` se e' stata lasciata vuota.
fn check_answer(field: &QuestionField, answer: QuestionAnswer) -> Result<Option<QuestionAnswer>, String> {
    let name = name_of(field);
    let mut text = clean(answer.text)?;
    let mut selected = Vec::new();
    match &field.input {
        QuestionInput::Choice { options, multiple, free_text } => {
            if answer.selected.iter().any(|value| !options.iter().any(|option| option.value == *value)) {
                return Err(format!("Risposta non prevista per «{name}»"));
            }
            // Nell'ordine delle opzioni e senza ripetizioni.
            selected =
                options.iter().map(|option| &option.value).filter(|v| answer.selected.contains(v)).cloned().collect();
            text = text.map(|text| text.trim().to_string());
            if text.is_some() && !free_text {
                return Err(format!("«{name}» non accetta testo libero"));
            }
            if !multiple && selected.len() + usize::from(text.is_some()) > 1 {
                return Err(format!("«{name}» accetta una sola risposta"));
            }
        }
        _ if !answer.selected.is_empty() => return Err(format!("Risposta non prevista per «{name}»")),
        QuestionInput::Text { min_length, max_length, format } => {
            if let Some(text) = &text {
                check_text(field, text, (*min_length, *max_length), *format)?;
            }
        }
        QuestionInput::Number { integer, min, max } => {
            text = text.map(|text| text.trim().to_string());
            if let Some(text) = &text {
                check_number(field, text, *integer, (*min, *max))?;
            }
        }
    }
    if selected.is_empty() && text.is_none() {
        return Ok(None);
    }
    Ok(Some(QuestionAnswer { key: answer.key, selected, text }))
}

fn check_answers(request: &QuestionRequest, mut given: Vec<QuestionAnswer>) -> Result<QuestionReply, String> {
    let known = given.iter().all(|answer| request.fields.iter().any(|field| field.key == answer.key));
    if !known || !all_different(given.iter().map(|answer| answer.key.as_str())) {
        return Err("La risposta non corrisponde alla richiesta".to_string());
    }
    let mut answers = Vec::new();
    for field in &request.fields {
        let at = given.iter().position(|answer| answer.key == field.key);
        let answer = at.map(|at| check_answer(field, given.swap_remove(at))).transpose()?.flatten();
        // Alle domande si risponde sempre a tutte.
        if answer.is_none() && (field.required || request.ask == QuestionKind::Questions) {
            return Err(format!("Manca la risposta a «{}»", name_of(field)));
        }
        answers.extend(answer);
    }
    Ok(QuestionReply::Answer { answers })
}

/// La risposta ripulita, se `request` la ammette. Vale anche per un frontend che
/// sbaglia: qui si decide cosa arriva all'agente.
pub fn validate_reply(request: &QuestionRequest, reply: QuestionReply) -> Result<QuestionReply, String> {
    let checked = match (request.ask, reply) {
        (_, QuestionReply::Answer { answers }) => check_answers(request, answers)?,
        (QuestionKind::Plan, QuestionReply::Decline { note }) => QuestionReply::Decline { note: clean(note)? },
        (QuestionKind::Form, QuestionReply::Decline { .. }) => QuestionReply::Decline { note: None },
        (QuestionKind::Form, QuestionReply::Cancel) => QuestionReply::Cancel,
        _ => return Err("Risposta non prevista da questa richiesta".to_string()),
    };
    // La risposta viaggia su una riga del canale, che ha un tetto.
    if serde_json::to_string(&checked).map_or(usize::MAX, |line| line.len()) > MAX_REPLY_BYTES {
        return Err("La risposta è troppo lunga".to_string());
    }
    Ok(checked)
}

impl QuestionState {
    /// Lo stato di una richiesta con la risposta data, senza i valori dei campi segreti.
    pub fn answered(request: &QuestionRequest, reply: &QuestionReply) -> Self {
        Self::Answered { reply: without_secrets(request, reply) }
    }
}

/// La risposta come resta nella conversazione: i campi segreti senza il loro valore.
pub fn without_secrets(request: &QuestionRequest, reply: &QuestionReply) -> QuestionReply {
    let mut kept = reply.clone();
    if let QuestionReply::Answer { answers } = &mut kept {
        let secret = |key: &str| request.fields.iter().any(|field| field.secret && field.key == key);
        for answer in answers.iter_mut().filter(|answer| secret(&answer.key)) {
            answer.text = None;
            answer.selected.clear();
        }
    }
    kept
}
