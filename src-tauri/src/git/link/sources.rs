//! Da dove riscaricare i repository di un workspace: l'indirizzo di `origin`, mai con credenziali, e il
//! branch predefinito. Sola lettura, senza rete.

use super::address::RemoteAddress;
use super::failure::git_not_run;
use super::inspect::{inspect, RepoInfo};
use crate::automation::{OutputCap, TauriHost};
use crate::board::repo_key;
use crate::git::input::ref_name;
use crate::git::runner::GitRunner;
use crate::git::workspace_identities::{IdentitySource, WorkspaceSource};
use crate::platform::{folder_key, is_inside_folder};
use crate::validate::{normalize_repo, reaches_service_folder, windows_name};
use crate::workspaces::Workspace;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Repository annotati al massimo per workspace.
const MAX_SOURCES: usize = 30;
const ORIGIN_HEAD: [&str; 3] = ["symbolic-ref", "--short", "refs/remotes/origin/HEAD"];
const ORIGIN_PREFIX: &str = "origin/";
const BRANCH_OUTPUT_BYTES: usize = 4 * 1024;

/// Un repository di un workspace, riscaricabile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RepoSource {
    /// Cartella relativa alla root (`"."` = la root).
    pub repo: String,
    /// Indirizzo HTTPS o SSH, senza credenziali.
    pub address: String,
    /// Branch predefinito, se `origin/HEAD` lo dice.
    pub branch: Option<String>,
}

/// I repository di un workspace e cio' che non si puo' riscaricare.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WorkspaceSources {
    pub repositories: Vec<RepoSource>,
    /// Perche' una parte (o tutto) va copiata a mano.
    pub manual: Vec<String>,
}

impl RepoSource {
    /// La fonte letta da un file non fidato, con le regole degli indirizzi scritti a mano. Mai in una cartella
    /// di servizio: i file di un repository clonato in `.git` ne diventerebbero la configurazione, comandi
    /// compresi.
    pub(super) fn checked(self) -> Result<Self, String> {
        let repo = checked_folder(&self.repo)?;
        let address = RemoteAddress::parse(&self.address)?.url;
        let branch = match self.branch {
            Some(branch) => Some(checked_branch(&branch)?),
            None => None,
        };
        Ok(Self { repo, address, branch })
    }
}

/// Il branch, se git lo accetta. L'errore non cita il valore.
fn checked_branch(branch: &str) -> Result<String, String> {
    ref_name(branch).map(str::to_string).map_err(|_| "il branch di un repository non è valido".to_string())
}

/// La cartella relativa alla root, normalizzata. Gli errori non citano il valore.
fn checked_folder(repo: &str) -> Result<String, String> {
    let invalid = || "la cartella di un repository non è valida".to_string();
    let Some(folder) = normalize_repo(repo).map_err(|_| invalid())? else { return Ok(repo_key(None)) };
    if reaches_service_folder(&folder) {
        return Err("un repository non può stare in una cartella di servizio (.git o .worktrees)".to_string());
    }
    // Su Windows un nome di soli punti e spazi indica un'altra cartella.
    if folder.split('/').any(|name| windows_name(name).is_empty()) {
        return Err(invalid());
    }
    Ok(folder)
}

/// Le fonti di un workspace lette da un file non fidato: ciascuna valida e nella sua cartella. Una dentro
/// l'altra si rifiutano: un collegamento simbolico della prima porterebbe la seconda fuori dal progetto.
/// Un export non ne contiene mai.
pub(crate) fn checked_repositories(list: Vec<RepoSource>) -> Result<Vec<RepoSource>, String> {
    let checked = list.into_iter().map(RepoSource::checked).collect::<Result<Vec<_>, _>>()?;
    let keys: Vec<String> = checked.iter().map(|source| comparison_key(&source.repo)).collect();
    for (index, key) in keys.iter().enumerate() {
        if keys[..index].contains(key) {
            return Err("due repository hanno la stessa cartella".to_string());
        }
        if keys[..index].iter().any(|other| is_inside_folder(key, other) || is_inside_folder(other, key)) {
            return Err("un repository sta dentro l'altro".to_string());
        }
    }
    Ok(checked)
}

