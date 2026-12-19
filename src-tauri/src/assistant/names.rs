//! Da come l'utente chiama un progetto o una sessione a quello vero (puro). Il confronto
//! tollera maiuscole, accenti, trattini e piccoli errori; nel dubbio non sceglie: chi
//! chiama chiede all'utente.

/// Somiglianza minima fra due parole perche' possano essere la stessa.
const SIMILAR_MIN: f64 = 0.75;
/// Sotto questa lunghezza una lettera diversa e' un'altra parola.
const SIMILAR_WORD_MIN: usize = 4;
/// Nomi suggeriti per una frase sentita.
const HEARD_MAX: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found<T> {
    /// E' questo, senza dubbi.
    Sure(T),
    /// Potrebbe essere uno di questi (anche uno solo, che somiglia e basta).
    Unsure(Vec<T>),
    Nothing,
}

/// Cio' che ha un id e un nome.
pub trait Named {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
}

/// Cerca `asked` fra `items`: un id esatto, il nome, le sue parole, infine le parole simili.
pub fn find<'a, T: Named>(asked: &str, items: &'a [T]) -> Found<&'a T> {
    if let Some(item) = items.iter().find(|item| item.id() == asked.trim()) {
        return Found::Sure(item);
    }
    let wanted = words(asked);
    if wanted.is_empty() {
        return Found::Nothing;
    }
    let matching = |test: &dyn Fn(&[String]) -> bool| -> Vec<&'a T> {
        items.iter().filter(|item| test(&words(item.name()))).collect()
    };
    for certain in [
        matching(&|name| name.concat() == wanted.concat()),
        matching(&|name| wanted.iter().all(|word| name.contains(word))),
    ] {
        match certain.as_slice() {
            [] => {}
            [only] => return Found::Sure(only),
            _ => return Found::Unsure(certain),
        }
    }
    let similar = matching(&|name| {
        let close = |word: &String| name.iter().any(|other| similar(word, other));
        // Chi parla puo' aggiungere una parola ("il progetto Panchina") o sbagliarne una.
        let named = !name.is_empty() && name.iter().all(|word| wanted.contains(word));
        named || wanted.iter().all(close) || similar(&wanted.concat(), &name.concat())
    });
    if similar.is_empty() {
        Found::Nothing
    } else {
        Found::Unsure(similar)
    }
}

/// Parole sentite che somigliano al nome di un progetto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub words: String,
    pub name: String,
}

/// I nomi di `items` che si riconoscono in una frase trascritta. Sono suggerimenti: anche una
/// frase comune puo' somigliare a un nome, quindi il testo non si cambia mai.
pub fn heard<T: Named>(text: &str, items: &[T]) -> Vec<Heard> {
    let said = words(text);
    let best_match = |item: &T| -> Option<(f64, Heard)> {
        let name = words(item.name());
        let joined = name.concat();
        // Una trascrizione unisce o divide le parole: si provano anche una in piu' e una in meno.
        let sizes = name.len().saturating_sub(1).max(1)..=name.len() + 1;
        let windows = sizes.flat_map(|size| said.windows(size));
        let scored = windows.map(|window| (similarity(&window.concat(), &joined), window));
        let (score, window) = scored.max_by(|a, b| a.0.total_cmp(&b.0))?;
        (score >= SIMILAR_MIN).then(|| (score, Heard { words: window.join(" "), name: item.name().to_string() }))
    };
    let mut found: Vec<(f64, Heard)> = items.iter().filter_map(best_match).collect();
    // A pari somiglianza vince il nome piu' lungo: "Panchina Web" contiene anche "Panchina".
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.name.len().cmp(&a.1.name.len())));
    found.into_iter().take(HEARD_MAX).map(|(_, heard)| heard).collect()
}

/// Le parole di un nome, minuscole e senza accenti; simboli ed emoji separano.
fn words(text: &str) -> Vec<String> {
    let folded: String = text.to_lowercase().chars().map(without_accent).collect();
    folded.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_string).collect()
}

fn without_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        other => other,
    }
}

