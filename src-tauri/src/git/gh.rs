//! Pull request di un repository lette con GitHub CLI (`gh pr list`), in sola
//! lettura. `GhRunner` e' il confine con il processo (sostituibile nei test);
//! qui si distinguono gli esiti che l'utente deve risolvere (gh assente, non
//! autenticato, nessun remote GitHub) dagli errori veri.

use super::dto::{GitPullRequestFilter, GitPullRequestsResult};
use super::pull_requests::{parse_pull_requests, GH_JSON_FIELDS};
use super::runner::{failure, GitRunner, RepoRunner};
use crate::automation::{GitOut, OutputCap};

const GH_PROGRAM: &str = "gh";
/// Pull request richieste a ogni elenco.
const PR_LIMIT: &str = "50";
/// Con 50 pull request e i loro controlli il JSON puo' pesare qualche MB.
const PR_OUTPUT_BYTES: usize = 8 * 1024 * 1024;

/// Errore di avvio per "programma non trovato" (ENOENT / ERROR_FILE_NOT_FOUND).
const SPAWN_NOT_FOUND: &str = "(os error 2)";
/// `gh` assente nella distro. In WSL ogni programma parte da `env` (gia' con i
/// messaggi in inglese): GNU `env: 'gh': No such file or directory`, BusyBox
/// `env: can't execute 'gh': No such file or directory`; poi le shell.
const MISSING_IN_DISTRO: [&str; 3] = ["'gh': no such file or directory", "gh: command not found", "gh: not found"];
/// Nessun remote che punti a un host GitHub (da controllare prima dell'autenticazione:
/// il messaggio suggerisce anch'esso `gh auth login`).
const NO_REMOTE: [&str; 3] = ["none of the git remotes", "no git remotes found", "not a git repository"];
const NOT_AUTHENTICATED: [&str; 5] =
    ["gh auth login", "gh_token", "http 401", "not logged in", "authentication required"];

/// Esecuzione di `gh` nella cartella di un repository.
pub trait GhRunner {
    /// `Err` solo se `gh` non parte (o scade); un'uscita con errore e' un `GitOut` con `ok == false`.
    fn run(&self, args: &[&str]) -> Result<GitOut, String>;

    /// La cartella del repository esiste?
    fn dir_exists(&self) -> bool;
}

impl GhRunner for RepoRunner {
    fn run(&self, args: &[&str]) -> Result<GitOut, String> {
        self.run_program(GH_PROGRAM, args, OutputCap::head(PR_OUTPUT_BYTES))
    }

    fn dir_exists(&self) -> bool {
        GitRunner::dir_exists(self)
    }
}

/// Le pull request del repository nello stato richiesto (senza il collegamento ai task).
pub(super) fn pull_requests(
    runner: &dyn GhRunner,
    state: GitPullRequestFilter,
) -> Result<GitPullRequestsResult, String> {
    if !runner.dir_exists() {
        return Ok(GitPullRequestsResult::NoGithubRemote);
    }
    let args = ["pr", "list", "--state", state_arg(state), "--limit", PR_LIMIT, "--json", GH_JSON_FIELDS];
    let out = match runner.run(&args) {
        Ok(out) => out,
        Err(e) if e.contains(SPAWN_NOT_FOUND) => return Ok(GitPullRequestsResult::GhMissing),
        Err(e) => return Err(e),
    };
    if out.ok {
        return Ok(GitPullRequestsResult::Ok { pull_requests: parse_pull_requests(&out.stdout)? });
    }
    unavailable(&out.stderr).ok_or_else(|| failure("gh pr list", &out))
}

fn state_arg(state: GitPullRequestFilter) -> &'static str {
    match state {
        GitPullRequestFilter::Open => "open",
        GitPullRequestFilter::Merged => "merged",
        GitPullRequestFilter::Closed => "closed",
        GitPullRequestFilter::All => "all",
    }
}

