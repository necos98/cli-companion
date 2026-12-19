//! L'ambiente in cui si collega una cartella: processi e disco dietro un trait, sostituibile nei test.

use crate::automation::{join_path, CancelFlag, GitOut, OutputCap, RunLimits};
use crate::files::{for_workspace, FileSystem};
use crate::git::gh::GH_OUTPUT_BYTES;
use crate::git::gh_login::{run_gh_as, GH_PROGRAM};
use crate::git::runner::{failure, GitRunner, RepoRunner, GIT_PROGRAM, WRITE_ENV, WRITE_TIMEOUT};
use crate::platform::TargetKind;
use crate::store::rename_retrying;
use crate::workspaces::Workspace;
use std::path::Path;
use std::time::Duration;

/// Tetto di un comando su un repository gia' scaricato o di una risposta breve della rete.
pub(super) const QUICK: Duration = WRITE_TIMEOUT;
/// Tetto del primo scaricamento di una storia.
pub(super) const TRANSFER: Duration = Duration::from_secs(15 * 60);
/// Tetto del clone di un repository con i suoi file: uno grande dura, e si puo' sempre annullare.
pub(super) const CLONE: Duration = Duration::from_secs(60 * 60);
/// Radice di una distro: una cartella che non sta in un repository.
const WSL_ROOT: &str = "/";
/// Nessuna finestra di richiesta di credenziali, oltre a nessuna domanda nel terminale.
const NO_PROMPT_ENV: [(&str, &str); 2] = [("GCM_INTERACTIVE", "never"), ("SSH_ASKPASS_REQUIRE", "never")];
/// Niente `fsmonitor` (un repository non fidato non esegue comandi suoi) e niente manutenzione in
/// background, che terrebbe aperti i file di una cartella da spostare.
const GIT_OPTIONS: [&str; 6] = ["-c", "core.fsmonitor=false", "-c", "gc.auto=0", "-c", "maintenance.auto=false"];
/// `$1` diventa `$2` solo se `$2` non esiste, nemmeno come collegamento simbolico rotto.
const WSL_MOVE_SCRIPT: &str =
    "if [ -e \"$2\" ] || [ -L \"$2\" ]; then echo \"$2 exists\" >&2; exit 1; fi; mv -T \"$1\" \"$2\"";

/// `full`, `empty` o `missing`: `$1` e' una cartella con qualcosa, vuota, o non c'e'. Altro (un file) e' un errore.
const WSL_STATE_SCRIPT: &str = "if [ ! -e \"$1\" ] && [ ! -L \"$1\" ]; then echo missing; exit 0; fi; \
cd -- \"$1\" || exit 1; if [ -n \"$(ls -A | head -n 1)\" ]; then echo full; else echo empty; fi";

/// Una cartella prima di usarla per un progetto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderState {
    Missing,
    Empty,
    Full,
}

pub(super) trait LinkEnv {
    /// Letture git in `dir`.
    fn reader(&self, dir: &str) -> Box<dyn GitRunner + '_>;
    /// `git <args>` in `dir`. `Err` solo se non parte, scade o viene annullato.
    fn git(&self, dir: &str, args: &[&str], timeout: Duration) -> Result<GitOut, String>;
    /// `gh <args>` come `account`, o senza account per i comandi che non ne usano uno.
    fn gh(&self, account: Option<&str>, args: &[&str]) -> Result<GitOut, String>;
    /// `name` dentro `dir`, nel formato dell'ambiente.
    fn join(&self, dir: &str, name: &str) -> String;
    /// Una cartella fuori da ogni repository.
    fn neutral_dir(&self) -> String;
    /// Il disco dell'ambiente, per sapere dove porta davvero un percorso.
    fn disk(&self) -> Result<Box<dyn FileSystem + '_>, String>;
    fn exists(&self, path: &str) -> bool;
    /// `Err` se non si puo' sapere, o se `path` non e' una cartella.
    fn folder_state(&self, path: &str) -> Result<FolderState, String>;
    /// Crea la cartella e quelle che la contengono, se mancano.
    fn create_dirs(&self, path: &str) -> Result<(), String>;
    /// Elimina una cartella solo se e' vuota.
    fn remove_empty_dir(&self, path: &str) -> Result<(), String>;
    /// Sposta la cartella `from` in `to`, che non deve esistere.
    fn move_new(&self, from: &str, to: &str) -> Result<(), String>;
    /// Elimina una cartella dell'app. Vale anche dopo un annullamento.
    fn remove_dir(&self, path: &str) -> Result<(), String>;
    fn cancelled(&self) -> bool;
}

