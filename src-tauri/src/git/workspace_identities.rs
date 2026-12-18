//! Le identita' git di un workspace: quella della root o, se la root non e' un repository, quelle dei
//! repository rilevati nelle sue sottocartelle.

use super::dto::GitIdentity;
use super::gh::GhRunner;
use super::gh_accounts::GhAccounts;
use super::identity::{configured_identity, resolve, ConfiguredIdentity};
use super::runner::{GitRunner, RepoRunner};
use crate::automation::{Host, TauriHost};
use crate::board::repo_key;
use crate::platform::Target;
use crate::workspaces::Workspace;

/// Il workspace visto da qui: processi e disco dietro un trait, sostituibile nei test.
pub(super) trait IdentitySource {
    fn target(&self) -> Result<Target, String>;
    /// `git` nella root (`None`) o in un repository.
    fn git(&self, repo: Option<&str>) -> Box<dyn GitRunner + '_>;
    fn gh(&self) -> Box<dyn GhRunner + '_>;
    /// I repository rilevati nel workspace (`"."` e' la root stessa).
    fn detected_repos(&self) -> Result<Vec<String>, String>;
}

/// Il workspace vero.
pub(super) struct WorkspaceSource {
    pub ws: Workspace,
    pub host: TauriHost,
}

impl IdentitySource for WorkspaceSource {
    fn target(&self) -> Result<Target, String> {
        self.ws.target()
    }

    fn git(&self, repo: Option<&str>) -> Box<dyn GitRunner + '_> {
        Box::new(RepoRunner::new(self.ws.clone(), repo))
    }

    fn gh(&self) -> Box<dyn GhRunner + '_> {
        Box::new(RepoRunner::new(self.ws.clone(), None))
    }

    fn detected_repos(&self) -> Result<Vec<String>, String> {
        self.host.list_repos(&self.ws)
    }
}

