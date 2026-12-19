//! Le cartelle di servizio di un progetto, riconosciute comunque Windows permetta di scriverne il nome.
//! Solo testo: nessuna lettura del disco.

/// Cartelle di servizio: git e worktree dei task.
const SERVICE_NAMES: [&str; 2] = [".git", ".worktrees"];
/// Caratteri finali che Windows toglie dai nomi: `a.exe.` e `a.exe ` sono `a.exe`.
pub const WINDOWS_IGNORED_TAIL: [char; 2] = ['.', ' '];
/// Cio' che su Windows precede il flusso di un file: `.git::$INDEX_ALLOCATION` e' la cartella `.git`.
const STREAM_SEPARATOR: char = ':';
/// Caratteri del nome che restano in quello breve di Windows, prima di `~` e di un numero.
const SHORT_NAME_STEM_CHARS: usize = 6;

/// `name` e' una cartella di servizio? Il confronto ignora le maiuscole e i punti e
/// gli spazi finali: su Windows `.GIT` e `.git.` sono la stessa cartella `.git`.
pub fn is_service_name(name: &str) -> bool {
    let name = name.trim_end_matches(WINDOWS_IGNORED_TAIL);
    SERVICE_NAMES.iter().any(|s| name.eq_ignore_ascii_case(s))
}

/// `path` passa da una cartella di servizio, a qualunque livello? Per i percorsi che decide qualcun altro:
/// piu' severa di `is_service_name`, conta anche i nomi brevi e i flussi di Windows, e vale con entrambi i
/// separatori, perche' il percorso puo' finire su un altro sistema.
pub fn reaches_service_folder(path: &str) -> bool {
    path.split(['/', '\\']).map(windows_name).any(|name| is_service_name(name) || is_short_service_name(name))
}

/// Il nome della cartella che Windows apre per `name`: senza flusso ne' punti e spazi finali. Vuoto se non
/// resta nulla, come per `.. `.
pub fn windows_name(name: &str) -> &str {
    let name = name.split(STREAM_SEPARATOR).next().unwrap_or_default();
    name.trim_end_matches(WINDOWS_IGNORED_TAIL)
}

/// Il nome breve che Windows da' a una cartella di servizio: `GIT~1` per `.git`, `WORKTR~1` per `.worktrees`.
fn is_short_service_name(name: &str) -> bool {
    let Some((stem, number)) = name.rsplit_once('~') else { return false };
    let is_stem_of = |service: &str| {
        let letters = service.trim_start_matches('.');
        stem.eq_ignore_ascii_case(letters.get(..SHORT_NAME_STEM_CHARS).unwrap_or(letters))
    };
    !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) && SERVICE_NAMES.into_iter().any(is_stem_of)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_folders_are_found_at_any_level_and_however_written() {
        for path in [
            ".git",
            "a/.git/hooks",
            "C:\\a\\.GIT",
            "a/.git. ./x",
            "/a/x\\.git",
            ".worktrees/x",
            ".git::$INDEX_ALLOCATION",
            ".git :x",
            "git~1",
            "a/GIT~12/x",
            "WORKTR~1\\x",
        ] {
            assert!(reaches_service_folder(path), "{path}");
        }
    }

    #[test]
    fn similar_names_are_ordinary_folders() {
        for path in [
            "",
            ".",
            "C:\\Projects\\app",
            ".github",
            ".gitignore",
            "app.git",
            "gitlab",
            "git",
            "worktrees",
            "git~",
            "git~x",
            "app~1",
            "~1",
        ] {
            assert!(!reaches_service_folder(path), "{path}");
        }
    }

    #[test]
    fn windows_drops_the_stream_and_the_tail_of_a_name() {
        for (name, opened) in [("app", "app"), ("app. .", "app"), ("app::$DATA", "app"), ("a.b", "a.b"), (".. ", "")] {
            assert_eq!(windows_name(name), opened, "{name}");
        }
    }
}
