//! Le righe di una specifica in Markdown (puro): quali sono titoli di sezione, dove comincia
//! un testo nuovo, e cosa dice ognuna. Blocchi di codice e tabelle non dicono nulla.

/// Le sezioni che dicono lo scopo di un task.
const GOALS: [&str; 4] = ["goal", "goals", "obiettivo", "obiettivi"];
/// Le altre sezioni di una specifica del Task Intake, anche in italiano.
const OTHER_SECTIONS: [&str; 10] = [
    "context",
    "constraints",
    "done when",
    "verify",
    "e2e scenarios",
    "contesto",
    "vincoli",
    "fatto quando",
    "verifica",
    "scenari e2e",
];
/// Cio' che separa il nome di una sezione dal suo testo, sulla stessa riga.
const SEPARATORS: [&str; 4] = [":", " — ", " – ", " - "];
const BOLD_MARKS: [&str; 2] = ["**", "__"];
const HEADING_DEPTH_MAX: usize = 6;
/// Segni uguali che aprono un blocco di codice, o che sottolineano un titolo.
const RUN_MIN: usize = 3;
/// Cifre del numero di un elenco.
const ITEM_DIGITS_MAX: usize = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Line<'a> {
    /// Quanti `#` ha, se e' un titolo.
    pub heading: Option<usize>,
    /// Il nome di una sezione, coi suoi segni.
    label: Option<&'a str>,
    /// Cio' che la riga dice, senza il nome della sezione.
    pub text: &'a str,
    /// Non continua la riga di prima.
    pub opens: bool,
}

impl<'a> Line<'a> {
    /// Una riga senza testo: separa quello di prima da quello di dopo.
    const BREAK: Self = Self { heading: None, label: None, text: "", opens: true };

    fn heading(depth: usize, body: &'a str) -> Self {
        let (label, text) = known_section(body).unwrap_or((body, ""));
        Self { heading: Some(depth), label: Some(label), text, opens: true }
    }

    fn plain(line: &'a str) -> Self {
        let item = without_item_mark(line);
        match known_section(item).or_else(|| bold_label(item)) {
            Some((label, text)) => Self { label: Some(label), text, opens: true, heading: None },
            None => Self { text: item, opens: item.len() < line.len(), ..Self::default() },
        }
    }

    pub fn is_goal(&self) -> bool {
        self.label.is_some_and(|label| names_one_of(label, &GOALS))
    }

    /// Comincia una sezione che si riconosce dal nome.
    pub fn is_known_section(&self) -> bool {
        self.is_goal() || self.label.is_some_and(|label| names_one_of(label, &OTHER_SECTIONS))
    }
}

/// Le righe di `text` che dicono qualcosa, e i vuoti che le separano.
pub fn outline(text: &str) -> Vec<Line<'_>> {
    let mut lines = vec![Line::BREAK];
    let mut fence: Option<&str> = None;
    let mut rest = text.lines().map(|line| line.trim().trim_start_matches(['>', ' '])).peekable();
    while let Some(line) = rest.next() {
        if let Some(open) = fence {
            if closes_fence(line, open) {
                fence = None;
            }
            continue;
        }
        fence = opened_fence(without_item_mark(line));
        if fence.is_some() || line.is_empty() || line.starts_with('|') {
            lines.push(Line::BREAK);
        } else if let Some((depth, body)) = hash_heading(line) {
            lines.extend([Line::heading(depth, body), Line::BREAK]);
        } else if lines.last() == Some(&Line::BREAK) && rest.next_if(|next| is_underline(next)).is_some() {
            lines.extend([Line::heading(1, line), Line::BREAK]);
        } else {
            lines.push(Line::plain(line));
        }
    }
    lines
}

/// I segni che aprono un blocco di codice; chiusi sulla stessa riga sono codice in linea.
fn opened_fence(line: &str) -> Option<&str> {
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = line.trim_start_matches(mark);
    let open = &line[..line.len() - rest.len()];
    (open.len() >= RUN_MIN && !rest.contains(mark)).then_some(open)
}

fn closes_fence(line: &str, open: &str) -> bool {
    line.strip_prefix(open).is_some_and(|rest| rest.chars().all(|c| open.starts_with(c)))
}

fn is_underline(line: &str) -> bool {
    line.len() >= RUN_MIN && ["=", "-"].iter().any(|mark| line.trim_start_matches(mark).is_empty())
}

/// `## Titolo`: quanti `#`, e il titolo.
fn hash_heading(line: &str) -> Option<(usize, &str)> {
    let body = line.trim_start_matches('#');
    let depth = line.len() - body.len();
    let is_heading = (1..=HEADING_DEPTH_MAX).contains(&depth) && (body.is_empty() || body.starts_with(' '));
    is_heading.then(|| (depth, without_item_mark(body.trim())))
}

