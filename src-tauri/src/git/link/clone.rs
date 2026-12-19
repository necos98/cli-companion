//! I repository di un workspace riscaricati in una cartella assente o vuota: mai sopra file esistenti.
//!
//! Ogni clone si prepara in una cartella di servizio accanto a quella finale e la diventa con un solo
//! spostamento: uno interrotto non lascia un progetto a meta' che sembri riuscito. Nessun comando del
//! progetto viene eseguito, e i sottomoduli non si scaricano.

use super::address::RemoteAddress;
use super::connect::ensure_not_cancelled;
use super::credentials::{one_time_options, save_account};
use super::destination::check_destination;
use super::env::{FolderState, LinkEnv, WorkspaceEnv, CLONE};
use super::failure::{git_not_run, remote_failure, CLONE_CANCELLED};
use super::github::check_address;
use super::inspect::inspect;
use super::remote::{read_remote, RemoteHistory};
use super::sources::{checked_repositories, RepoSource};
use crate::automation::CancelFlag;
use crate::board::repo_key;
use crate::platform::separator_of;
use crate::workspaces::Workspace;

/// Prefisso della cartella di servizio di un clone.
pub(super) const STAGING_PREFIX: &str = ".cli-companion-clone-";

/// Lo stato della cartella del workspace. Bloccante: in WSL avvia `wsl.exe`.
pub(crate) fn workspace_folder_state(ws: &Workspace) -> Result<FolderState, String> {
    environment(ws, CancelFlag::default()).folder_state(&ws.path)
}

/// Scarica `sources` nella cartella del workspace, che puo' non esistere ancora, ciascuno con l'account di
/// `gh` che vi accede. `progress` riceve l'indice del repository che comincia. Quelli gia' scaricati da un
/// tentativo precedente si tengono. Bloccante.
pub(crate) fn clone_workspace(
    ws: &Workspace,
    sources: &[RepoSource],
    cancel: CancelFlag,
    progress: &dyn Fn(usize),
) -> Result<(), String> {
    clone_all(&environment(ws, cancel), &ws.path, sources, progress)
}

/// L'ambiente del workspace visto da una cartella che c'e' di sicuro: la sua non esiste ancora.
fn environment(ws: &Workspace, cancel: CancelFlag) -> WorkspaceEnv {
    let mut env = WorkspaceEnv { ws: ws.clone(), cancel };
    env.ws.path = env.neutral_dir();
    env
}

/// Le fonti si controllano di nuovo, tutte e prima di cominciare: quelle salvate fra i workspace da
/// completare possono venire da un import fatto quando si accettavano ancora. Cosi' le destinazioni, che
/// dipendono anche dal disco: `clone_one` le ricontrolla subito prima di scrivere.
pub(super) fn clone_all(
    env: &dyn LinkEnv,
    root: &str,
    sources: &[RepoSource],
    progress: &dyn Fn(usize),
) -> Result<(), String> {
    let sources = checked_repositories(sources.to_vec()).map_err(|e| format!("clone rifiutato: {e}"))?;
    let folder = |source: &RepoSource| {
        if source.repo == repo_key(None) {
            root.to_string()
        } else {
            env.join(root, &source.repo)
        }
    };
    let dirs: Vec<String> = sources.iter().map(folder).collect();
    dirs.iter().try_for_each(|dir| check_destination(env, dir))?;
    for (index, (source, dir)) in sources.iter().zip(&dirs).enumerate() {
        progress(index);
        let cloned = ensure_not_cancelled(env).and_then(|()| clone_one(env, dir, source));
        cloned.map_err(|e| if env.cancelled() { CLONE_CANCELLED.to_string() } else { e })?;
    }
    Ok(())
}

