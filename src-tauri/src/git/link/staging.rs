//! Il collegamento di una cartella senza Git. Il repository si prepara per intero in una sottocartella di
//! servizio e diventa `.git` con un solo spostamento: se qualcosa va storto prima, la cartella resta com'era.

use super::connect::{ensure_not_cancelled, fetch, remote_branch, run, set_remote_head, Link};
use super::credentials::save_account;
use super::dto::GitLinkNotice;
use super::env::LinkEnv;
use super::remote::RemoteHistory;
use crate::automation::OutputCap;
use crate::git::input::ref_name;

/// Cartella di servizio, sullo stesso disco di quella da collegare. Esiste solo durante il collegamento.
pub(super) const STAGING_DIR: &str = ".cli-companion-git-link";
const GIT_DIR: &str = ".git";
/// Branch iniziale quando ne' il remoto ne' la configurazione di Git ne indicano uno.
const FALLBACK_BRANCH: &str = "main";
const BRANCH_OUTPUT_BYTES: usize = 4 * 1024;

pub(super) fn link_new_folder(link: &Link) -> Result<Vec<GitLinkNotice>, String> {
    let Link { env, dir, history, .. } = *link;
    if *history == RemoteHistory::WithoutDefault {
        return Err(
            "il repository ha dei branch ma nessuno è quello predefinito: impostalo sul server e riprova".into()
        );
    }
    let staging = env.join(dir, STAGING_DIR);
    // Resta solo se un collegamento precedente e' stato interrotto dalla chiusura dell'app.
    env.remove_dir(&staging)?;
    let moved = prepare(link, &staging).and_then(|()| {
        ensure_not_cancelled(env)?;
        env.move_new(&env.join(&staging, GIT_DIR), &env.join(dir, GIT_DIR))
    });
    if let Err(e) = env.remove_dir(&staging) {
        log::warn!("cartella di servizio del collegamento non eliminata: {e}");
    }
    moved?;
    Ok(match history {
        RemoteHistory::Branch(_) => vec![GitLinkNotice::HistoryAdopted],
        _ => Vec::new(),
    })
}

/// Crea in `staging` un repository collegato e, se il remoto ha una storia, gia' sul suo branch
/// predefinito. Si scrive solo dentro `.git`: i file della storia non vengono estratti.
fn prepare(link: &Link, staging: &str) -> Result<(), String> {
    let Link { env, dir, address, account, history } = *link;
    run(env, dir, "repository non creato", &["init", "--quiet", STAGING_DIR])?;
    let git = |what: &str, args: &[&str]| run(env, staging, what, args);
    save_account(env, staging, address, account)?;
    git("origin non salvato", &["remote", "add", "origin", &address.url])?;

    let RemoteHistory::Branch(branch) = history else {
        let branch = initial_branch(env, staging)?;
        return git("branch iniziale non impostato", &["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")]);
    };
    fetch(env, staging)?;
    set_remote_head(env, staging, branch)?;
    let local = format!("refs/heads/{branch}");
    git("branch non creato", &["update-ref", &local, &remote_branch(branch)])?;
    git("branch non selezionato", &["symbolic-ref", "HEAD", &local])?;
    git("branch non collegato", &["config", "--local", &format!("branch.{branch}.remote"), "origin"])?;
    git("branch non collegato", &["config", "--local", &format!("branch.{branch}.merge"), &local])?;
    // Solo l'indice: i file della cartella si confronteranno con questa storia.
    git("storia non applicata", &["read-tree", "HEAD"])
}

fn initial_branch(env: &dyn LinkEnv, dir: &str) -> Result<String, String> {
    let cap = OutputCap::head(BRANCH_OUTPUT_BYTES);
    let out = env.reader(dir).run(&["config", "--get", "init.defaultBranch"], cap)?;
    Ok(ref_name(out.stdout.trim()).unwrap_or(FALLBACK_BRANCH).to_string())
}
