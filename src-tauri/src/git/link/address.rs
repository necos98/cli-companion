//! L'indirizzo di un repository remoto scritto dall'utente: solo HTTPS e SSH, senza credenziali, in
//! una forma che git non possa scambiare per un'opzione o per un altro protocollo.

use crate::git::gh_login::{is_account, GITHUB_HOST};

const MAX_ADDRESS_CHARS: usize = 2048;
const MAX_NAME_CHARS: usize = 100;
const HTTPS: &str = "https://";
const SSH: &str = "ssh://";
const GIT_SUFFIX: &str = ".git";
/// Come GitHub risponde anche sulla porta 443 e con il `www`.
const GITHUB_ALIASES: [&str; 3] = [GITHUB_HOST, "www.github.com", "ssh.github.com"];

const ONLY_HTTPS_OR_SSH: &str =
    "indirizzo non valido: usa HTTPS (https://github.com/nome/progetto.git) o SSH (git@github.com:nome/progetto.git)";
const HAS_CREDENTIALS: &str =
    "l'indirizzo contiene delle credenziali: togli la parte prima di @ e scegli l'account con cui accedere";
const NOT_A_GITHUB_REPOSITORY: &str =
    "l'indirizzo di GitHub deve indicare un repository, per esempio https://github.com/nome/progetto.git";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scheme {
    Https,
    Ssh,
}

/// Proprietario e nome di un repository di GitHub, gia' validati.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GithubRepo {
    pub owner: String,
    pub name: String,
}

impl GithubRepo {
    pub(super) fn parse(owner: &str, name: &str) -> Result<Self, String> {
        let (owner, name) = (owner.trim(), name.trim());
        if !is_account(owner) {
            return Err("il proprietario del repository non è valido".to_string());
        }
        let valid_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        let reserved = name == "." || name == ".." || name.to_ascii_lowercase().ends_with(GIT_SUFFIX);
        if name.is_empty() || name.len() > MAX_NAME_CHARS || reserved || !name.chars().all(valid_char) {
            return Err(format!(
                "il nome del repository può contenere solo lettere senza accenti, cifre, «-», «_» e «.» (massimo {MAX_NAME_CHARS}) e non finisce con .git"
            ));
        }
        Ok(Self { owner: owner.to_string(), name: name.to_string() })
    }

    pub(super) fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    pub(super) fn https_address(&self) -> String {
        format!("{HTTPS}{GITHUB_HOST}/{}{GIT_SUFFIX}", self.full_name())
    }
}

/// Un indirizzo valido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RemoteAddress {
    pub url: String,
    pub scheme: Scheme,
    /// Host senza porta: per SSH puo' essere un alias di `~/.ssh/config`.
    pub host: String,
    /// Il repository, se sta su github.com.
    pub github: Option<GithubRepo>,
}

impl RemoteAddress {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let url = text.trim().trim_end_matches('/');
        if url.is_empty() {
            return Err("scrivi l'indirizzo del repository".to_string());
        }
        let unsafe_char = |c: char| c.is_control() || c.is_whitespace() || c == '\\';
        // `::` sceglie un programma di trasporto di git (`ext::comando`).
        if url.chars().count() > MAX_ADDRESS_CHARS
            || url.starts_with('-')
            || url.contains("::")
            || url.contains(unsafe_char)
        {
            return Err(ONLY_HTTPS_OR_SSH.to_string());
        }
        let (scheme, host, path) = split(url)?;
        let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let bad_segment = |s: &&str| s.is_empty() || *s == "." || *s == ".." || s.starts_with('-');
        if !valid_host(host) || path.contains(['?', '#']) || segments.iter().any(bad_segment) {
            return Err(ONLY_HTTPS_OR_SSH.to_string());
        }
        let github = if GITHUB_ALIASES.iter().any(|alias| host.eq_ignore_ascii_case(alias)) {
            let [owner, name] = segments[..] else { return Err(NOT_A_GITHUB_REPOSITORY.to_string()) };
            let name = name.strip_suffix(GIT_SUFFIX).unwrap_or(name);
            Some(GithubRepo::parse(owner, name).map_err(|_| NOT_A_GITHUB_REPOSITORY.to_string())?)
        } else {
            None
        };
        Ok(Self { url: url.to_string(), scheme, host: host.to_string(), github })
    }

    pub(super) fn of_github(repo: GithubRepo) -> Self {
        Self { url: repo.https_address(), scheme: Scheme::Https, host: GITHUB_HOST.to_string(), github: Some(repo) }
    }

    /// Le credenziali le da' un account di `gh` (con SSH le da' la chiave).
    pub(super) fn uses_account_token(&self) -> bool {
        self.scheme == Scheme::Https && self.github.is_some()
    }
}