fn clone_one(env: &dyn LinkEnv, dir: &str, source: &RepoSource) -> Result<(), String> {
    let address = RemoteAddress::parse(&source.address)?;
    let state = env.folder_state(dir)?;
    if state == FolderState::Full {
        return already_cloned(env, dir, &address);
    }
    let account = check_address(env, &address).account;

    let (parent, name) = split_last(dir).ok_or_else(|| format!("cartella non valida: {dir}"))?;
    let staging = env.join(parent, &format!("{STAGING_PREFIX}{name}"));
    // Un altro clone puo' aver portato un collegamento dopo il primo controllo.
    check_destination(env, dir)?;
    env.create_dirs(parent)?;
    // Resta solo se un clone precedente e' stato interrotto dalla chiusura dell'app.
    env.remove_dir(&staging)?;
    let moved = download(env, &staging, source, &address, account.as_deref()).and_then(|()| {
        ensure_not_cancelled(env)?;
        if state == FolderState::Empty {
            env.remove_empty_dir(dir)?;
        }
        env.move_new(&staging, dir)
    });
    if moved.is_err() {
        if let Err(e) = env.remove_dir(&staging) {
            log::warn!("cartella di servizio del clone non eliminata: {e}");
        }
    }
    moved
}

/// Una cartella piena va bene solo se e' proprio questo repository.
fn already_cloned(env: &dyn LinkEnv, dir: &str, address: &RemoteAddress) -> Result<(), String> {
    let info = inspect(&*env.reader(dir))?;
    if info.is_some_and(|info| info.locked.is_none() && info.origin.as_deref() == Some(&address.url)) {
        Ok(())
    } else {
        Err(format!("la cartella {dir} non è vuota: non si scrive sopra file esistenti"))
    }
}

fn download(
    env: &dyn LinkEnv,
    staging: &str,
    source: &RepoSource,
    address: &RemoteAddress,
    account: Option<&str>,
) -> Result<(), String> {
    let neutral = env.neutral_dir();
    let history = read_remote(env, &neutral, address, account)?;
    ensure_not_cancelled(env)?;
    let mut options = one_time_options(address, account);
    options.extend(["clone", "--quiet", "--no-recurse-submodules", "--origin", "origin"].map(String::from));
    // Se il server non dice quale sia il branch predefinito vale quello annotato all'export.
    if let (RemoteHistory::WithoutDefault, Some(branch)) = (history, &source.branch) {
        options.extend(["--branch".to_string(), branch.clone()]);
    }
    let mut args: Vec<&str> = options.iter().map(String::as_str).collect();
    args.extend(["--", address.url.as_str(), staging]);
    let out = env.git(&neutral, &args, CLONE).map_err(|e| git_not_run(&e))?;
    if !out.ok {
        return Err(remote_failure(&out, address, account));
    }
    save_account(env, staging, address, account)
}

/// Cartella che contiene `dir` e il suo nome, ciascuna non vuota.
fn split_last(dir: &str) -> Option<(&str, &str)> {
    let windows = separator_of(dir) == '\\';
    let is_separator = |c: char| c == '/' || (windows && c == '\\');
    let trimmed = dir.trim_end_matches(is_separator);
    let at = trimmed.rfind(is_separator)?;
    let name = &trimmed[at + 1..];
    let parent = trimmed[..at].trim_end_matches(is_separator);
    // `C:` e la radice `/` sono cartelle solo con il loro separatore.
    let parent = if parent.is_empty() || parent.ends_with(':') { &trimmed[..=at] } else { parent };
    (!name.is_empty()).then_some((parent, name))
}

#[cfg(test)]
mod tests {
    use super::split_last;

    #[test]
    fn the_parent_of_a_folder_is_a_folder() {
        for (dir, parts) in [
            ("C:\\Projects\\app", Some(("C:\\Projects", "app"))),
            ("C:/Projects/app/", Some(("C:/Projects", "app"))),
            ("D:\\app", Some(("D:\\", "app"))),
            ("/home/u/app", Some(("/home/u", "app"))),
            ("/app", Some(("/", "app"))),
            ("/", None),
            ("app", None),
        ] {
            assert_eq!(split_last(dir), parts, "{dir}");
        }
    }
}
