//! Come si presenta una cartella prima di collegarla: il suo repository e il suo `origin`.

use super::address::without_credentials;
use super::failure::{git_failure, git_not_run};
use crate::automation::OutputCap;
use crate::git::runner::{GitRunner, NOT_A_REPO_MARKER};

pub(super) const FOLDER_MISSING: &str = "la cartella non esiste più";
/// Un `.git` che git non riconosce: crearne uno nuovo al suo posto perderebbe la storia.
pub(super) const BROKEN_GIT: &str =
    "la cartella contiene un .git che Git non riconosce: sistemalo a mano prima di collegarla";
const BARE: &str = "è un repository bare, senza cartella di lavoro: collegalo a mano";
const MANY_ADDRESSES: &str =
    "origin ha più indirizzi o un indirizzo di push separato: cambialo a mano con git remote set-url";
const ORIGIN_URL: &str = "remote.origin.url";
const ORIGIN_KEYS: &str = r"^remote\.origin\.(url|pushurl)$";
const INSPECT_OUTPUT_BYTES: usize = 64 * 1024;

/// Il repository di una cartella.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RepoInfo {
    /// Indirizzo di `origin`, senza credenziali.
    pub origin: Option<String>,
    /// Perche' non si puo' cambiare il collegamento.
    pub locked: Option<String>,
}

/// Il repository in cui sta la cartella; `None` se git dice che non ce n'e' uno.
pub(super) fn inspect(git: &dyn GitRunner) -> Result<Option<RepoInfo>, String> {
    if !git.dir_exists() {
        return Err(FOLDER_MISSING.to_string());
    }
    let cap = OutputCap::head(INSPECT_OUTPUT_BYTES);
    let read = |args: &[&str]| git.run(args, cap).map_err(|e| git_not_run(&e));
    let place = read(&["rev-parse", "--is-bare-repository", "--show-prefix"])?;
    if !place.ok {
        let outside = place.stderr.contains(NOT_A_REPO_MARKER);
        return if outside { Ok(None) } else { Err(git_failure("lettura del repository", &place)) };
    }
    let mut lines = place.stdout.lines();
    let bare = lines.next() == Some("true");
    let inside = lines.next().is_some_and(|prefix| !prefix.is_empty());

    let remote = read(&["config", "-z", "--get-regexp", ORIGIN_KEYS])?;
    // Nessuna delle due chiavi: git esce con errore senza scrivere nulla.
    if !remote.ok && !remote.stderr.trim().is_empty() {
        return Err(git_failure("lettura di origin", &remote));
    }
    let addresses: Vec<(&str, &str)> = remote.stdout.split('\0').filter_map(|r| r.split_once('\n')).collect();
    let origin = addresses.iter().find(|(key, _)| *key == ORIGIN_URL).map(|(_, url)| without_credentials(url));

    let locked = if inside {
        let top = read(&["rev-parse", "--show-toplevel"])?;
        Some(format!("la cartella sta dentro il repository {}: collegalo da lì", top.stdout.trim()))
    } else if bare {
        Some(BARE.to_string())
    } else if addresses.len() > 1 {
        Some(MANY_ADDRESSES.to_string())
    } else {
        None
    };
    Ok(Some(RepoInfo { origin, locked }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::{config_output, FakeRunner};

    const PLACE: [&str; 3] = ["rev-parse", "--is-bare-repository", "--show-prefix"];
    const ORIGIN: [&str; 3] = ["config", "-z", "--get-regexp"];

    fn repo(place: &str, origin: &[(&str, &str)]) -> RepoInfo {
        let git = FakeRunner::new()
            .on(&PLACE, place)
            .on(&ORIGIN, &config_output(origin))
            .on(&["rev-parse", "--show-toplevel"], "C:/mono\n");
        inspect(&git).unwrap().unwrap()
    }

    #[test]
    fn a_folder_is_linked_without_origin_or_without_git() {
        let linked = repo("false\n\n", &[("remote.origin.url", "git@github.com:octo/app.git")]);
        assert_eq!(linked, RepoInfo { origin: Some("git@github.com:octo/app.git".into()), locked: None });

        let no_origin = FakeRunner::new().on(&PLACE, "false\n\n").on_fail(&ORIGIN, "");
        assert_eq!(inspect(&no_origin).unwrap(), Some(RepoInfo { origin: None, locked: None }));

        let plain = FakeRunner::new().on_fail(&PLACE, "fatal: not a git repository (or any of the parent directories)");
        assert_eq!(inspect(&plain).unwrap(), None);
    }

    #[test]
    fn the_credentials_saved_in_origin_are_not_shown() {
        let linked = repo("false\n\n", &[("remote.origin.url", "https://octo:ghp_secret@github.com/octo/app.git")]);
        assert_eq!(linked.origin.as_deref(), Some("https://github.com/octo/app.git"));
    }

    #[test]
    fn a_subfolder_a_bare_repository_and_several_addresses_are_locked() {
        let one = [("remote.origin.url", "https://example.com/a.git")];
        assert!(repo("false\nsub/\n", &one).locked.unwrap().contains("C:/mono"));
        assert_eq!(repo("true\n\n", &one).locked.as_deref(), Some(BARE));
        let push = [one[0], ("remote.origin.pushurl", "https://example.com/b.git")];
        assert_eq!(repo("false\n\n", &push).locked.as_deref(), Some(MANY_ADDRESSES));
    }

    #[test]
    fn a_folder_git_refuses_or_cannot_read_is_an_error_and_never_a_folder_without_git() {
        let unsafe_dir = FakeRunner::new().on_fail(&PLACE, "fatal: detected dubious ownership in repository at 'C:/x'");
        assert!(inspect(&unsafe_dir).unwrap_err().contains("dubious ownership"));
        assert_eq!(inspect(&FakeRunner::new().without_dir()).unwrap_err(), FOLDER_MISSING);
    }
}
