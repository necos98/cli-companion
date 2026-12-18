//! `gh` con un account preciso, senza cambiare quello attivo: il token si chiede a `gh` al momento
//! dell'uso e passa al solo processo lanciato, mai nei suoi argomenti ne' in un file.
//!
//! L'account con cui un repository e' stato collegato sta nella sua configurazione locale
//! (`ACCOUNT_KEY`, solo il login): lo scrive `link`, lo leggono le pull request.

use super::gh::{GhRunner, GH_OUTPUT_BYTES};
use super::identity::{is_login, without_output, BOT_SUFFIX};
use super::runner::{GitRunner, RepoRunner, WRITE_ENV, WRITE_LIMITS};
use crate::automation::{GitOut, OutputCap, RunLimits};
use crate::platform::TargetKind;

pub(super) const GH_PROGRAM: &str = "gh";
pub(super) const GITHUB_HOST: &str = "github.com";
/// Chiave locale del repository con il login GitHub scelto al collegamento.
pub(super) const ACCOUNT_KEY: &str = "cli-companion.account";
const TOKEN_VAR: &str = "GH_TOKEN";
/// Un login, o l'errore di git.
const ACCOUNT_OUTPUT_BYTES: usize = 4 * 1024;
/// In una distro le variabili d'ambiente passano dagli argomenti di `wsl.exe`, che gli altri processi
/// vedono: il token si legge li' dentro e non esce. `$1` e' il login, il resto gli argomenti di `gh`.
const WSL_SCRIPT: &str = "GH_TOKEN=$(gh auth token --hostname github.com --user \"$1\") || exit 1; \
export GH_TOKEN; shift; exec gh \"$@\"";

/// Il login di un account con cui si puo' lavorare: non un'app (`nome[bot]`) ne' qualcosa che `gh`
/// leggerebbe come un'opzione. Solo lettere, cifre, `-` e `_`: puo' stare in un comando di shell.
pub(super) fn is_account(login: &str) -> bool {
    is_login(login) && !login.starts_with('-') && !login.ends_with(BOT_SUFFIX)
}

/// L'account con cui il repository e' stato collegato dall'app; `None` se non lo e' stato.
pub(super) fn linked_account(git: &dyn GitRunner) -> Result<Option<String>, String> {
    // Fuori da un repository o senza la chiave git esce con errore: in entrambi i casi non c'e' un account.
    let out = git.run(&["config", "--local", "--get", ACCOUNT_KEY], OutputCap::head(ACCOUNT_OUTPUT_BYTES))?;
    Ok(Some(out.stdout.trim()).filter(|login| out.ok && is_account(login)).map(str::to_string))
}

/// `gh <args>` come `account`. Un account che `gh` non conosce e' un'uscita con errore, come se
/// l'avesse rifiutato il comando.
pub(super) fn run_gh_as(
    runner: &RepoRunner,
    account: &str,
    args: &[&str],
    limits: RunLimits,
) -> Result<GitOut, String> {
    if !is_account(account) {
        return Err(format!("account GitHub non valido: {}", crate::validate::clip(account)));
    }
    if runner.kind() == TargetKind::Wsl {
        let script_args = [&["-c", WSL_SCRIPT, "sh", account], args].concat();
        return runner.run_env("sh", &script_args, &WRITE_ENV, limits).map_err(|e| {
            let shown = format!("sh {}", script_args.join(" "));
            e.strip_prefix(&shown).map_or_else(|| e.clone(), |why| format!("{GH_PROGRAM} {}{why}", args.join(" ")))
        });
    }
    let token = runner
        .run_env(GH_PROGRAM, &["auth", "token", "--hostname", GITHUB_HOST, "--user", account], &WRITE_ENV, limits)
        // Allo scadere del tempo l'errore riporta l'output, che qui e' il token.
        .map_err(|e| without_output(&e).to_string())?;
    if !token.ok {
        return Ok(GitOut { stdout: String::new(), ..token });
    }
    let env = [&WRITE_ENV[..], &[(TOKEN_VAR, token.stdout.trim())]].concat();
    runner.run_env(GH_PROGRAM, args, &env, limits)
}

/// `gh` in un repository con l'account con cui e' stato collegato, o con quello attivo se non ne ha uno.
pub(super) struct LinkedGh(pub RepoRunner);

impl GhRunner for LinkedGh {
    fn run(&self, args: &[&str]) -> Result<GitOut, String> {
        match linked_account(&self.0)? {
            Some(account) => {
                let limits = RunLimits { cap: OutputCap::head(GH_OUTPUT_BYTES), ..WRITE_LIMITS };
                run_gh_as(&self.0, &account, args, limits)
            }
            None => GhRunner::run(&self.0, args),
        }
    }

    fn dir_exists(&self) -> bool {
        GitRunner::dir_exists(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::FakeRunner;

    const READ: [&str; 4] = ["config", "--local", "--get", ACCOUNT_KEY];

    #[test]
    fn the_linked_account_is_read_from_the_local_configuration_only() {
        let git = FakeRunner::new().on(&READ, "octo-work\n");
        assert_eq!(linked_account(&git).unwrap().as_deref(), Some("octo-work"));
    }

    #[test]
    fn without_the_key_or_with_a_value_that_is_not_a_login_there_is_no_account() {
        for git in [
            FakeRunner::new().on_fail(&READ, ""),
            FakeRunner::new().on_fail(&READ, "fatal: --local can only be used inside a git repository"),
            FakeRunner::new().on(&READ, "--show-token\n"),
            FakeRunner::new().on(&READ, "dependabot[bot]\n"),
            FakeRunner::new().on(&READ, "x; calc\n"),
            FakeRunner::new().on(&READ, "\n"),
        ] {
            assert_eq!(linked_account(&git).unwrap(), None);
        }
    }

    #[test]
    fn in_a_distro_the_login_is_an_argument_and_the_token_never_is() {
        assert!(WSL_SCRIPT.contains("--user \"$1\""));
        assert!(!WSL_SCRIPT.contains("echo") && !WSL_SCRIPT.contains("env GH_TOKEN"));
    }
}