/// Toglie il segno di una voce di elenco, e la sua casella.
fn without_item_mark(line: &str) -> &str {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let numbered = || {
        let rest = line.get(digits..).filter(|_| (1..=ITEM_DIGITS_MAX).contains(&digits))?;
        rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))
    };
    let Some(item) = ["- ", "* ", "+ ", "• "].iter().find_map(|mark| line.strip_prefix(mark)).or_else(numbered)
    else {
        return line;
    };
    let item = item.trim_start();
    ["[ ] ", "[x] ", "[X] "].iter().find_map(|mark| item.strip_prefix(mark)).unwrap_or(item).trim_start()
}

/// Il nome di una sezione e il testo che la segue, se `line` comincia con una di quelle note.
fn known_section(line: &str) -> Option<(&str, &str)> {
    let is_known = |name: &str| names_one_of(name, &GOALS) || names_one_of(name, &OTHER_SECTIONS);
    if is_known(line) {
        return Some((line, ""));
    }
    let split = SEPARATORS.iter().filter_map(|separator| line.split_once(separator));
    let (name, text) = split.into_iter().find(|(name, _)| is_known(name))?;
    // In `**Goal:** testo` il grassetto si chiude dopo il separatore.
    Some((name, text.trim_start_matches(['*', '_']).trim()))
}

/// Un nome in grassetto che fa da titolo: `**Nome**`, `**Nome**: testo`, `**Nome:** testo`.
fn bold_label(line: &str) -> Option<(&str, &str)> {
    let (name, after) =
        BOLD_MARKS.iter().find_map(|mark| line.strip_prefix(mark).and_then(|rest| rest.split_once(mark)))?;
    let after = after.trim();
    if name.ends_with(':') {
        return Some((name, after));
    }
    if after.is_empty() {
        // Una frase tutta in grassetto e' testo.
        return (!name.ends_with(['.', '!', '?', '…'])).then_some((name, ""));
    }
    after.strip_prefix(':').map(|text| (name, text.trim()))
}

/// `name`, senza i segni e le emoji che ha attorno, e' uno di `names`.
fn names_one_of(name: &str, names: &[&str]) -> bool {
    let name = name.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    names.contains(&name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cio' che dicono le righe, coi vuoti.
    fn texts(text: &str) -> Vec<&str> {
        outline(text).iter().skip(1).map(|line| line.text).collect()
    }

    #[test]
    fn the_goal_is_recognized_in_every_form() {
        for (line, text) in [
            ("## Goal", ""),
            ("# 🎯 Goal", ""),
            ("### 1. Obiettivo ###", ""),
            ("## **Goal**: esporta", "esporta"),
            ("**Goal**", ""),
            ("**Goal**: esporta", "esporta"),
            ("**Goal:** esporta", "esporta"),
            ("__Obiettivo__ — esporta", "esporta"),
            ("- **Goal**: **subito** esporta", "**subito** esporta"),
            ("* GOAL: esporta", "esporta"),
            ("1) Obiettivo: esporta", "esporta"),
            ("> Goal", ""),
        ] {
            let found = outline(line)[1];
            assert!(found.is_goal() && found.is_known_section(), "{line}");
            assert_eq!(found.text, text, "{line}");
        }
        for line in ["## Goalkeeper", "Goal keeper: para", "Il goal: esporta", "## Goal keeper"] {
            assert!(!outline(line)[1].is_goal(), "{line}");
        }
    }

    #[test]
    fn section_names_are_not_text() {
        for line in ["## Dettagli", "**Dettagli**", "**Dettagli:**", "Context", "- **Vincoli**", "Dettagli\n===\n"] {
            assert!(texts(line).iter().all(|text| text.is_empty()), "{line}");
        }
        assert_eq!(texts("**Dettagli**: testo"), ["testo"]);
        assert_eq!(texts("**Aggiungi** un filtro"), ["**Aggiungi** un filtro"]);
        assert_eq!(texts("**Aggiungi un filtro.**"), ["**Aggiungi un filtro.**"]);
    }

    #[test]
    fn code_and_tables_say_nothing() {
        assert_eq!(texts("uno\n```sh\nrm -rf\n~~~\n```\ndue"), ["uno", "", "due"]);
        assert_eq!(texts("- ~~~~\n~~~\ncodice\n~~~~\nfine"), ["", "fine"]);
        assert_eq!(texts("```\nmai chiuso\n## Goal"), [""]);
        assert_eq!(texts("| a | b |\n|---|---|"), ["", ""]);
        assert_eq!(texts("```in linea``` e testo"), ["```in linea``` e testo"]);
    }

    #[test]
    fn items_open_a_new_text_and_wrapped_lines_go_on() {
        let opens = |text: &str| outline(text).iter().skip(1).map(|line| line.opens).collect::<Vec<_>>();
        assert_eq!(opens("uno\ncontinua\n- [ ] due\n  continua\n12. tre"), [false, false, true, false, true]);
        assert_eq!(texts("- [x] due\n+ tre\n2026. anno"), ["due", "tre", "2026. anno"]);
    }
}
