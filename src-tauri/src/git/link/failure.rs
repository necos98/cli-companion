//! Gli errori del collegamento detti all'utente: che cosa non va e che cosa fare. Mai credenziali.

use super::address::{without_credentials, RemoteAddress, Scheme};
use crate::automation::GitOut;
use crate::git::gh_errors::{
    is_missing, is_outdated, is_unauthenticated, not_started, GH_MISSING, GH_NOT_AUTHENTICATED,
};
use crate::git::identity::without_output;
use crate::git::runner::failure;

pub(super) const CANCELLED: &str = "collegamento annullato";
pub(super) const CLONE_CANCELLED: &str = "clonazione annullata";
const GIT_MISSING: &str = "Git non è installato in questo ambiente: installalo e riprova";
const GH_OUTDATED: &str = "GitHub CLI è troppo vecchio: aggiornalo e riprova";
const GIT_MISSING_IN_DISTRO: [&str; 2] = ["'git': No such file or directory", "git: not found"];
const TIMED_OUT: &str = "timed out after";
const OFFLINE: [&str; 11] = [
    "could not resolve host",
    "couldn't resolve host",
    "failed to connect",
    "couldn't connect",
    "connection timed out",
    "connection refused",
    "network is unreachable",
    "no such host",
    "error connecting to",
    "dial tcp",
    "i/o timeout",
];
const UNKNOWN_HOST_KEY: &str = "host key verification failed";
const NO_TOKEN: &str = "no oauth token found";
const DENIED: [&str; 9] = [
    "repository not found",
    "permission denied",
    "authentication failed",
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "does not appear to be a git repository",
    "the requested url returned error: 403",
    "' not found",
];

/// Il testo dell'errore di un comando git fallito.
pub(super) fn git_failure(what: &str, out: &GitOut) -> String {
    without_credentials(&failure(what, out))
}

/// `git` o `gh` non e' partito, o e' stato fermato.
pub(super) fn not_run(error: &str, missing: &str) -> String {
    if not_started(error) {
        missing.to_string()
    } else if error.contains(TIMED_OUT) {
        "nessuna risposta in tempo utile: controlla la connessione e riprova".to_string()
    } else {
        without_credentials(without_output(error))
    }
}

pub(super) fn git_not_run(error: &str) -> String {
    not_run(error, GIT_MISSING)
}

pub(super) fn is_offline(stderr: &str) -> bool {
    has(stderr, &OFFLINE)
}

fn has(stderr: &str, markers: &[&str]) -> bool {
    let text = stderr.to_lowercase();
    markers.iter().any(|m| text.contains(m))
}

/// Perche' git non ha letto il repository remoto.
pub(super) fn remote_failure(out: &GitOut, address: &RemoteAddress, account: Option<&str>) -> String {
    let stderr = &out.stderr;
    let host = &address.host;
    if GIT_MISSING_IN_DISTRO.iter().any(|m| stderr.contains(m)) {
        return GIT_MISSING.to_string();
    }
    if is_offline(stderr) {
        return format!("nessuna connessione con {host}: controlla la rete e riprova");
    }
    if has(stderr, &[UNKNOWN_HOST_KEY]) {
        return format!(
            "SSH non conosce ancora il server {host}: in un terminale esegui «ssh -T git@{host}», conferma e riprova"
        );
    }
    if let Some(account) = account.filter(|_| has(stderr, &[NO_TOKEN])) {
        return no_token(account);
    }
    if has(stderr, &DENIED) {
        return denied(address, account);
    }
    git_failure("il repository remoto non risponde", out)
}

fn no_token(account: &str) -> String {
    format!("GitHub CLI non ha più le credenziali di {account}: esegui gh auth login o scegli un altro account")
}

fn denied(address: &RemoteAddress, account: Option<&str>) -> String {
    let repository = address.github.as_ref().map(|r| r.full_name());
    match (address.scheme, repository, account) {
        (Scheme::Https, Some(repository), Some(account)) => {
            format!("{repository} non esiste o {account} non può accedervi: controlla l'indirizzo o prova un altro account")
        }
        (Scheme::Https, Some(repository), None) => {
            format!("{repository} non esiste o le credenziali di Git non bastano: controlla l'indirizzo o scegli un account")
        }
        (Scheme::Ssh, Some(repository), _) => format!(
            "{repository} non esiste o la tua chiave SSH non può accedervi: controlla l'indirizzo, oppure usa quello HTTPS con un altro account"
        ),
        (Scheme::Ssh, None, _) => {
            format!("{} non accetta la tua chiave SSH o il repository non esiste: controlla l'indirizzo e la chiave", address.host)
        }
        (Scheme::Https, None, _) => format!(
            "{} non dà accesso al repository: controlla l'indirizzo e le credenziali salvate in Git",
            address.host
        ),
    }
}

