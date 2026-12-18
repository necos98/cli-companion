//! L'identita' git effettiva di un repository: cio' che la sua configurazione (compresi gli
//! `includeIf`) dice a chi lavora in quella cartella, e il login GitHub che se ne ricava.
//! L'email serve solo a ricavare il login: non esce da qui, nemmeno negli errori.

use super::dto::GitIdentitySource;
use super::gh_login::{is_account, ACCOUNT_KEY};
use super::runner::{failure, GitRunner, NOT_A_REPO_MARKER};
use crate::automation::OutputCap;
use crate::validate::clip_chars;

const GITHUB_USER_KEY: &str = "github.user";
const USER_NAME_KEY: &str = "user.name";
const USER_EMAIL_KEY: &str = "user.email";
/// Solo le chiavi dell'identita': l'intera configurazione puo' contenere credenziali.
const IDENTITY_KEYS: &str = r"^(cli-companion\.account|github\.user|user\.(name|email))$";
/// Pochi valori brevi, ripetuti al piu' per ogni file di configurazione.
const IDENTITY_OUTPUT_BYTES: usize = 64 * 1024;
/// Dominio delle email con cui GitHub nasconde quella vera.
const NOREPLY_DOMAIN: &str = "users.noreply.github.com";
const MAX_LOGIN_CHARS: usize = 39;
/// Suffisso dei login delle GitHub App (`dependabot[bot]`).
pub(super) const BOT_SUFFIX: &str = "[bot]";
const MAX_NAME_CHARS: usize = 100;

/// I valori effettivi della configurazione di un repository (senza `Debug`: contiene l'email).
#[derive(Default)]
pub(super) struct ConfiguredIdentity {
    linked_account: Option<String>,
    github_user: Option<String>,
    name: Option<String>,
    email: Option<String>,
}

/// L'identita' configurata; `None` se la cartella manca o non e' (dentro) un repository. Va chiesto
/// prima: fuori da un repository `git config` risponderebbe con l'identita' globale.
pub(super) fn configured_identity(runner: &dyn GitRunner) -> Result<Option<ConfiguredIdentity>, String> {
    if !runner.dir_exists() {
        return Ok(None);
    }
    let cap = OutputCap::head(IDENTITY_OUTPUT_BYTES);
    let repository = runner.run(&["rev-parse", "--git-dir"], cap)?;
    if !repository.ok {
        let outside = repository.stderr.contains(NOT_A_REPO_MARKER);
        return if outside { Ok(None) } else { Err(failure("git rev-parse", &repository)) };
    }
    let out = runner
        .run(&["config", "-z", "--get-regexp", IDENTITY_KEYS], cap)
        .map_err(|e| without_output(&e).to_string())?;
    if out.ok {
        return Ok(Some(parse_config(&out.stdout)));
    }
    // Nessuna delle chiavi e' impostata: git esce con errore senza scrivere nulla.
    if out.stderr.trim().is_empty() {
        return Ok(Some(ConfiguredIdentity::default()));
    }
    Err(failure("git config", &out))
}

/// La prima riga di un errore di esecuzione: allo scadere del tempo le altre riportano l'output del processo.
pub(super) fn without_output(error: &str) -> &str {
    error.lines().next().unwrap_or_default()
}

/// `chiave\nvalore\0` per ogni valore, dal file meno specifico al piu' specifico: vale l'ultimo.
fn parse_config(out: &str) -> ConfiguredIdentity {
    let mut identity = ConfiguredIdentity::default();
    for (key, value) in out.split('\0').filter_map(|record| record.split_once('\n')) {
        let value = Some(value.trim()).filter(|v| !v.is_empty()).map(str::to_string);
        match key {
            ACCOUNT_KEY => identity.linked_account = value,
            GITHUB_USER_KEY => identity.github_user = value,
            USER_NAME_KEY => identity.name = value,
            USER_EMAIL_KEY => identity.email = value,
            _ => {}
        }
    }
    identity
}

/// Nome da mostrare e da dove viene, nell'ordine: account scelto collegando il repository,
/// `github.user`, email noreply di GitHub, `user.name` uguale a un account noto a `gh`; altrimenti
/// `user.name` com'e', che non e' un login verificato. `gh_accounts` si chiede solo se serve.
pub(super) fn resolve<A: AsRef<[String]>>(
    identity: &ConfiguredIdentity,
    gh_accounts: impl FnOnce() -> A,
) -> Option<(String, GitIdentitySource)> {
    if let Some(login) = identity.linked_account.as_deref().filter(|a| is_account(a)) {
        return Some((login.to_string(), GitIdentitySource::LinkedAccount));
    }
    if let Some(login) = identity.github_user.as_deref().filter(|u| is_login(u)) {
        return Some((login.to_string(), GitIdentitySource::GithubUser));
    }
    if let Some(login) = identity.email.as_deref().and_then(noreply_login) {
        return Some((login.to_string(), GitIdentitySource::NoreplyEmail));
    }
    let name = identity.name.as_deref().and_then(display_name)?;
    let accounts = gh_accounts();
    match accounts.as_ref().iter().find(|login| login.eq_ignore_ascii_case(&name)) {
        Some(login) => Some((login.clone(), GitIdentitySource::GhAccount)),
        None => Some((name, GitIdentitySource::UserName)),
    }
}

