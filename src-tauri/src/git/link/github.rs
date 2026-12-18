//! GitHub letto e usato con `gh`: account, loro repository e proprietari, accesso, creazione.

use super::address::{GithubRepo, RemoteAddress};
use super::dto::{GhAccount, GhAccountList, GitAddressCheck, GitHubRepositories, GitHubRepository};
use super::env::LinkEnv;
use super::failure::{gh_failure, gh_not_run};
use crate::git::gh_errors::{is_missing, is_outdated, not_started};
use crate::git::gh_login::{is_account, GITHUB_HOST};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::HashMap;

/// Senza `--show-token`, che aggiungerebbe i token alla risposta.
const AUTH_STATUS: [&str; 4] = ["auth", "status", "--json", "hosts"];
const PAGE_SIZE: usize = 100;
/// Pagine di repository lette: oltre, l'elenco e' troncato e resta l'indirizzo da incollare.
const MAX_PAGES: usize = 5;
/// Account provati per trovare quello che accede a un repository.
const MAX_PROBED_ACCOUNTS: usize = 10;
const REPOSITORY_FIELDS: &str = "{full_name, private, archived, can_push: (.permissions.push // false)}";
/// La risposta di GitHub per un repository che non c'e' o che l'account non vede.
const NOT_FOUND: &str = "HTTP 404";

#[derive(Deserialize)]
struct AuthStatus {
    #[serde(default)]
    hosts: HashMap<String, Vec<HostAccount>>,
}

#[derive(Deserialize)]
struct HostAccount {
    #[serde(default)]
    login: String,
    #[serde(default)]
    active: bool,
}

/// Un repository come lo descrive l'API.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(super) struct RepositoryInfo {
    pub full_name: String,
    pub private: bool,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    pub can_push: bool,
}

/// Gli account di github.com, quello attivo per primo.
pub(super) fn accounts(env: &dyn LinkEnv) -> Result<GhAccountList, String> {
    let out = match env.gh(None, &AUTH_STATUS) {
        Ok(out) => out,
        Err(e) if not_started(&e) => return Ok(GhAccountList::GhMissing),
        Err(e) => return Err(gh_not_run(&e)),
    };
    // Un account scaduto o la rete assente fanno uscire `gh` con errore: conta cio' che ha risposto.
    if let Ok(status) = serde_json::from_str::<AuthStatus>(&out.stdout) {
        let mut accounts: Vec<GhAccount> = status
            .hosts
            .into_iter()
            .filter(|(host, _)| host == GITHUB_HOST)
            .flat_map(|(_, accounts)| accounts)
            .filter(|a| is_account(&a.login))
            .map(|a| GhAccount { login: a.login, active: a.active })
            .collect();
        accounts.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| a.login.cmp(&b.login)));
        if !accounts.is_empty() {
            return Ok(GhAccountList::Ok { accounts });
        }
    }
    Ok(if is_missing(&out.stderr) {
        GhAccountList::GhMissing
    } else if is_outdated(&out.stderr) {
        GhAccountList::GhOutdated
    } else {
        GhAccountList::GhNotAuthenticated
    })
}

/// Risposta dell'API; `None` se GitHub dice che non c'e'.
fn api<T: DeserializeOwned>(env: &dyn LinkEnv, account: &str, path: &str, filter: &str) -> Result<Option<T>, String> {
    let args = ["api", "--hostname", GITHUB_HOST, path, "--jq", filter];
    let out = env.gh(Some(account), &args).map_err(|e| gh_not_run(&e))?;
    if out.ok {
        let parsed = serde_json::from_str(&out.stdout);
        return parsed.map(Some).map_err(|e| format!("risposta di GitHub non riconosciuta: {e}"));
    }
    if out.stderr.contains(NOT_FOUND) {
        return Ok(None);
    }
    Err(gh_failure("GitHub non ha risposto", &out, account))
}

/// I repository a cui `account` accede, dal piu' recente; quelli archiviati non si possono usare.
pub(super) fn repositories(env: &dyn LinkEnv, account: &str) -> Result<GitHubRepositories, String> {
    let filter = format!("[.[] | {REPOSITORY_FIELDS}]");
    let mut repositories = Vec::new();
    for page in 1..=MAX_PAGES {
        let path = format!(
            "user/repos?per_page={PAGE_SIZE}&page={page}&sort=pushed&affiliation=owner,collaborator,organization_member"
        );
        let found: Vec<RepositoryInfo> = api(env, account, &path, &filter)?.unwrap_or_default();
        let last = found.len() < PAGE_SIZE;
        repositories.extend(found.into_iter().filter(|r| !r.archived).filter_map(to_dto));
        if last {
            return Ok(GitHubRepositories { repositories, truncated: false });
        }
    }
    Ok(GitHubRepositories { repositories, truncated: true })
}

fn to_dto(info: RepositoryInfo) -> Option<GitHubRepository> {
    let (owner, name) = info.full_name.split_once('/')?;
    let address = GithubRepo::parse(owner, name).ok()?.https_address();
    Some(GitHubRepository { address, private: info.private, can_push: info.can_push, full_name: info.full_name })
}

