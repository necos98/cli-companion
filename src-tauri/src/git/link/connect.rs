//! Il collegamento di una cartella a un repository remoto.
//!
//! Prima si controlla tutto (cartella, indirizzo, conferma, accesso), poi si scrive. Nessun comando
//! tocca i file dell'utente: niente checkout, reset, commit o push.

use super::address::{GithubRepo, RemoteAddress};
use super::credentials::save_account;
use super::dto::{GitLinkNotice, GitLinkOutcome, GitLinkRequest, GitLinkTarget};
use super::env::{LinkEnv, QUICK, TRANSFER};
use super::failure::{git_failure, git_not_run, CANCELLED};
use super::github::{can_push, create, Creation, NewRepository};
use super::inspect::{inspect, RepoInfo, BROKEN_GIT};
use super::remote::{read_remote, RemoteHistory};
use super::staging::link_new_folder;
use crate::git::gh_login::is_account;

/// Cio' che l'utente ha chiesto, validato.
struct Wanted {
    address: RemoteAddress,
    account: Option<String>,
    /// Il repository va creato.
    new: Option<NewOnGithub>,
}

struct NewOnGithub {
    repo: GithubRepo,
    private: bool,
}

impl Wanted {
    fn parse(target: &GitLinkTarget) -> Result<Self, String> {
        let (address, account, new) = match target {
            GitLinkTarget::Existing { address, account } => (RemoteAddress::parse(address)?, account.clone(), None),
            GitLinkTarget::Create { account, owner, name, private } => {
                let repo = GithubRepo::parse(owner, name)?;
                let new = NewOnGithub { repo: repo.clone(), private: *private };
                (RemoteAddress::of_github(repo), Some(account.clone()), Some(new))
            }
        };
        if account.as_deref().is_some_and(|login| !is_account(login)) {
            return Err(INVALID_ACCOUNT.to_string());
        }
        Ok(Self { address, account, new })
    }
}

pub(super) const INVALID_ACCOUNT: &str = "l'account GitHub scelto non è valido";

/// Un collegamento pronto da scrivere: accesso verificato.
#[derive(Clone, Copy)]
pub(super) struct Link<'a> {
    pub env: &'a dyn LinkEnv,
    pub dir: &'a str,
    pub address: &'a RemoteAddress,
    pub account: Option<&'a str>,
    pub history: &'a RemoteHistory,
}

/// Collega la cartella `dir` come chiede `request`. `contains_repos`: le sue sottocartelle sono
/// repository (conta solo se la cartella non ha Git).
pub(super) fn connect(
    env: &dyn LinkEnv,
    dir: &str,
    contains_repos: bool,
    request: &GitLinkRequest,
) -> Result<GitLinkOutcome, String> {
    let outcome = checked_connect(env, dir, contains_repos, request);
    // Un comando fermato a meta' fallisce nei modi piu' vari: all'utente si dice che cosa ha fatto lui.
    outcome.map_err(|e| if env.cancelled() && !e.contains(CANCELLED) { CANCELLED.to_string() } else { e })
}

fn checked_connect(
    env: &dyn LinkEnv,
    dir: &str,
    contains_repos: bool,
    request: &GitLinkRequest,
) -> Result<GitLinkOutcome, String> {
    let Wanted { address, account, new } = Wanted::parse(&request.target)?;
    let account = account.as_deref();
    let repository = inspect(&*env.reader(dir))?;
    check_folder(env, dir, contains_repos, repository.as_ref())?;
    let replaces = check_replacement(repository.as_ref(), &address, request.replace.as_deref())?;

    let creation = match (&new, account) {
        (Some(NewOnGithub { repo, private }), Some(account)) => {
            Some(create(env, &NewRepository { account, repo, private: *private })?)
        }
        _ => None,
    };
    // L'`origin` da sostituire e le sue impostazioni non devono entrare nella prova di quello nuovo.
    let probe_dir = if replaces { env.neutral_dir() } else { dir.to_string() };
    let linked = read_remote(env, &probe_dir, &address, account).and_then(|history| {
        if creation == Some(Creation::Found) && history != RemoteHistory::Empty {
            return Err(format!(
                "{} esiste già e non è vuoto: scegli un altro nome, o collegalo come repository esistente",
                address.url
            ));
        }
        ensure_not_cancelled(env)?;
        let link = Link { env, dir, address: &address, account, history: &history };
        match &repository {
            None => link_new_folder(&link),
            Some(info) => link_repository(&link, info),
        }
    });
    let mut notices = linked.map_err(|e| match creation {
        Some(Creation::Created) => {
            let why = if env.cancelled() { CANCELLED } else { &e };
            format!("{} è stato creato, ma non collegato: {why}. Riprovando si usa quello già creato", address.url)
        }
        _ => e,
    })?;
    match creation {
        Some(Creation::Found) => notices.push(GitLinkNotice::AlreadyCreated),
        None if can_push(env, account, &address) == Some(false) => notices.push(GitLinkNotice::ReadOnlyAccount),
        _ => {}
    }
    Ok(GitLinkOutcome { origin: address.url, notices })
}

