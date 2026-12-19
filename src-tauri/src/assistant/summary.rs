//! La sintesi di una specifica (puro): una o due frasi su cosa fara' il task, ricavate con
//! regole fisse. La specifica l'ha scritta un agente: la sintesi e' solo testo da leggere.

use super::outline::{outline, Line};
use crate::validate::{clip_chars, visible_text};

/// Caratteri di una sintesi.
pub const SUMMARY_MAX: usize = 200;
const SENTENCES_MAX: usize = 2;
const STOPS: [char; 4] = ['.', '!', '?', '…'];
/// Cio' che puo' chiudersi dopo il punto di una frase.
const CLOSERS: [char; 8] = ['"', '\'', '»', '”', ')', ']', '*', '_'];
/// Parole che finiscono con un punto senza chiudere la frase.
const ABBREVIATIONS: [&str; 8] = ["es.", "ecc.", "cfr.", "pag.", "art.", "e.g.", "i.e.", "vs."];

/// Lo scopo del task, se la specifica ha la sua sezione; se no il primo testo utile. `None`: non
/// c'e' nulla da dire.
pub fn summary(spec: &str) -> Option<String> {
    let spec = visible_text(spec);
    let lines = outline(&spec);
    let text = goal(&lines).and_then(first_text).or_else(|| first_text(&lines))?;
    shortened(&text)
}

/// Le righe della sezione con lo scopo.
fn goal<'l, 'a>(lines: &'l [Line<'a>]) -> Option<&'l [Line<'a>]> {
    let start = lines.iter().position(Line::is_goal)?;
    let depth = lines[start].heading.unwrap_or(usize::MAX);
    let ends = |line: &Line| line.is_known_section() || line.heading.is_some_and(|other| other <= depth);
    let after = &lines[start + 1..];
    let len = after.iter().position(ends).unwrap_or(after.len());
    Some(&lines[start..=start + len])
}

/// Il primo paragrafo, o la prima voce di un elenco, che dice qualcosa da solo.
fn first_text(lines: &[Line]) -> Option<String> {
    let mut text = String::new();
    for line in lines {
        if line.opens {
            if says_something(&text) {
                return Some(text);
            }
            text.clear();
        }
        for word in line.text.split_whitespace() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(word);
        }
    }
    says_something(&text).then_some(text)
}

/// Ha almeno una parola fuori da codice e percorsi, e non introduce solo cio' che segue.
fn says_something(text: &str) -> bool {
    let is_word = |word: &str| word.contains(char::is_alphabetic) && !word.contains(['/', '\\']);
    let introduces = text.trim_end_matches(CLOSERS).ends_with(':');
    !introduces && text.split('`').step_by(2).any(|prose| prose.split_whitespace().any(is_word))
}

/// Al piu' due frasi intere; se nemmeno la prima ci sta, si taglia fra due parole.
fn shortened(text: &str) -> Option<String> {
    let room = clip_chars(text, SUMMARY_MAX).len();
    if let Some(end) = sentence_ends(text).take_while(|end| *end <= room).take(SENTENCES_MAX).last() {
        if end == text.len() || !has_open_code(&text[..end]) {
            return Some(text[..end].to_string());
        }
    }
    // Un posto resta ai puntini.
    let mut head = clip_chars(text, SUMMARY_MAX - 1);
    head.truncate(head.rfind(' ')?);
    if has_open_code(&head) {
        head.truncate(head.rfind('`')?);
    }
    let head = head.trim_end_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '`' | ')'));
    says_something(head).then(|| format!("{head}…"))
}

/// Dove finiscono le frasi di `text`, che ha uno spazio solo fra due parole.
fn sentence_ends(text: &str) -> impl Iterator<Item = usize> + '_ {
    let ends = |at: &usize| {
        let word = text[..*at].rsplit(' ').next().unwrap_or_default().trim_end_matches(CLOSERS);
        let goes_on = text[at + 1..].starts_with(char::is_lowercase);
        let word = word.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        word.ends_with(STOPS) && !goes_on && !ABBREVIATIONS.contains(&word.as_str())
    };
    text.match_indices(' ').map(|(at, _)| at).filter(ends).chain(std::iter::once(text.len()))
}