/// Perche' `gh` non ha risposto come `account`.
pub(super) fn gh_failure(what: &str, out: &GitOut, account: &str) -> String {
    let stderr = &out.stderr;
    if is_missing(stderr) {
        GH_MISSING.to_string()
    } else if is_outdated(stderr) {
        GH_OUTDATED.to_string()
    } else if has(stderr, &[NO_TOKEN]) {
        no_token(account)
    } else if is_unauthenticated(stderr) {
        GH_NOT_AUTHENTICATED.to_string()
    } else if is_offline(stderr) {
        "nessuna connessione con GitHub: controlla la rete e riprova".to_string()
    } else {
        git_failure(what, out)
    }
}

pub(super) fn gh_not_run(error: &str) -> String {
    not_run(error, GH_MISSING)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(stderr: &str) -> GitOut {
        GitOut { ok: false, stdout: String::new(), stderr: stderr.to_string(), truncated: false }
    }

    fn remote(url: &str, account: Option<&str>, stderr: &str) -> String {
        remote_failure(&failed(stderr), &RemoteAddress::parse(url).unwrap(), account)
    }

    const HTTPS: &str = "https://github.com/octo/app.git";
    const SSH: &str = "git@github.com:octo/app.git";

    #[test]
    fn a_refused_access_suggests_another_account() {
        for stderr in [
            "remote: Repository not found.\nfatal: repository 'https://github.com/octo/app.git/' not found",
            "fatal: unable to access 'https://github.com/octo/app.git/': The requested URL returned error: 403",
            "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
        ] {
            let text = remote(HTTPS, Some("octo-work"), stderr);
            assert!(text.contains("octo-work") && text.contains("altro account"), "{text}");
            assert!(remote(HTTPS, None, stderr).contains("scegli un account"));
        }
        let ssh = remote(SSH, None, "git@github.com: Permission denied (publickey).");
        assert!(ssh.contains("chiave SSH") && ssh.contains("altro account"), "{ssh}");
    }

    #[test]
    fn network_host_key_and_lost_login_have_their_own_advice() {
        let offline = "fatal: unable to access 'https://github.com/octo/app.git/': Could not resolve host: github.com";
        assert!(remote(HTTPS, Some("octo"), offline).contains("controlla la rete"));
        assert!(remote(SSH, None, "Host key verification failed.").contains("ssh -T git@github.com"));
        let logged_out = "no oauth token found for github.com account octo\nfatal: could not read Username";
        assert!(remote(HTTPS, Some("octo"), logged_out).contains("gh auth login"));
        assert_eq!(remote(HTTPS, None, "env: 'git': No such file or directory"), GIT_MISSING);
    }

    #[test]
    fn gh_problems_say_what_is_missing() {
        let of = |stderr| gh_failure("gh api", &failed(stderr), "octo");
        assert_eq!(of("sh: 1: gh: not found"), GH_MISSING);
        assert_eq!(of("unknown flag: --user"), GH_OUTDATED);
        assert!(of("no oauth token found for github.com account octo").contains("octo"));
        assert!(of("error connecting to api.github.com").contains("controlla la rete"));
        assert_eq!(gh_not_run("gh api: program not found (os error 2)"), GH_MISSING);
    }

    #[test]
    fn errors_never_carry_credentials_or_the_output_of_a_stopped_command() {
        let text = remote(HTTPS, None, "fatal: boom 'https://octo:ghp_secret@github.com/octo/app.git/'");
        assert!(text.contains("boom") && !text.contains("ghp_secret"), "{text}");
        let stopped = "gh auth token: cancelled\n--- last output ---\nghp_secret";
        assert!(!gh_not_run(stopped).contains("ghp_secret"));
        assert!(!git_not_run("git fetch: timed out after 5 s\nghp_secret").contains("ghp_secret"));
    }
}