/// Schema, host (senza porta) e percorso.
fn split(url: &str) -> Result<(Scheme, &str, &str), String> {
    if let Some(rest) = strip_prefix_ignore_case(url, HTTPS) {
        let (authority, path) = rest.split_once('/').ok_or(ONLY_HTTPS_OR_SSH)?;
        if authority.contains('@') {
            return Err(HAS_CREDENTIALS.to_string());
        }
        return Ok((Scheme::Https, without_port(authority)?, path));
    }
    if let Some(rest) = strip_prefix_ignore_case(url, SSH) {
        let (authority, path) = rest.split_once('/').ok_or(ONLY_HTTPS_OR_SSH)?;
        return Ok((Scheme::Ssh, without_port(without_user(authority)?)?, path));
    }
    if url.contains("://") {
        return Err(ONLY_HTTPS_OR_SSH.to_string());
    }
    // `[utente@]host:percorso`. I due punti prima della chiocciola separano utente e password.
    if url.split_once('@').is_some_and(|(user, _)| user.contains(':')) {
        return Err(HAS_CREDENTIALS.to_string());
    }
    let (authority, path) = url.split_once(':').ok_or(ONLY_HTTPS_OR_SSH)?;
    let host = without_user(authority)?;
    // Una lettera sola e' l'unita' di un percorso Windows (`C:/progetto`).
    if host.len() < 2 {
        return Err(ONLY_HTTPS_OR_SSH.to_string());
    }
    Ok((Scheme::Ssh, host, path))
}

/// Toglie l'utente SSH (`git@`), che non e' un segreto; una password si'.
fn without_user(authority: &str) -> Result<&str, String> {
    let Some((user, host)) = authority.rsplit_once('@') else { return Ok(authority) };
    if user.contains(':') {
        return Err(HAS_CREDENTIALS.to_string());
    }
    let valid = !user.is_empty()
        && !user.starts_with('-')
        && user.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if valid {
        Ok(host)
    } else {
        Err(ONLY_HTTPS_OR_SSH.to_string())
    }
}