/// Le identita' dei repository del workspace; quelli che non ne hanno una non compaiono.
pub(super) fn workspace_identities(
    workspace: &dyn IdentitySource,
    accounts: &GhAccounts,
) -> Result<Vec<GitIdentity>, String> {
    let target = workspace.target()?;
    let identity_of = |repo: Option<&str>, configured: ConfiguredIdentity| {
        let (name, source) = resolve(&configured, || accounts.logins(&target, &*workspace.gh()))?;
        Some(GitIdentity { repo: repo_key(repo), name, source })
    };
    let root = workspace.git(None);
    if !root.dir_exists() {
        return Ok(Vec::new());
    }
    if let Some(configured) = configured_identity(&*root)? {
        return Ok(identity_of(None, configured).into_iter().collect());
    }

    let root_key = repo_key(None);
    let repos: Vec<String> = workspace.detected_repos()?.into_iter().filter(|r| *r != root_key).collect();
    let mut identities = Vec::new();
    let mut errors = Vec::new();
    for repo in &repos {
        match configured_identity(&*workspace.git(Some(repo))) {
            Ok(configured) => identities.extend(configured.and_then(|c| identity_of(Some(repo), c))),
            Err(e) => {
                log::warn!("identita' git del repository {repo} non letta: {e}");
                errors.push(e);
            }
        }
    }
    // Un repository illeggibile non nasconde gli altri; se lo sono tutti non si sa nulla del workspace.
    match errors.pop() {
        Some(e) if errors.len() + 1 == repos.len() => Err(e),
        _ => Ok(identities),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::dto::GitIdentitySource;
    use crate::git::testing::{config_output, gh_hosts, FakeGh, FakeRunner};
    use std::collections::HashMap;
    use std::time::Duration;

    const NOT_A_REPO: &str = "fatal: not a git repository (or any of the parent directories): .git";

    struct FakeSource {
        target: Target,
        root: FakeRunner,
        repos: HashMap<&'static str, FakeRunner>,
        detected: Result<Vec<String>, String>,
        gh: FakeGh,
    }

    impl FakeSource {
        fn new(root: FakeRunner) -> Self {
            let detected = Err("rilevamento inatteso".to_string());
            Self { target: Target::Windows, root, repos: HashMap::new(), detected, gh: FakeGh::stdout(&gh_hosts(&[])) }
        }

        /// Una cartella che non e' un repository, con i repository `repos` nelle sottocartelle.
        fn folder_with(repos: Vec<(&'static str, FakeRunner)>) -> Self {
            let mut source = Self::new(plain_folder());
            source.detected = Ok(repos.iter().map(|(name, _)| name.to_string()).collect());
            source.repos = repos.into_iter().collect();
            source
        }

        fn in_distro(mut self, distro: &str, gh: FakeGh) -> Self {
            self.target = Target::Wsl { distro: distro.to_string() };
            self.gh = gh;
            self
        }
    }

    impl IdentitySource for FakeSource {
        fn target(&self) -> Result<Target, String> {
            Ok(self.target.clone())
        }

        fn git(&self, repo: Option<&str>) -> Box<dyn GitRunner + '_> {
            Box::new(repo.map_or(&self.root, |r| &self.repos[r]))
        }

        fn gh(&self) -> Box<dyn GhRunner + '_> {
            Box::new(&self.gh)
        }

        fn detected_repos(&self) -> Result<Vec<String>, String> {
            self.detected.clone()
        }
    }

    fn repository(entries: &[(&str, &str)]) -> FakeRunner {
        FakeRunner::new().on(&["rev-parse"], ".git\n").on(&["config"], &config_output(entries))
    }

    /// Fuori da un repository `git config` risponde comunque, con l'identita' globale.
    fn plain_folder() -> FakeRunner {
        FakeRunner::new()
            .on_fail(&["rev-parse"], NOT_A_REPO)
            .on(&["config"], &config_output(&[("github.user", "octo-global")]))
    }

    fn unreadable() -> FakeRunner {
        FakeRunner::new().on_fail(&["rev-parse"], "fatal: detected dubious ownership in repository")
    }

    fn accounts() -> GhAccounts {
        GhAccounts::new(Duration::from_secs(3600))
    }

    fn read(source: &FakeSource) -> Result<Vec<GitIdentity>, String> {
        workspace_identities(source, &accounts())
    }

    fn identity(repo: &str, name: &str, source: GitIdentitySource) -> GitIdentity {
        GitIdentity { repo: repo.into(), name: name.into(), source }
    }

    #[test]
    fn a_root_repository_has_its_own_identity_and_needs_no_detection() {
        let source = FakeSource::new(repository(&[("github.user", "octo")]));
        assert_eq!(read(&source).unwrap(), [identity(".", "octo", GitIdentitySource::GithubUser)]);
        assert!(read(&FakeSource::new(repository(&[]))).unwrap().is_empty());
    }

    #[test]
    fn a_folder_without_repositories_has_no_identity() {
        assert!(read(&FakeSource::folder_with(Vec::new())).unwrap().is_empty());
        assert!(read(&FakeSource::new(FakeRunner::new().without_dir())).unwrap().is_empty());
    }

    #[test]
    fn a_folder_with_several_repositories_has_the_identity_of_each() {
        let source = FakeSource::folder_with(vec![
            ("api", repository(&[("user.email", "7+octo-work@users.noreply.github.com")])),
            ("docs", repository(&[])),
            ("web", repository(&[("user.name", "Octo Cat")])),
        ]);
        let expected = [
            identity("api", "octo-work", GitIdentitySource::NoreplyEmail),
            identity("web", "Octo Cat", GitIdentitySource::UserName),
        ];
        assert_eq!(read(&source).unwrap(), expected);
    }

    #[test]
    fn a_broken_root_marker_and_a_folder_that_is_no_longer_a_repository_are_skipped() {
        let mut source =
            FakeSource::folder_with(vec![("api", repository(&[("github.user", "octo")])), ("old", plain_folder())]);
        source.detected = Ok(vec![".".into(), "api".into(), "old".into()]);
        assert_eq!(read(&source).unwrap(), [identity("api", "octo", GitIdentitySource::GithubUser)]);
    }

    #[test]
    fn an_unreadable_repository_does_not_hide_the_others() {
        let source =
            FakeSource::folder_with(vec![("api", unreadable()), ("web", repository(&[("github.user", "octo")]))]);
        assert_eq!(read(&source).unwrap(), [identity("web", "octo", GitIdentitySource::GithubUser)]);
        let all = FakeSource::folder_with(vec![("api", unreadable()), ("web", unreadable())]);
        assert!(read(&all).unwrap_err().contains("dubious ownership"));
        assert!(read(&FakeSource::new(unreadable())).is_err());
    }

    #[test]
    fn a_failed_detection_is_an_error_not_an_absent_user() {
        let mut source = FakeSource::folder_with(Vec::new());
        source.detected = Err("wsl down".into());
        assert_eq!(read(&source).unwrap_err(), "wsl down");
    }

    #[test]
    fn a_wsl_workspace_uses_the_accounts_of_its_distro() {
        let accounts = accounts();
        let named = || FakeSource::new(repository(&[("user.name", "octo-wsl")]));
        let ubuntu = || named().in_distro("Ubuntu", FakeGh::stdout(&gh_hosts(&["Octo-WSL"])));
        let (first, second, windows) = (ubuntu(), ubuntu(), named());
        let verified = [identity(".", "Octo-WSL", GitIdentitySource::GhAccount)];
        assert_eq!(workspace_identities(&first, &accounts).unwrap(), verified);
        assert_eq!(workspace_identities(&second, &accounts).unwrap(), verified);
        assert!(second.gh.calls.borrow().is_empty(), "gh si legge una volta per distro, non per workspace");
        let unverified = [identity(".", "octo-wsl", GitIdentitySource::UserName)];
        assert_eq!(workspace_identities(&windows, &accounts).unwrap(), unverified);
    }

    #[test]
    fn without_gh_the_name_is_shown_as_an_unverified_identity() {
        let missing = FakeGh::failing("env: 'gh': No such file or directory");
        let source = FakeSource::new(repository(&[("user.name", "octo")])).in_distro("Ubuntu", missing);
        assert_eq!(read(&source).unwrap(), [identity(".", "octo", GitIdentitySource::UserName)]);
    }
}