fn similar(a: &str, b: &str) -> bool {
    similarity(a, b) >= SIMILAR_MIN
}

/// Da 0 a 1, dove 1 e' la stessa parola.
fn similarity(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if a.len().min(b.len()) < SIMILAR_WORD_MIN {
        return if a == b { 1.0 } else { 0.0 };
    }
    1.0 - distance(&a, &b) as f64 / longest as f64
}

/// Distanza di Levenshtein.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, from) in a.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, to) in b.iter().enumerate() {
            let replaced = diagonal + usize::from(from != to);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Item(&'static str, &'static str);

    impl Named for Item {
        fn id(&self) -> &str {
            self.0
        }

        fn name(&self) -> &str {
            self.1
        }
    }

    const ITEMS: [Item; 6] = [
        Item("w1", "Panchina"),
        Item("w2", "Panchina Web"),
        Item("w3", "cli-companion"),
        Item("w4", "SME Città"),
        Item("w5", "Gestione API"),
        Item("w6", "Gestione Web"),
    ];

    fn ids(asked: &str) -> (bool, Vec<&'static str>) {
        match find(asked, &ITEMS) {
            Found::Sure(item) => (true, vec![item.0]),
            Found::Unsure(items) => (false, items.iter().map(|item| item.0).collect()),
            Found::Nothing => (false, Vec::new()),
        }
    }

    #[test]
    fn the_same_name_written_or_heard_differently_is_certain() {
        for (asked, id) in [
            ("Panchina", "w1"),
            ("  PANCHINA! ", "w1"),
            ("panchina web", "w2"),
            ("Panchina-Web", "w2"),
            ("cli companion", "w3"),
            ("clicompanion", "w3"),
            ("sme citta", "w4"),
            ("citta", "w4"),
            ("w5", "w5"),
        ] {
            assert_eq!(ids(asked), (true, vec![id]), "{asked}");
        }
    }

    #[test]
    fn more_candidates_are_never_resolved() {
        assert_eq!(ids("gestione"), (false, vec!["w5", "w6"]));
        assert_eq!(ids("web"), (false, vec!["w2", "w6"]));
        let twins = [Item("a", "Login"), Item("b", "login")];
        assert_eq!(find("login", &twins), Found::Unsure(vec![&twins[0], &twins[1]]));
    }

    #[test]
    fn a_resemblance_is_only_a_suggestion() {
        assert_eq!(ids("panchino"), (false, vec!["w1", "w2"]));
        assert_eq!(ids("cli compagnon"), (false, vec!["w3"]));
        // Una parola in piu' puo' voler dire un altro progetto.
        assert_eq!(ids("Panchina mobile"), (false, vec!["w1"]));
    }

    #[test]
    fn nothing_resembles_an_unknown_or_empty_name() {
        for asked in ["", "  ", "!!!", "zelo", "w", "sm"] {
            assert_eq!(ids(asked), (false, vec![]), "{asked:?}");
        }
    }

    #[test]
    fn a_misheard_name_is_suggested_with_the_words_that_resemble_it() {
        let of = |text: &str| -> Vec<(String, String)> {
            heard(text, &ITEMS).into_iter().map(|h| (h.words, h.name)).collect()
        };
        let pair = |words: &str, name: &str| (words.to_string(), name.to_string());
        assert!(of("Apri il progetto panca china, per favore.").contains(&pair("panca china", "Panchina")));
        assert_eq!(of("Scrivi a cliccompanion"), [pair("cliccompanion", "cli-companion")]);
        assert_eq!(of("Vai su esseemme citta")[..], [] as [(String, String); 0]);
        assert!(of("Cosa mi sta aspettando?").is_empty() && of("").is_empty());
        // Il piu' simile viene prima.
        assert_eq!(of("apri panchina web")[0].1, "Panchina Web");
    }

    #[test]
    fn the_distance_counts_single_edits() {
        let of = |a: &str, b: &str| distance(&a.chars().collect::<Vec<_>>(), &b.chars().collect::<Vec<_>>());
        assert_eq!((of("", "abc"), of("abc", "abc"), of("kitten", "sitting")), (3, 0, 3));
    }
}
