//! Lettura di un repository remoto prima di collegarlo: si riesce ad accedere, e ha gia' una storia?

use super::address::RemoteAddress;
use super::credentials::one_time_options;
use super::env::{LinkEnv, QUICK};
use super::failure::{git_not_run, remote_failure};
use crate::git::input::ref_name;

/// Nome con cui git vede l'indirizzo durante la prova: cosi' valgono anche le configurazioni globali
/// che dipendono dai remote (`includeIf "hasconfig:remote.*.url:..."`).
const PROBE_REMOTE: &str = "cli-companion-probe";
const HEAD: &str = "HEAD";
const BRANCHES: &str = "refs/heads/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RemoteHistory {
    Empty,
    /// Il branch predefinito.
    Branch(String),
    /// Ci sono dei branch, ma nessuno e' quello predefinito.
    WithoutDefault,
}

/// Accede a `address` dalla cartella `dir`, senza scrivere nulla.
pub(super) fn read_remote(
    env: &dyn LinkEnv,
    dir: &str,
    address: &RemoteAddress,
    account: Option<&str>,
) -> Result<RemoteHistory, String> {
    let mut options = one_time_options(address, account);
    options.extend(["-c".to_string(), format!("remote.{PROBE_REMOTE}.url={}", address.url)]);
    let mut args: Vec<&str> = options.iter().map(String::as_str).collect();
    args.extend(["ls-remote", "--symref", PROBE_REMOTE, HEAD, "refs/heads/*"]);
    let out = env.git(dir, &args, QUICK).map_err(|e| git_not_run(&e))?;
    if out.ok {
        Ok(parse_history(&out.stdout))
    } else {
        Err(remote_failure(&out, address, account))
    }
}

/// `ref: refs/heads/<branch>\tHEAD`, poi `<hash>\t<riferimento>` per ogni riferimento.
fn parse_history(out: &str) -> RemoteHistory {
    let refs: Vec<(&str, &str)> = out.lines().filter_map(|line| line.split_once('\t')).collect();
    if refs.is_empty() {
        return RemoteHistory::Empty;
    }
    let default = refs
        .iter()
        .find_map(|(value, name)| value.strip_prefix("ref: ").filter(|_| *name == HEAD))
        .and_then(|target| target.strip_prefix(BRANCHES))
        // Il nome lo sceglie il server: si controlla come quelli dell'utente.
        .and_then(|branch| ref_name(branch).ok());
    match default {
        Some(branch) => RemoteHistory::Branch(branch.to_string()),
        None => RemoteHistory::WithoutDefault,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_branch_comes_from_the_symbolic_head() {
        let out = "ref: refs/heads/trunk\tHEAD\nabc1\tHEAD\nabc2\trefs/heads/dev\nabc1\trefs/heads/trunk\n";
        assert_eq!(parse_history(out), RemoteHistory::Branch("trunk".into()));
    }

    #[test]
    fn no_references_is_an_empty_repository() {
        assert_eq!(parse_history(""), RemoteHistory::Empty);
    }

    #[test]
    fn a_missing_or_unsafe_default_branch_is_not_a_default_branch() {
        for out in ["abc\trefs/heads/dev\n", "abc\tHEAD\n", "ref: refs/heads/--x\tHEAD\nabc\tHEAD\n"] {
            assert_eq!(parse_history(out), RemoteHistory::WithoutDefault, "{out:?}");
        }
    }
}