/// L'ambiente vero di un workspace.
pub(super) struct WorkspaceEnv {
    pub ws: Workspace,
    pub cancel: CancelFlag,
}

impl WorkspaceEnv {
    fn runner(&self, dir: &str) -> RepoRunner {
        RepoRunner::at(self.ws.clone(), dir.to_string())
    }

    fn limits(&self, timeout: Duration) -> RunLimits<'_> {
        RunLimits { timeout, cap: OutputCap::head(GH_OUTPUT_BYTES), cancel: Some(&self.cancel) }
    }

    /// Un comando sui file in una distro, che un annullamento non interrompe a meta'.
    fn wsl_files(&self, what: &str, program: &str, args: &[&str]) -> Result<(), String> {
        let out = self.runner(WSL_ROOT).run_write(program, args)?;
        if out.ok {
            Ok(())
        } else {
            Err(failure(what, &out))
        }
    }
}

impl LinkEnv for WorkspaceEnv {
    fn reader(&self, dir: &str) -> Box<dyn GitRunner + '_> {
        Box::new(self.runner(dir))
    }

    fn git(&self, dir: &str, args: &[&str], timeout: Duration) -> Result<GitOut, String> {
        let args = [&GIT_OPTIONS, args].concat();
        let env = [&WRITE_ENV[..], &NO_PROMPT_ENV].concat();
        self.runner(dir).run_env(GIT_PROGRAM, &args, &env, self.limits(timeout))
    }

    fn gh(&self, account: Option<&str>, args: &[&str]) -> Result<GitOut, String> {
        let runner = self.runner(&self.ws.path);
        match account {
            Some(account) => run_gh_as(&runner, account, args, self.limits(QUICK)),
            None => runner.run_env(GH_PROGRAM, args, &WRITE_ENV, self.limits(QUICK)),
        }
    }

    fn join(&self, dir: &str, name: &str) -> String {
        join_path(self.ws.kind, dir, name)
    }

    fn neutral_dir(&self) -> String {
        match self.ws.kind {
            TargetKind::Wsl => WSL_ROOT.to_string(),
            TargetKind::Windows => std::env::temp_dir().to_string_lossy().into_owned(),
        }
    }

    fn disk(&self) -> Result<Box<dyn FileSystem + '_>, String> {
        for_workspace(&self.ws)
    }

    fn exists(&self, path: &str) -> bool {
        crate::automation::path_exists_real(&self.ws, path)
    }

    fn folder_state(&self, path: &str) -> Result<FolderState, String> {
        if self.ws.kind == TargetKind::Wsl {
            let out = self.runner(WSL_ROOT).run_write("sh", &["-c", WSL_STATE_SCRIPT, "sh", path])?;
            return match out.stdout.trim() {
                "missing" if out.ok => Ok(FolderState::Missing),
                "empty" if out.ok => Ok(FolderState::Empty),
                "full" if out.ok => Ok(FolderState::Full),
                _ => Err(failure("cartella non letta", &out)),
            };
        }
        match std::fs::read_dir(path) {
            Ok(mut entries) => Ok(if entries.next().is_some() { FolderState::Full } else { FolderState::Empty }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(FolderState::Missing),
            Err(e) => Err(format!("{path}: cartella non letta ({e})")),
        }
    }

    fn create_dirs(&self, path: &str) -> Result<(), String> {
        if self.ws.kind == TargetKind::Wsl {
            return self.wsl_files("mkdir", "mkdir", &["-p", "--", path]);
        }
        std::fs::create_dir_all(path).map_err(|e| format!("{path} non creata: {e}"))
    }

    fn remove_empty_dir(&self, path: &str) -> Result<(), String> {
        if self.ws.kind == TargetKind::Wsl {
            return self.wsl_files("rmdir", "rmdir", &["--", path]);
        }
        std::fs::remove_dir(path).map_err(|e| format!("{path} non è vuota o non si può usare: {e}"))
    }

    fn move_new(&self, from: &str, to: &str) -> Result<(), String> {
        if self.ws.kind == TargetKind::Wsl {
            return self.wsl_files("mv", "sh", &["-c", WSL_MOVE_SCRIPT, "sh", from, to]);
        }
        if Path::new(to).symlink_metadata().is_ok() {
            return Err(format!("{to} esiste già"));
        }
        rename_retrying(Path::new(from), Path::new(to)).map_err(|e| format!("{to} non creato: {e}"))
    }

    fn remove_dir(&self, path: &str) -> Result<(), String> {
        if self.ws.kind == TargetKind::Wsl {
            return self.wsl_files("rm", "rm", &["-rf", "--", path]);
        }
        match std::fs::remove_dir_all(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{path} non eliminata: {e}")),
            _ => Ok(()),
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}
