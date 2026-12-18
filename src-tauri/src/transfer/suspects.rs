//! Possibili segreti nei testi scritti dall'utente: regole, avvii, comandi, compiti dei Bot, skill.
//! Si dice dove e perche', mai il contenuto. Non riconosce tutto: l'interfaccia lo avverte.

use super::config::Config;
use crate::workspaces::Workspace;
use serde::Serialize;
use ts_rs::TS;

/// Un testo da ricontrollare prima di salvare l'export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferSuspect")]
pub struct Suspect {
    /// Dove sta il testo, per esempio "Sito › avvio “Dev”".
    pub place: String,
    pub reason: &'static str,
}

/// Inizio dei token piu' comuni e lunghezza minima di cio' che segue.
const TOKEN_PREFIXES: [(&str, usize); 16] = [
    ("ghp_", 16),
    ("gho_", 16),
    ("ghu_", 16),
    ("ghs_", 16),
    ("ghr_", 16),
    ("github_pat_", 16),
    ("glpat-", 12),
    ("sk-", 20),
    ("sk_live_", 12),
    ("rk_live_", 12),
    ("xoxb-", 12),
    ("xoxp-", 12),
    ("AKIA", 16),
    ("AIza", 30),
    ("npm_", 30),
    ("hf_", 30),
];
/// Parole che danno il nome a un segreto: `DB_PASSWORD=...`, `--token ...`.
const SECRET_NAMES: [&str; 8] = ["password", "passwd", "pwd", "secret", "token", "apikey", "api_key", "api-key"];
/// Un valore piu' corto e' quasi sempre un segnaposto.
const MIN_SECRET_CHARS: usize = 6;
/// Il token di un bot di Telegram: numero, `:`, 35 caratteri.
const TELEGRAM_ID_DIGITS: std::ops::RangeInclusive<usize> = 6..=12;
const TELEGRAM_SECRET_CHARS: usize = 35;

const TOKEN: &str = "sembra contenere un token";
const PASSWORD: &str = "sembra contenere una password o una chiave";
const PRIVATE_KEY: &str = "sembra contenere una chiave privata";
const URL_CREDENTIALS: &str = "contiene un indirizzo con credenziali";

/// Perche' `text` sembra contenere un segreto, se lo sembra.
pub(super) fn looks_secret(text: &str) -> Option<&'static str> {
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY") {
        return Some(PRIVATE_KEY);
    }
    let separator = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '<' | '>');
    let words: Vec<&str> = text.split(separator).filter(|w| !w.is_empty()).collect();
    if words.iter().any(|word| has_token(word)) {
        return Some(TOKEN);
    }
    if words.iter().any(|word| has_url_credentials(word)) {
        return Some(URL_CREDENTIALS);
    }
    let named = |index: usize, word: &&str| has_named_secret(word, words.get(index + 1).copied());
    words.iter().enumerate().any(|(index, word)| named(index, word)).then_some(PASSWORD)
}

fn has_token(word: &str) -> bool {
    let token_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    let known = word.split(|c: char| !token_char(c)).any(|part| {
        let after = |prefix: &str| part.find(prefix).map(|at| part[at + prefix.len()..].len());
        TOKEN_PREFIXES.iter().any(|(prefix, min)| after(prefix).is_some_and(|len| len >= *min))
    });
    known || is_telegram_token(word)
}

fn is_telegram_token(word: &str) -> bool {
    let secret_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    word.match_indices(':').any(|(at, _)| {
        let digits = word[..at].chars().rev().take_while(char::is_ascii_digit).count();
        let secret = word[at + 1..].chars().take_while(|c| secret_char(*c)).count();
        TELEGRAM_ID_DIGITS.contains(&digits) && secret == TELEGRAM_SECRET_CHARS
    })
}

/// `schema://utente:password@host`; con una variabile al posto della password non c'e' segreto.
fn has_url_credentials(word: &str) -> bool {
    let Some((_, rest)) = word.split_once("://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let Some((userinfo, _)) = authority.rsplit_once('@') else { return false };
    userinfo.split_once(':').is_some_and(|(_, password)| !password.is_empty() && !is_reference(password))
}

/// `NOME=valore`, `nome:valore`, `--nome valore` e `Bearer valore`.
fn has_named_secret(word: &str, next: Option<&str>) -> bool {
    let is_value = |value: &str| value.chars().count() >= MIN_SECRET_CHARS && !is_reference(value);
    if word.eq_ignore_ascii_case("bearer") {
        return next.is_some_and(is_value);
    }
    match word.find(['=', ':']) {
        Some(at) if names_secret(&word[..at]) => match &word[at + 1..] {
            // `password: valore`, anche fra virgolette; `PASSWORD=` da solo e' vuoto.
            "" if word.ends_with(':') => next.is_some_and(is_secret_like),
            value => is_value(value),
        },
        Some(_) => false,
        None => word.starts_with('-') && names_secret(word) && next.is_some_and(|v| !v.starts_with('-') && is_value(v)),
    }
}

/// In una frase ("token: scegli quello giusto") la parola dopo i due punti non e' un segreto: lo
/// sembra se mescola lettere e cifre.
fn is_secret_like(value: &str) -> bool {
    value.chars().count() >= MIN_SECRET_CHARS
        && !is_reference(value)
        && value.chars().any(|c| c.is_ascii_digit())
        && value.chars().any(char::is_alphabetic)
}

fn names_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    SECRET_NAMES.iter().any(|secret| name.ends_with(secret))
}