/// Chiave di confronto di una cartella relativa alla root, che e' `/`. Vale come su Windows anche altrove:
/// due cartelle distinte solo per le maiuscole non si possono portare ovunque.
fn comparison_key(repo: &str) -> String {
    let names: Vec<&str> = repo.split('/').map(windows_name).collect();
    folder_key(&format!("/{}", names.join("/").to_lowercase()))
}

/// Le fonti dei repository del workspace. Un repository illeggibile o senza un indirizzo utilizzabile
/// finisce fra quelli da copiare a mano, senza nascondere gli altri. Bloccante.
pub(crate) fn workspace_sources(host: &TauriHost, ws: &Workspace) -> WorkspaceSources {
    sources(&WorkspaceSource { ws: ws.clone(), host: host.clone() })
}

pub(super) fn sources(folder: &dyn IdentitySource) -> WorkspaceSources {
    let mut found = WorkspaceSources::default();
    let root_key = repo_key(None);
    let root = folder.git(None);
    match inspect(&*root) {
        Err(e) => found.manual.push(e),
        Ok(Some(info)) => add(&mut found, &*root, &root_key, info),
        Ok(None) => match folder.detected_repos() {
            Err(e) => found.manual.push(e),
            Ok(detected) => add_children(&mut found, folder, detected.into_iter().filter(|r| *r != root_key).collect()),
        },
    }
    found
}

fn add_children(found: &mut WorkspaceSources, folder: &dyn IdentitySource, repos: Vec<String>) {
    if repos.is_empty() {
        found.manual.push("la cartella non ha Git".to_string());
        return;
    }
    for repo in repos.iter().take(MAX_SOURCES) {
        let git = folder.git(Some(repo));
        match inspect(&*git) {
            Ok(Some(info)) => add(found, &*git, repo, info),
            Ok(None) => found.manual.push(format!("{repo}: il repository non si legge")),
            Err(e) => found.manual.push(format!("{repo}: {e}")),
        }
    }
    if repos.len() > MAX_SOURCES {
        found.manual.push(format!("altri {} repository oltre i primi {MAX_SOURCES}", repos.len() - MAX_SOURCES));
    }
}

fn add(found: &mut WorkspaceSources, git: &dyn GitRunner, repo: &str, info: RepoInfo) {
    let place = |why: &str| if repo == repo_key(None) { why.to_string() } else { format!("{repo}: {why}") };
    let Some(origin) = info.origin else {
        found.manual.push(place("il repository non ha un origin"));
        return;
    };
    // Una parte di un altro repository o un bare non si riottengono clonando in questa cartella.
    if info.locked.is_some() && !is_whole_checkout(git) {
        found.manual.push(place("la cartella è solo una parte di un repository"));
        return;
    }
    // L'indirizzo puo' contenere un segreto anche fuori dalla parte delle credenziali: la prova di
    // `RemoteAddress` lo rifiuta nella forma, chi esporta ne controlla il contenuto.
    match RemoteAddress::parse(&origin) {
        Ok(address) => found.repositories.push(RepoSource {
            repo: repo.to_string(),
            address: address.url,
            branch: default_branch(git),
        }),
        Err(_) => found.manual.push(place("il suo origin non è un indirizzo HTTPS o SSH")),
    }
}

/// La cartella e' la radice di una copia di lavoro (non una sottocartella, non un bare).
fn is_whole_checkout(git: &dyn GitRunner) -> bool {
    let args = ["rev-parse", "--is-inside-work-tree", "--show-prefix"];
    let out = git.run(&args, OutputCap::head(BRANCH_OUTPUT_BYTES));
    out.is_ok_and(|out| {
        let mut lines = out.stdout.lines();
        out.ok && lines.next() == Some("true") && lines.next().is_none_or(str::is_empty)
    })
}

fn default_branch(git: &dyn GitRunner) -> Option<String> {
    let out = git.run(&ORIGIN_HEAD, OutputCap::head(BRANCH_OUTPUT_BYTES));
    match out {
        Ok(out) if out.ok => {
            out.stdout.trim().strip_prefix(ORIGIN_PREFIX).and_then(|b| ref_name(b).ok()).map(str::to_string)
        }
        Ok(_) => None,
        Err(e) => {
            log::info!("branch predefinito non letto: {}", git_not_run(&e));
            None
        }
    }
}