fn without_port(authority: &str) -> Result<&str, String> {
    match authority.split_once(':') {
        None => Ok(authority),
        Some((host, port)) if port.parse::<u16>().is_ok() => Ok(host),
        Some(_) => Err(ONLY_HTTPS_OR_SSH.to_string()),
    }
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with(['-', '.'])
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

/// Un testo da mostrare senza credenziali: toglie `utente:password@` dagli indirizzi con `://`. L'utente
/// di un indirizzo SSH (`git@host:...`) resta.
pub(super) fn without_credentials(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("://") {
        let (before, after) = rest.split_at(start + "://".len());
        shown.push_str(before);
        let end = after.find(|c: char| c == '/' || c.is_whitespace() || c == '\'' || c == '"').unwrap_or(after.len());
        let authority = &after[..end];
        shown.push_str(authority.rsplit_once('@').map_or(authority, |(_, host)| host));
        rest = &after[end..];
    }
    shown.push_str(rest);
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn github(url: &str) -> Option<String> {
        RemoteAddress::parse(url).unwrap().github.map(|r| r.full_name())
    }

    #[test]
    fn https_and_ssh_addresses_of_github_name_the_repository() {
        for url in [
            "https://github.com/octo/my.app.git",
            " https://github.com/octo/my.app/ ",
            "HTTPS://GitHub.com/octo/my.app",
            "git@github.com:octo/my.app.git",
            "ssh://git@github.com/octo/my.app.git",
            "ssh://git@ssh.github.com:443/octo/my.app.git",
        ] {
            assert_eq!(github(url).as_deref(), Some("octo/my.app"), "{url}");
        }
    }

    #[test]
    fn other_hosts_and_ssh_aliases_are_accepted_without_a_github_repository() {
        for url in [
            "https://gitlab.com/group/sub/app.git",
            "https://git.example.com:8443/app.git",
            "ssh://git@git.example.com:2222/srv/app.git",
            "github-work:octo/app.git",
            "git@host:/srv/git/app.git",
        ] {
            assert_eq!(github(url), None, "{url}");
        }
    }

    #[test]
    fn only_https_on_github_uses_the_token_of_an_account() {
        let uses = |url| RemoteAddress::parse(url).unwrap().uses_account_token();
        assert!(uses("https://github.com/octo/app.git"));
        assert!(!uses("git@github.com:octo/app.git"));
        assert!(!uses("https://gitlab.com/octo/app.git"));
    }

    #[test]
    fn credentials_in_the_address_are_refused_with_an_explanation_that_does_not_repeat_them() {
        for url in [
            "https://ghp_secret@github.com/octo/app.git",
            "https://octo:ghp_secret@github.com/octo/app.git",
            "https://octo@github.com/octo/app.git",
            "ssh://git:ghp_secret@github.com/octo/app.git",
            "git:ghp_secret@github.com:octo/app.git",
        ] {
            let error = RemoteAddress::parse(url).unwrap_err();
            assert_eq!(error, HAS_CREDENTIALS, "{url}");
            assert!(!error.contains("ghp_secret"));
        }
    }

    #[test]
    fn options_other_protocols_and_local_paths_are_refused() {
        let long = format!("https://example.com/{}", "a".repeat(MAX_ADDRESS_CHARS));
        for url in [
            "--upload-pack=calc",
            "-oProxyCommand=calc",
            "ext::sh -c calc",
            "ext::calc",
            "http://github.com/octo/app.git",
            "git://github.com/octo/app.git",
            "file:///srv/app.git",
            "C:/progetti/app",
            r"C:\progetti\app",
            r"\\server\share\app",
            "/srv/app.git",
            "../app",
            "app",
            "https://",
            "https://github.com",
            "https://-oops/octo/app",
            "ssh://-oProxyCommand=calc/app",
            "ssh://-x@host/app",
            "git@-host:app",
            "git@host:-app",
            "https://example.com:port/app",
            "https://example.com/a/../b",
            "https://example.com/app?token=x",
            "https://example.com/app#x",
            "https://example.com/a b",
            "https://example.com/a\nb",
            &long,
        ] {
            assert_eq!(RemoteAddress::parse(url).unwrap_err(), ONLY_HTTPS_OR_SSH, "{url:?}");
        }
        assert!(RemoteAddress::parse("  ").is_err());
    }

    #[test]
    fn a_github_page_that_is_not_a_repository_is_refused() {
        for url in [
            "https://github.com/octo",
            "https://github.com/octo/app/tree/main",
            "git@github.com:app.git",
            "https://github.com/octo/pro%20getto",
        ] {
            assert_eq!(RemoteAddress::parse(url).unwrap_err(), NOT_A_GITHUB_REPOSITORY, "{url}");
        }
    }

    #[test]
    fn owner_and_name_cannot_become_options_or_paths() {
        let repo = GithubRepo::parse(" octo ", " my-app ").unwrap();
        assert_eq!(repo.https_address(), "https://github.com/octo/my-app.git");
        for (owner, name) in [
            ("", "app"),
            ("--public", "app"),
            ("oc to", "app"),
            ("octo/x", "app"),
            ("octo", ""),
            ("octo", ".."),
            ("octo", "a/b"),
            ("octo", "a b"),
            ("octo", "è"),
            ("octo", "app.git"),
            ("octo", &"a".repeat(MAX_NAME_CHARS + 1)),
        ] {
            assert!(GithubRepo::parse(owner, name).is_err(), "{owner}/{name}");
        }
    }

    #[test]
    fn shown_texts_lose_the_credentials_and_keep_the_rest() {
        for (text, shown) in [
            ("https://octo:ghp_x@github.com/octo/app.git", "https://github.com/octo/app.git"),
            (
                "fatal: unable to access 'https://ghp_x@github.com/a/': no, see https://b@c",
                "fatal: unable to access 'https://github.com/a/': no, see https://c",
            ),
            ("git@github.com:octo/app.git", "git@github.com:octo/app.git"),
            ("https://example.com/@scope/app", "https://example.com/@scope/app"),
            ("nessun indirizzo", "nessun indirizzo"),
        ] {
            assert_eq!(without_credentials(text), shown);
        }
    }
}
