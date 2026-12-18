//! L'account di un repository nella sua configurazione locale, senza segreti.
//!
//! Con un indirizzo HTTPS di GitHub si aggiunge anche un credential helper che chiede il token a
//! `gh` a ogni uso: vale per i push dell'app, dei worker e del terminale, qualunque sia l'account attivo
//! (`gh auth git-credential` risponde solo per quello).

use super::address::RemoteAddress;
use super::env::{LinkEnv, QUICK};
use super::failure::git_failure;
use crate::automation::{GitOut, OutputCap};
use crate::git::gh_login::ACCOUNT_KEY;
use crate::git::runner::GitRunner;

const HELPER_KEY: &str = "credential.https://github.com.helper";
/// Nome della funzione di shell nell'helper: riconosce quelli scritti dall'app.
const HELPER_MARK: &str = "cli_companion";
/// Le voci scritte dall'app: il suo helper e il valore vuoto che toglie quelli globali.
const OWN_HELPERS: &str = "^$|cli_companion";
const HELPERS_OUTPUT_BYTES: usize = 64 * 1024;

/// `account` e' gia' validato (`is_account`): nessun carattere ha un significato per la shell. Il token
/// passa da `printf`, interno alla shell: non compare negli argomenti di nessun processo.
fn helper(account: &str) -> String {
    format!(
        "!{HELPER_MARK}() {{ test \"$1\" = get || return 0; \
token=$(gh auth token --hostname github.com --user {account}) || return 1; \
printf 'username=%s\\npassword=%s\\n' {account} \"$token\"; }}; {HELPER_MARK}"
    )
}

/// Le opzioni con cui git accede a `address` come `account` prima che sia configurato.
pub(super) fn one_time_options(address: &RemoteAddress, account: Option<&str>) -> Vec<String> {
    match account.filter(|_| address.uses_account_token()) {
        Some(account) => {
            let option = |value: &str| ["-c".to_string(), format!("{HELPER_KEY}={value}")];
            [option(""), option(&helper(account))].concat()
        }
        None => Vec::new(),
    }
}

/// Salva nel repository `dir` l'account con cui accede a `address`, al posto di quello salvato prima.
pub(super) fn save_account(
    env: &dyn LinkEnv,
    dir: &str,
    address: &RemoteAddress,
    account: Option<&str>,
) -> Result<(), String> {
    if has_own_helper(&*env.reader(dir))? {
        configure(env, dir, &["--unset-all", HELPER_KEY, OWN_HELPERS])?;
    }
    if let Some(account) = account.filter(|_| address.uses_account_token()) {
        configure(env, dir, &["--add", HELPER_KEY, ""])?;
        configure(env, dir, &["--add", HELPER_KEY, &helper(account)])?;
    }
    match account {
        Some(account) => configure(env, dir, &["--replace-all", ACCOUNT_KEY, account]),
        None if is_set(&*env.reader(dir))? => configure(env, dir, &["--unset-all", ACCOUNT_KEY]),
        None => Ok(()),
    }
}

fn configure(env: &dyn LinkEnv, dir: &str, args: &[&str]) -> Result<(), String> {
    let args = [&["config", "--local"], args].concat();
    let out = env.git(dir, &args, QUICK)?;
    if out.ok {
        Ok(())
    } else {
        Err(git_failure("configurazione del repository", &out))
    }
}

fn read(git: &dyn GitRunner, key: &str) -> Result<GitOut, String> {
    git.run(&["config", "--local", "--get-all", key], OutputCap::head(HELPERS_OUTPUT_BYTES))
}

fn has_own_helper(git: &dyn GitRunner) -> Result<bool, String> {
    Ok(read(git, HELPER_KEY)?.stdout.contains(HELPER_MARK))
}

fn is_set(git: &dyn GitRunner) -> Result<bool, String> {
    Ok(read(git, ACCOUNT_KEY)?.ok)
}
