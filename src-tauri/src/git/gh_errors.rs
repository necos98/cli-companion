//! Riconoscimento degli errori di GitHub CLI che l'utente puo' risolvere, dal testo che `gh` scrive
//! (sempre in inglese, vedi `runner`).

/// Errore di avvio per "programma non trovato" (ENOENT / ERROR_FILE_NOT_FOUND).
const SPAWN_NOT_FOUND: &str = "(os error 2)";
/// `gh` assente nella distro. In WSL ogni programma parte da `env` (gia' con i
/// messaggi in inglese): GNU `env: 'gh': No such file or directory`, BusyBox
/// `env: can't execute 'gh': No such file or directory`; poi le shell. Contano le maiuscole:
/// `gh: Not Found (HTTP 404)` e' la risposta di GitHub per un repository che non c'e'.
const MISSING_IN_DISTRO: [&str; 3] = ["'gh': No such file or directory", "gh: command not found", "gh: not found"];
/// L'ultimo e' di `gh auth token --user` per un account che non c'e' (piu').
const NOT_AUTHENTICATED: [&str; 6] =
    ["gh auth login", "gh_token", "http 401", "not logged in", "authentication required", "no oauth token found"];
/// Versioni senza `gh auth status --json` o `gh auth token --user`.
const OUTDATED: &str = "unknown flag";

pub(super) const GH_MISSING: &str = "GitHub CLI (gh) non è installato";
pub(super) const GH_NOT_AUTHENTICATED: &str = "GitHub CLI non è autenticato: esegui gh auth login";

/// Il programma non e' partito perche' non esiste (errore di esecuzione, non stderr).
pub(super) fn not_started(error: &str) -> bool {
    error.contains(SPAWN_NOT_FOUND)
}

/// `gh` non c'e' nella distro.
pub(super) fn is_missing(stderr: &str) -> bool {
    MISSING_IN_DISTRO.iter().any(|m| stderr.contains(m))
}

pub(super) fn is_unauthenticated(stderr: &str) -> bool {
    let text = stderr.to_lowercase();
    NOT_AUTHENTICATED.iter().any(|m| text.contains(m))
}

/// `gh` e' troppo vecchio per il comando chiesto.
pub(super) fn is_outdated(stderr: &str) -> bool {
    stderr.to_lowercase().contains(OUTDATED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_problem_is_told_from_the_others() {
        assert!(not_started("gh auth status: program not found (os error 2)"));
        assert!(!not_started("gh auth status: timed out after 30 s"));
        for missing in ["env: 'gh': No such file or directory", "sh: 1: gh: not found", "bash: gh: command not found"] {
            assert!(is_missing(missing) && !is_unauthenticated(missing), "{missing}");
        }
        for logged_out in
            ["To get started, please run:  gh auth login", "no oauth token found for github.com account x"]
        {
            assert!(is_unauthenticated(logged_out) && !is_missing(logged_out), "{logged_out}");
        }
        assert!(is_outdated("unknown flag: --user"));
        assert!(!is_missing("gh: Not Found (HTTP 404)") && !is_unauthenticated("gh: Not Found (HTTP 404)"));
    }
}