/// L'esito tipizzato di un `gh` fallito per una condizione dell'ambiente.
fn unavailable(stderr: &str) -> Option<GitPullRequestsResult> {
    let text = stderr.to_lowercase();
    let has = |markers: &[&str]| markers.iter().any(|m| text.contains(m));
    if has(&MISSING_IN_DISTRO) {
        Some(GitPullRequestsResult::GhMissing)
    } else if has(&NO_REMOTE) {
        Some(GitPullRequestsResult::NoGithubRemote)
    } else if has(&NOT_AUTHENTICATED) {
        Some(GitPullRequestsResult::GhNotAuthenticated)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeGh {
        reply: Result<GitOut, String>,
        dir_exists: bool,
        calls: RefCell<Vec<Vec<String>>>,
    }

    impl FakeGh {
        fn replying(reply: Result<GitOut, String>) -> Self {
            Self { reply, dir_exists: true, calls: RefCell::new(Vec::new()) }
        }

        fn stdout(stdout: &str) -> Self {
            Self::replying(Ok(GitOut { ok: true, stdout: stdout.into(), stderr: String::new(), truncated: false }))
        }

        fn failing(stderr: &str) -> Self {
            Self::replying(Ok(GitOut { ok: false, stdout: String::new(), stderr: stderr.into(), truncated: false }))
        }
    }

    impl GhRunner for FakeGh {
        fn run(&self, args: &[&str]) -> Result<GitOut, String> {
            self.calls.borrow_mut().push(args.iter().map(|a| a.to_string()).collect());
            self.reply.clone()
        }

        fn dir_exists(&self) -> bool {
            self.dir_exists
        }
    }

    fn list(gh: &FakeGh) -> Result<GitPullRequestsResult, String> {
        pull_requests(gh, GitPullRequestFilter::Open)
    }

    #[test]
    fn lists_with_the_requested_state_limit_and_fields() {
        let gh = FakeGh::stdout("[]");
        pull_requests(&gh, GitPullRequestFilter::Merged).unwrap();
        let calls = gh.calls.borrow();
        let args: Vec<&str> = calls[0].iter().map(String::as_str).collect();
        assert_eq!(&args[..7], ["pr", "list", "--state", "merged", "--limit", "50", "--json"]);
        assert_eq!(args[7], GH_JSON_FIELDS);
        assert_eq!(args.len(), 8, "sola lettura: nessun altro argomento");
    }

    #[test]
    fn every_filter_maps_to_a_gh_state() {
        assert_eq!(state_arg(GitPullRequestFilter::Open), "open");
        assert_eq!(state_arg(GitPullRequestFilter::Merged), "merged");
        assert_eq!(state_arg(GitPullRequestFilter::Closed), "closed");
        assert_eq!(state_arg(GitPullRequestFilter::All), "all");
    }

    #[test]
    fn a_successful_listing_is_parsed() {
        let gh = FakeGh::stdout(
            r#"[{"number": 3, "title": "T", "state": "OPEN", "url": "u", "headRefName": "task/a", "baseRefName": "main"}]"#,
        );
        let GitPullRequestsResult::Ok { pull_requests } = list(&gh).unwrap() else { panic!("atteso Ok") };
        assert_eq!(pull_requests.len(), 1);
        assert_eq!(pull_requests[0].number, 3);
    }

    #[test]
    fn unreadable_output_is_an_error_not_an_empty_list() {
        assert!(list(&FakeGh::stdout("<html>")).is_err());
    }

    #[test]
    fn a_missing_folder_has_no_github_remote() {
        let mut gh = FakeGh::stdout("[]");
        gh.dir_exists = false;
        assert_eq!(list(&gh).unwrap(), GitPullRequestsResult::NoGithubRemote);
        assert!(gh.calls.borrow().is_empty());
    }

    #[test]
    fn gh_not_installed_is_gh_missing_on_windows_and_in_wsl() {
        let spawn = FakeGh::replying(Err("gh pr list: Impossibile trovare il file specificato. (os error 2)".into()));
        assert_eq!(list(&spawn).unwrap(), GitPullRequestsResult::GhMissing);
        // Il messaggio reale di GNU `env` (exit 127) quando `gh` non e' nella distro.
        let wsl = FakeGh::failing("env: 'gh': No such file or directory\n");
        assert_eq!(list(&wsl).unwrap(), GitPullRequestsResult::GhMissing);
        let busybox = FakeGh::failing("env: can't execute 'gh': No such file or directory");
        assert_eq!(list(&busybox).unwrap(), GitPullRequestsResult::GhMissing);
        let shell = FakeGh::failing("bash: gh: command not found");
        assert_eq!(list(&shell).unwrap(), GitPullRequestsResult::GhMissing);
    }

    #[test]
    fn gh_not_logged_in_is_not_authenticated() {
        let login = "To get started with GitHub CLI, please run:  gh auth login\n\
                     Alternatively, populate the GH_TOKEN environment variable";
        assert_eq!(list(&FakeGh::failing(login)).unwrap(), GitPullRequestsResult::GhNotAuthenticated);
        let expired = FakeGh::failing("HTTP 401: Bad credentials (https://api.github.com/graphql)");
        assert_eq!(list(&expired).unwrap(), GitPullRequestsResult::GhNotAuthenticated);
    }

    #[test]
    fn a_repository_without_a_github_remote_is_told_apart_from_auth() {
        // Questo messaggio di gh cita anch'esso `gh auth login`.
        let stderr = "none of the git remotes configured for this repository point to a known GitHub host. \
                      To tell gh about a new GitHub host, please use `gh auth login`";
        assert_eq!(list(&FakeGh::failing(stderr)).unwrap(), GitPullRequestsResult::NoGithubRemote);
        let none = FakeGh::failing("no git remotes found");
        assert_eq!(list(&none).unwrap(), GitPullRequestsResult::NoGithubRemote);
        let not_repo = FakeGh::failing("fatal: not a git repository (or any of the parent directories): .git");
        assert_eq!(list(&not_repo).unwrap(), GitPullRequestsResult::NoGithubRemote);
    }

    #[test]
    fn other_failures_stay_errors_with_the_gh_message() {
        let err = list(&FakeGh::failing("GraphQL: Resource not accessible")).unwrap_err();
        assert_eq!(err, "gh pr list: GraphQL: Resource not accessible");
    }

    #[test]
    fn a_timeout_is_an_error() {
        let gh = FakeGh::replying(Err("gh pr list: timed out after 30 s".into()));
        assert!(list(&gh).unwrap_err().contains("timed out"));
    }
}