/// Chi puo' possedere un repository creato da `account`: lui stesso, poi le sue organizzazioni.
pub(super) fn owners(env: &dyn LinkEnv, account: &str) -> Result<Vec<String>, String> {
    let path = format!("user/orgs?per_page={PAGE_SIZE}");
    let mut organizations: Vec<String> = api(env, account, &path, "[.[].login]")?.unwrap_or_default();
    organizations.retain(|login| is_account(login));
    organizations.sort_by_key(|login| login.to_lowercase());
    organizations.insert(0, account.to_string());
    Ok(organizations)
}

/// Il repository come lo vede `account`; `None` se non esiste o non puo' vederlo. Un nome vecchio, che
/// GitHub rimanda a quello nuovo, non esiste piu'.
pub(super) fn find_repository(
    env: &dyn LinkEnv,
    account: &str,
    repo: &GithubRepo,
) -> Result<Option<RepositoryInfo>, String> {
    let full_name = repo.full_name();
    let found: Option<RepositoryInfo> = api(env, account, &format!("repos/{full_name}"), REPOSITORY_FIELDS)?;
    Ok(found.filter(|info| info.full_name.eq_ignore_ascii_case(&full_name)))
}

/// L'account con cui usare `repo`: quello del proprietario; altrimenti il primo che puo' fare push, o
/// almeno leggere. `None` se nessuno accede.
pub(super) fn suggest_account(
    env: &dyn LinkEnv,
    accounts: &[GhAccount],
    repo: &GithubRepo,
) -> Result<Option<String>, String> {
    if let Some(owner) = accounts.iter().find(|a| a.login.eq_ignore_ascii_case(&repo.owner)) {
        return Ok(Some(owner.login.clone()));
    }
    let mut reader = None;
    let mut error = None;
    for account in accounts.iter().take(MAX_PROBED_ACCOUNTS) {
        // Un account scaduto non impedisce di provare gli altri.
        match find_repository(env, &account.login, repo) {
            Ok(Some(info)) if info.can_push => return Ok(Some(account.login.clone())),
            Ok(Some(_)) => reader = reader.or_else(|| Some(account.login.clone())),
            Ok(None) => {}
            Err(e) => error = Some(e),
        }
    }
    match (reader, error) {
        (None, Some(e)) => Err(e),
        (reader, _) => Ok(reader),
    }
}

/// L'account da proporre per un indirizzo gia' valido. Non trovarlo non impedisce di usare l'indirizzo.
pub(super) fn check_address(env: &dyn LinkEnv, address: &RemoteAddress) -> GitAddressCheck {
    let without_account = |account_problem| GitAddressCheck { account: None, account_problem };
    let Some(repo) = &address.github else { return without_account(None) };
    let suggested = accounts(env).and_then(|list| match list {
        GhAccountList::Ok { accounts } => suggest_account(env, &accounts, repo).map(|found| (true, found)),
        _ => Ok((false, None)),
    });
    match suggested {
        Ok((_, Some(account))) => GitAddressCheck { account: Some(account), account_problem: None },
        Ok((true, None)) => without_account(Some(format!(
            "Nessun account di GitHub CLI vede {}: controlla l'indirizzo.",
            repo.full_name()
        ))),
        Ok((false, None)) => without_account(None),
        Err(e) => without_account(Some(format!("Account non cercato: {e}."))),
    }
}

/// Un repository da creare.
pub(super) struct NewRepository<'a> {
    pub account: &'a str,
    pub repo: &'a GithubRepo,
    pub private: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Creation {
    Created,
    /// Esisteva gia' con la visibilita' chiesta (per esempio da un tentativo interrotto): si usa quello
    /// solo se e' vuoto, lo controlla chi chiama.
    Found,
}

/// Crea il repository vuoto, senza pubblicare nulla. Prima controlla se c'e' gia', e lo ricontrolla se la
/// creazione non risponde: una richiesta puo' riuscire anche quando la risposta non arriva.
pub(super) fn create(env: &dyn LinkEnv, new: &NewRepository) -> Result<Creation, String> {
    if let Some(info) = find_repository(env, new.account, new.repo)? {
        return existing(new, &info);
    }
    let full_name = new.repo.full_name();
    let visibility = if new.private { "--private" } else { "--public" };
    let error = match env.gh(Some(new.account), &["repo", "create", &full_name, visibility]) {
        Ok(out) if out.ok => return Ok(Creation::Created),
        Ok(out) => gh_failure("repository non creato", &out, new.account),
        Err(e) => gh_not_run(&e),
    };
    match find_repository(env, new.account, new.repo) {
        Ok(Some(info)) => existing(new, &info),
        _ => Err(error),
    }
}

fn existing(new: &NewRepository, info: &RepositoryInfo) -> Result<Creation, String> {
    if info.private == new.private {
        return Ok(Creation::Found);
    }
    let visibility = if info.private { "privato" } else { "pubblico" };
    Err(format!(
        "{} esiste già ed è {visibility}: scegli un altro nome, o collegalo come repository esistente",
        info.full_name
    ))
}

/// L'account puo' fare push su un indirizzo di GitHub? `None` se non si e' potuto sapere.
pub(super) fn can_push(env: &dyn LinkEnv, account: Option<&str>, address: &RemoteAddress) -> Option<bool> {
    let (account, repo) = (account?, address.github.as_ref()?);
    match find_repository(env, account, repo) {
        Ok(info) => info.map(|i| i.can_push),
        Err(e) => {
            log::info!("permessi dell'account sul repository non letti: {e}");
            None
        }
    }
}
