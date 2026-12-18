//! Normalizzazione degli elementi: applica i limiti di `limits` a ogni campo
//! che puo' essere grande, tagliando sempre su un confine di carattere.

use super::limits::{
    MAX_CHOICES, MAX_DIFFS_PER_TOOL, MAX_DIFF_BYTES, MAX_ID_BYTES, MAX_QUESTION_FIELDS, MAX_RESOURCES, MAX_TEXT_BYTES,
    MAX_TODO_ITEMS,
};
use super::model::{ChatItem, FileDiff, TodoEntry};
use super::question::{QuestionInput, QuestionRequest};

/// Taglia `text` a `max` byte su un confine di carattere. `true` se ha tagliato.
pub fn cut(text: &mut String, max: usize) -> bool {
    if text.len() <= max {
        return false;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    true
}

/// L'id e' ammesso: non vuoto e non piu' lungo di `MAX_ID_BYTES`.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_BYTES
}

fn cut_text(text: &mut String) -> bool {
    cut(text, MAX_TEXT_BYTES)
}

/// Il testo e le risorse di un permesso si mostrano per intero? Quello che la card taglierebbe
/// non si puo' concedere dalla chat: chi risponde deve aver letto tutto.
pub fn permission_is_shown_whole(summary: &str, resources: &[String]) -> bool {
    summary.len() <= MAX_TEXT_BYTES
        && resources.len() <= MAX_RESOURCES
        && resources.iter().all(|resource| resource.len() <= MAX_TEXT_BYTES)
}

fn cut_all(texts: &mut [String]) {
    for text in texts {
        cut_text(text);
    }
}

/// Tiene al massimo `max` voci; `true` se ne ha scartate.
fn cap<T>(list: &mut Vec<T>, max: usize) -> bool {
    let over = list.len() > max;
    list.truncate(max);
    over
}

fn normalize_diff(diff: &mut FileDiff) {
    cut_text(&mut diff.path);
    diff.truncated |= cut(&mut diff.patch, MAX_DIFF_BYTES);
}

fn normalize_todo(entry: &mut TodoEntry) {
    cut_text(&mut entry.text);
}

/// Una domanda a cui si risponde dalla chat e' gia' entro limiti piu' stretti
/// (`question_rules::check_request`): qui si taglia quella letta da una sorgente.
fn normalize_request(request: &mut QuestionRequest) {
    if let Some(body) = &mut request.body {
        cut_text(body);
    }
    cap(&mut request.fields, MAX_QUESTION_FIELDS);
    for field in &mut request.fields {
        cut_text(&mut field.prompt);
        if let QuestionInput::Choice { options, .. } = &mut field.input {
            cap(options, MAX_CHOICES);
            options.iter_mut().for_each(|option| {
                cut_text(&mut option.label);
            });
        }
    }
}

/// L'elemento con tutti i campi entro i limiti e i flag `truncated` coerenti.
pub fn normalize(mut item: ChatItem) -> ChatItem {
    match &mut item {
        ChatItem::User { text, truncated, .. }
        | ChatItem::Assistant { text, truncated, .. }
        | ChatItem::Reasoning { text, truncated, .. } => *truncated |= cut_text(text),
        ChatItem::Tool { name, title, input, output, diffs, truncated, .. } => {
            cut_text(name);
            if let Some(title) = title {
                cut_text(title);
            }
            *truncated |= cut_text(input);
            if let Some(output) = output {
                *truncated |= cut_text(output);
            }
            *truncated |= cap(diffs, MAX_DIFFS_PER_TOOL);
            diffs.iter_mut().for_each(normalize_diff);
        }
        ChatItem::Permission { tool, summary, resources, .. } => {
            cut_text(tool);
            cut_text(summary);
            cap(resources, MAX_RESOURCES);
            cut_all(resources);
        }
        ChatItem::Question { request, .. } => normalize_request(request),
        ChatItem::Todo { items, .. } => {
            cap(items, MAX_TODO_ITEMS);
            items.iter_mut().for_each(normalize_todo);
        }
        ChatItem::Notice { text, .. } => {
            cut_text(text);
        }
        ChatItem::TurnEnd { .. } => {}
    }
    item
}