/// Il login di `login@users.noreply.github.com` o `<id>+login@users.noreply.github.com`.
fn noreply_login(email: &str) -> Option<&str> {
    let (local, domain) = email.rsplit_once('@')?;
    if !domain.eq_ignore_ascii_case(NOREPLY_DOMAIN) {
        return None;
    }
    let login = match local.split_once('+') {
        Some((id, login)) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => login,
        Some(_) => return None,
        None => local,
    };
    Some(login).filter(|l| is_login(l))
}

/// Lettere, cifre e trattini; il trattino basso compare nei login gestiti da un'azienda.
pub(super) fn is_login(text: &str) -> bool {
    let name = text.strip_suffix(BOT_SUFFIX).unwrap_or(text);
    (1..=MAX_LOGIN_CHARS).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// `user.name` su una riga e di lunghezza limitata; `None` se contiene un indirizzo email, che non si mostra.
fn display_name(name: &str) -> Option<String> {
    let is_email = |word: &str| {
        word.split_once('@').is_some_and(|(local, domain)| !local.trim_matches('<').is_empty() && !domain.is_empty())
    };
    if name.split_whitespace().any(is_email) {
        return None;
    }
    let printable: String = name.chars().filter(|c| !c.is_control()).collect();
    Some(clip_chars(printable.trim(), MAX_NAME_CHARS)).filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::GitOut;
    use crate::git::testing::{config_output, FakeRunner};

    const CONFIG: [&str; 4] = ["config", "-z", "--get-regexp", IDENTITY_KEYS];

    fn resolved(entries: &[(&str, &str)], accounts: &[&str]) -> Option<(String, GitIdentitySource)> {
        let accounts: Vec<String> = accounts.iter().map(ToString::to_string).collect();
        resolve(&parse_config(&config_output(entries)), || accounts)
    }

    fn found(name: &str, source: GitIdentitySource) -> Option<(String, GitIdentitySource)> {
        Some((name.to_string(), source))
    }

    #[test]
    fn the_account_chosen_when_linking_wins_over_the_rest() {
        let entries = [("github.user", "octo-home"), (ACCOUNT_KEY, "octo-work"), ("user.name", "Octo")];
        assert_eq!(resolved(&entries, &[]), found("octo-work", GitIdentitySource::LinkedAccount));
        let unusable = [("github.user", "octo-home"), (ACCOUNT_KEY, "--not-a-login")];
        assert_eq!(resolved(&unusable, &[]), found("octo-home", GitIdentitySource::GithubUser));
    }

    #[test]
    fn github_user_wins_over_the_email_and_the_name() {
        let entries = [
            ("github.user", "octo-work"),
            ("user.email", "1234+octo-home@users.noreply.github.com"),
            ("user.name", "octo-gh"),
        ];
        assert_eq!(resolved(&entries, &["octo-gh"]), found("octo-work", GitIdentitySource::GithubUser));
        assert_eq!(resolved(&entries[1..], &["octo-gh"]), found("octo-home", GitIdentitySource::NoreplyEmail));
        assert_eq!(resolved(&entries[2..], &["octo-gh"]), found("octo-gh", GitIdentitySource::GhAccount));
        assert_eq!(resolved(&entries[2..], &[]), found("octo-gh", GitIdentitySource::UserName));
        assert_eq!(resolved(&[], &["octo-gh"]), None);
    }

    #[test]
    fn gh_is_asked_only_when_the_configuration_is_not_enough() {
        let unexpected = || -> Vec<String> { panic!("gh non serve") };
        let by_key = parse_config(&config_output(&[("github.user", "octo"), ("user.name", "Octo Cat")]));
        assert!(resolve(&by_key, unexpected).is_some());
        let by_email = parse_config(&config_output(&[("user.email", "octo@users.noreply.github.com")]));
        assert!(resolve(&by_email, unexpected).is_some());
        assert!(resolve(&ConfiguredIdentity::default(), unexpected).is_none());
    }

    #[test]
    fn the_name_matches_a_gh_account_whatever_the_case_and_takes_its_spelling() {
        let entries = [("user.name", "OCTO-cat")];
        assert_eq!(resolved(&entries, &["other", "Octo-Cat"]), found("Octo-Cat", GitIdentitySource::GhAccount));
    }

    #[test]
    fn the_most_specific_value_wins_even_when_it_is_empty() {
        let entries = [("github.user", "global"), ("github.user", "included")];
        assert_eq!(resolved(&entries, &[]), found("included", GitIdentitySource::GithubUser));
        let cleared = [("github.user", "global"), ("github.user", ""), ("user.name", "Octo Cat")];
        assert_eq!(resolved(&cleared, &[]), found("Octo Cat", GitIdentitySource::UserName));
    }

    #[test]
    fn noreply_emails_give_the_login_with_or_without_the_id() {
        assert_eq!(noreply_login("octo@users.noreply.github.com"), Some("octo"));
        assert_eq!(noreply_login("42+octo-cat@Users.NoReply.GitHub.com"), Some("octo-cat"));
        assert_eq!(noreply_login("42+helper[bot]@users.noreply.github.com"), Some("helper[bot]"));
        for other in [
            "octo@example.com",
            "octo@users.noreply.github.com.example.com",
            "octo@fake-users.noreply.github.com",
            "noreply@github.com",
            "x+octo@users.noreply.github.com",
            "+octo@users.noreply.github.com",
            "42+@users.noreply.github.com",
            "@users.noreply.github.com",
            "octo",
            "",
        ] {
            assert_eq!(noreply_login(other), None, "{other}");
        }
    }

    #[test]
    fn a_github_user_that_is_not_a_login_is_ignored() {
        let too_long = "a".repeat(MAX_LOGIN_CHARS + 1);
        for bad in ["octo@example.com", "octo cat", "octo/cat", too_long.as_str()] {
            let entries = [("github.user", bad), ("user.name", "Octo Cat")];
            assert_eq!(resolved(&entries, &[]), found("Octo Cat", GitIdentitySource::UserName), "{bad}");
        }
    }

    #[test]
    fn a_name_that_contains_an_email_is_never_shown() {
        for name in ["octo@example.com", "octo@localhost", "Octo <octo@example.com>", "Octo Cat octo@mail.example.com"]
        {
            assert_eq!(resolved(&[("user.name", name)], &[]), None, "{name}");
        }
        assert_eq!(resolved(&[("user.name", "@octo")], &[]), found("@octo", GitIdentitySource::UserName));
    }

    #[test]
    fn a_name_is_one_line_of_bounded_length() {
        let long = format!("Zoë\n\t{}", "è".repeat(MAX_NAME_CHARS));
        let (name, _) = resolved(&[("user.name", &long)], &[]).unwrap();
        assert_eq!(name.chars().count(), MAX_NAME_CHARS);
        assert!(name.starts_with("Zoëè"), "{name}");
    }

    #[test]
    fn a_folder_outside_a_repository_does_not_inherit_the_global_identity() {
        // `git config` risponderebbe: qui non deve nemmeno partire.
        let git = FakeRunner::new()
            .on_fail(&["rev-parse"], "fatal: not a git repository (or any of the parent directories): .git")
            .on(&CONFIG, &config_output(&[("user.name", "Octo Cat")]));
        assert!(configured_identity(&git).unwrap().is_none());
        assert_eq!(git.calls(), [["rev-parse", "--git-dir"]]);
    }

    #[test]
    fn a_missing_folder_has_no_identity_and_starts_no_process() {
        let git = FakeRunner::new().without_dir();
        assert!(configured_identity(&git).unwrap().is_none());
        assert!(git.calls().is_empty());
    }

    #[test]
    fn a_repository_without_any_identity_key_is_not_an_error() {
        let git = FakeRunner::new().on(&["rev-parse"], ".git\n").on_fail(&CONFIG, "");
        let identity = configured_identity(&git).unwrap().unwrap();
        assert!(resolve(&identity, Vec::<String>::new).is_none());
    }

    #[test]
    fn an_unreadable_repository_is_an_error() {
        let git = FakeRunner::new().on_fail(&["rev-parse"], "fatal: detected dubious ownership in repository");
        assert!(configured_identity(&git).err().unwrap().contains("dubious ownership"));
        let git = FakeRunner::new().on(&["rev-parse"], ".git\n").on_fail(&CONFIG, "fatal: bad config line 3");
        assert_eq!(configured_identity(&git).err().unwrap(), "git config: fatal: bad config line 3");
    }

    #[test]
    fn a_timeout_does_not_carry_the_email_in_the_error() {
        struct TimingOut;
        impl GitRunner for TimingOut {
            fn run(&self, args: &[&str], _cap: OutputCap) -> Result<GitOut, String> {
                if args[0] == "rev-parse" {
                    return Ok(GitOut { ok: true, stdout: ".git".into(), stderr: String::new(), truncated: false });
                }
                Err("git config: timed out after 30 s\n--- last output ---\nuser.email\nocto@example.com".into())
            }

            fn dir_exists(&self) -> bool {
                true
            }
        }
        assert_eq!(configured_identity(&TimingOut).err().unwrap(), "git config: timed out after 30 s");
    }
}