/// La cartella si puo' collegare senza toccare un repository altrui o rotto.
fn check_folder(
    env: &dyn LinkEnv,
    dir: &str,
    contains_repos: bool,
    repository: Option<&RepoInfo>,
) -> Result<(), String> {
    match repository {
        Some(info) => info.locked.clone().map_or(Ok(()), Err),
        None if env.exists(&env.join(dir, ".git")) => Err(BROKEN_GIT.to_string()),
        None if contains_repos => {
            Err("la cartella contiene già dei repository: collega quelli, uno per uno".to_string())
        }
        None => Ok(()),
    }
}

/// Se `origin` cambia indirizzo; errore se l'utente non ha confermato proprio quello che c'e' adesso.
fn check_replacement(
    repository: Option<&RepoInfo>,
    address: &RemoteAddress,
    confirmed: Option<&str>,
) -> Result<bool, String> {
    let Some(current) = repository.and_then(|r| r.origin.as_deref()).filter(|o| *o != address.url) else {
        return Ok(false);
    };
    if confirmed == Some(current) {
        Ok(true)
    } else {
        Err(format!("la cartella è già collegata a {current}: conferma il cambio e riprova"))
    }
}

/// Collega un repository che c'e' gia'. La storia locale resta com'e'.
fn link_repository(link: &Link, info: &RepoInfo) -> Result<Vec<GitLinkNotice>, String> {
    let Link { env, dir, address, account, history } = *link;
    save_account(env, dir, address, account)?;
    let action = if info.origin.is_some() { "set-url" } else { "add" };
    run(env, dir, "origin non salvato", &["remote", action, "origin", &address.url])?;
    let RemoteHistory::Branch(branch) = history else { return Ok(Vec::new()) };

    // Il collegamento e' fatto: senza la storia remota funziona lo stesso.
    if let Err(e) = fetch(env, dir).and_then(|()| set_remote_head(env, dir, branch)) {
        log::warn!("storia di {} non scaricata: {e}", address.url);
        return Ok(vec![GitLinkNotice::FetchFailed]);
    }
    let related = env.git(dir, &["merge-base", "HEAD", &remote_branch(branch)], QUICK).map_err(|e| git_not_run(&e))?;
    Ok(if related.ok { Vec::new() } else { vec![GitLinkNotice::SeparateHistory] })
}

pub(super) fn remote_branch(branch: &str) -> String {
    format!("refs/remotes/origin/{branch}")
}

pub(super) fn fetch(env: &dyn LinkEnv, dir: &str) -> Result<(), String> {
    let args = ["fetch", "--quiet", "--no-recurse-submodules", "origin"];
    run_within(env, dir, "storia del repository non scaricata", &args, TRANSFER)
}

/// `origin/HEAD`, come dopo un clone: l'app ne ricava il branch base.
pub(super) fn set_remote_head(env: &dyn LinkEnv, dir: &str, branch: &str) -> Result<(), String> {
    let args = ["symbolic-ref", "refs/remotes/origin/HEAD", &remote_branch(branch)];
    run(env, dir, "branch predefinito non salvato", &args)
}

/// Un comando git breve, di cui conta solo l'esito.
pub(super) fn run(env: &dyn LinkEnv, dir: &str, what: &str, args: &[&str]) -> Result<(), String> {
    run_within(env, dir, what, args, QUICK)
}

fn run_within(
    env: &dyn LinkEnv,
    dir: &str,
    what: &str,
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<(), String> {
    let out = env.git(dir, args, timeout).map_err(|e| git_not_run(&e))?;
    if out.ok {
        Ok(())
    } else {
        Err(git_failure(what, &out))
    }
}

pub(super) fn ensure_not_cancelled(env: &dyn LinkEnv) -> Result<(), String> {
    if env.cancelled() {
        Err(CANCELLED.to_string())
    } else {
        Ok(())
    }
}