/// Una variabile o un segnaposto: `$TOKEN`, `%TOKEN%`, `{{token}}`, `***`.
fn is_reference(value: &str) -> bool {
    value.starts_with(['$', '%', '{', '[', '*'])
}

/// I testi della configurazione che sembrano contenere un segreto.
pub(super) fn find(config: &Config) -> Vec<Suspect> {
    let mut found = Vec::new();
    let mut check = |place: String, text: &str| {
        if let Some(reason) = looks_secret(text) {
            found.push(Suspect { place, reason });
        }
    };
    for ws in &config.workspaces {
        for (place, text) in workspace_texts(ws) {
            check(format!("{} › {place}", ws.name), text);
        }
    }
    for bot in config.bots.iter().flat_map(|bots| &bots.agents) {
        check(format!("Ruolo “{}”", bot.name), &bot.task);
    }
    for skill in &config.skills {
        check(format!("Skill “{}”", skill.name), &skill.description);
        check(format!("Skill “{}”", skill.name), &skill.body);
        for file in &skill.files {
            check(format!("Skill “{}” › {}", skill.name, file.path), &file.content);
        }
    }
    if let Some(headroom) = &config.headroom {
        check("Headroom › indirizzo OpenAI".to_string(), &headroom.openai_upstream);
    }
    found.dedup();
    found
}

/// I testi liberi di un workspace, ognuno con il suo posto.
fn workspace_texts(ws: &Workspace) -> Vec<(String, &str)> {
    let mut texts = vec![("regole dei worker".to_string(), ws.worker.rules.as_str())];
    texts.extend(ws.shell.iter().map(|shell| ("shell".to_string(), shell.as_str())));
    for launch in &ws.launches {
        texts.push((format!("avvio “{}”", launch.name), &launch.command));
    }
    for (agent, settings) in &ws.worker.agents {
        let rules = settings.allow.iter().chain(&settings.deny);
        texts.extend(rules.map(|rule| (format!("permessi di {agent}"), rule.as_str())));
    }
    for (repo, config) in &ws.repos {
        let place = |what: &str| if repo == "." { what.to_string() } else { format!("{repo} › {what}") };
        texts.extend(config.setup.iter().map(|c| (place("comandi di preparazione"), c.as_str())));
        texts.extend(config.cleanup.iter().map(|c| (place("comandi di pulizia"), c.as_str())));
        texts.extend(config.e2e.iter().map(|e2e| (place("test E2E"), e2e.command.as_str())));
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_written_in_a_text_are_recognized() {
        for (text, reason) in [
            ("GITHUB=ghp_0123456789abcdefABCD npm ci", TOKEN),
            ("usa sk-ant-api03-abcdefghijklmnopqrstuv", TOKEN),
            ("curl https://api.telegram.org/bot123456789:AAaaBBbbCCccDDddEEeeFFffGGggHHhhIIi/getMe", TOKEN),
            ("DB_PASSWORD=sup3rsegreta php artisan", PASSWORD),
            ("deploy --token abcdef123456", PASSWORD),
            ("deploy --api-key=abcdef123456", PASSWORD),
            ("La password: hunter2222", PASSWORD),
            ("curl -H 'Authorization: Bearer abcdef123456'", PASSWORD),
            ("mysql://root:segreta@localhost/db", URL_CREDENTIALS),
            ("-----BEGIN OPENSSH PRIVATE KEY-----", PRIVATE_KEY),
        ] {
            assert_eq!(looks_secret(text), Some(reason), "{text}");
        }
    }

    #[test]
    fn ordinary_rules_and_commands_are_not_suspects() {
        for text in [
            "npm run dev -- --port 3000",
            "Non scrivere mai password o token nei log.",
            "Il token: leggilo dalla variabile d'ambiente",
            "curl -H \"Authorization: Bearer $TOKEN\"",
            "DB_PASSWORD=$DB_PASSWORD composer install",
            "DB_PASSWORD= composer install",
            "git clone git@github.com:octo/app.git",
            "mysql://root:$PASSWORD@localhost/db",
            "http://localhost:8080/ alle 12:30",
            "task-runner --max-token-count 4000",
        ] {
            assert_eq!(looks_secret(text), None, "{text}");
        }
    }
}