/// Finisce dentro del codice in linea.
fn has_open_code(text: &str) -> bool {
    text.matches('`').count() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(spec: &str) -> String {
        summary(spec).unwrap_or_default()
    }

    #[test]
    fn the_goal_is_told_in_every_form() {
        for spec in [
            "## Goal\nEsporta i dati.\n\n## Context\nAltro.",
            "# Titolo del task\n\nPremessa.\n\n## Obiettivo\n\nEsporta\ni dati.\n\n## Contesto\nAltro.",
            "**Goal**: Esporta i dati.\n**Context**: Altro.",
            "**Goal:** Esporta i dati.\n\nAltro.",
            "**Goal**:\nEsporta i dati.\n**Context**:\nAltro.",
            "- **Goal**: Esporta i dati.\n- **Context**: Altro.",
            "- **Context**: Altro.\n- **Goal**: Esporta\n  i dati.\n- **Verify**: `npm test`",
            "Goal: Esporta i dati.\nContext: Altro.",
            "## Goal\n\n```sh\nnpm run export\n```\n- Esporta i dati.\n- Altro.",
            "Obiettivo\n=========\nEsporta i dati.",
            "## Goal\r\n### Dettaglio\r\nEsporta i dati.\r\n",
            "## Goal\nIn breve:\n\n1. Esporta i dati.\n2. Altro.",
        ] {
            assert_eq!(told(spec), "Esporta i dati.", "{spec}");
        }
    }

    #[test]
    fn without_a_goal_the_first_useful_text_is_told() {
        for spec in [
            "Esporta i dati.",
            "# Esportazione\n\nEsporta i dati.\n\nAltro.",
            "**Contesto**: Esporta i dati.\n**Vincoli**: altro",
            "## Goal\n\n## Contesto\nEsporta i dati.",
            "## Goal\n`cargo test --all`\n## Verify\nEsporta i dati.",
            "```\ncodice\n```\n| a | b |\n|---|---|\n---\nsrc/lib/export.ts\n\nEsporta i dati.",
            "Esporta i dati.\n```\ncodice\n```",
        ] {
            assert_eq!(told(spec), "Esporta i dati.", "{spec}");
        }
    }

    #[test]
    fn nothing_useful_is_no_summary() {
        for spec in ["", "  \n\n", "```\ncodice\n```", "```\nmai chiuso", "`npm test`", "## Goal", "# Uno\n## Due\n---"]
        {
            assert_eq!(summary(spec), None, "{spec:?}");
        }
        assert_eq!(summary(&"a".repeat(SUMMARY_MAX + 1)), None);
    }

    #[test]
    fn at_most_two_whole_sentences_are_told() {
        assert_eq!(told("Uno. Due! Tre?"), "Uno. Due!");
        assert_eq!(
            told("Aggiungi un filtro, es. Data o ecc. Poi basta. Fine."),
            "Aggiungi un filtro, es. Data o ecc. Poi basta. Fine."
        );
        assert_eq!(
            told("Usa la versione 1.2 di foo.rs. ora. (Subito.) Poi altro."),
            "Usa la versione 1.2 di foo.rs. ora. (Subito.)"
        );
        let long = format!("Breve. Poi {}fine.", "parola ".repeat(40));
        assert_eq!(told(&long), "Breve.");
    }

    #[test]
    fn a_long_sentence_is_cut_between_words_and_never_inside_code() {
        let cut = told(&"perché, ".repeat(60));
        assert!(cut.chars().count() <= SUMMARY_MAX && cut.ends_with("perché…"), "{cut}");
        let code = format!("{}`npm run {}`", "parola ".repeat(20), "build ".repeat(40));
        assert!(told(&code).ends_with("parola…"), "{}", told(&code));
        assert_eq!(told("Scrivi ` come separatore."), "Scrivi ` come separatore.");
    }

    #[test]
    fn nothing_hidden_reaches_the_summary() {
        assert_eq!(told("## Go\u{200B}al\nEs\u{202E}porta\u{FEFF} i\tdati\u{1b}."), "Esporta i dati.");
        assert_eq!(summary("\u{200B}\u{E0041}"), None);
    }
}
