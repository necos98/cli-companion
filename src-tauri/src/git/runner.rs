//! Esecuzione di `git` in sola lettura. `GitRunner` e' il confine con il
//! processo: il codice di ogni query lo usa, i test mettono un runner finto.

use crate::automation::{repo_dir, run_program_env, GitOut, OutputCap, RunLimits};
use crate::platform::TargetKind;
use crate::workspaces::Workspace;
use std::time::Duration;

/// Tetto di una lettura: l'interfaccia non deve restare appesa su un repository lento.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Messaggio di git quando la cartella non e' (dentro) un repository: non e' un errore per chi lo interroga.
/// Sempre in inglese: ogni processo parte con `ENGLISH_MESSAGES`.
pub const NOT_A_REPO_MARKER: &str = "not a git repository";
/// Messaggi in inglese qualunque sia la lingua dell'utente (Git for Windows
/// localizzato, una distro con `LANG=it_IT`): il codice riconosce alcuni esiti
/// (cartella non git, nessun remote) dal testo dello stderr. Vale anche per i
/// git lanciati da `gh`, che ereditano l'ambiente.
const ENGLISH_MESSAGES: [(&str, &str); 2] = [("LC_ALL", "C"), ("LANGUAGE", "C")];
/// Ambiente delle scritture (commit, push, pull request): messaggi in inglese, e nessuna richiesta
/// interattiva di credenziali (un processo senza terminale resterebbe appeso fino al timeout).
pub const WRITE_ENV: [(&str, &str); 4] =
    [("LC_ALL", "C"), ("LANGUAGE", "C"), ("GIT_TERMINAL_PROMPT", "0"), ("GH_PROMPT_DISABLED", "1")];
/// Tetto di una scrittura: un push o un hook di commit possono durare piu' di una lettura.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(120);
/// Tetto dell'output di una scrittura.
const WRITE_OUTPUT_BYTES: usize = 64 * 1024;
/// Limiti di una scrittura.
pub const WRITE_LIMITS: RunLimits<'static> = RunLimits::new(WRITE_TIMEOUT, OutputCap::head(WRITE_OUTPUT_BYTES));
/// Il programma `git`.
pub const GIT_PROGRAM: &str = "git";
/// Tetto dell'output delle query a elenco (storia, branch, file di un commit).
pub const LIST_OUTPUT_BYTES: usize = 1024 * 1024;

/// Opzioni globali di ogni invocazione: niente lock opzionali sull'indice
/// (un `status` periodico non deve confliggere con l'automazione), niente
/// `fsmonitor` (un repository non fidato non esegue comandi suoi), niente
/// colori e percorsi non escapati.
const READ_ONLY_PREFIX: [&str; 8] = [
    "--no-optional-locks",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "color.ui=false",
    "-c",
    "core.quotepath=off",
    "--no-pager",
];

/// Esegue `git <args>` in un repository.
pub trait GitRunner {
    /// `Err` solo se git non parte o scade; un'uscita con errore e' un `GitOut` con `ok == false`.
    fn run(&self, args: &[&str], cap: OutputCap) -> Result<GitOut, String>;

    /// Il repository (cartella) esiste?
    fn dir_exists(&self) -> bool;

    /// Un percorso come lo stampa git (sempre con `/`) nel formato del target.
    fn native_path(&self, git_path: &str) -> String {
        git_path.to_string()
    }
}

/// Il repository `repo` di un workspace, nell'ambiente (Windows o WSL) del workspace.
pub struct RepoRunner {
    ws: Workspace,
    dir: String,
}

impl RepoRunner {
    pub fn new(ws: Workspace, repo: Option<&str>) -> Self {
        let dir = repo_dir(&ws, repo);
        Self { ws, dir }
    }

    /// Una cartella qualsiasi nell'ambiente del workspace (per esempio il worktree di un task).
    pub fn at(ws: Workspace, dir: String) -> Self {
        Self { ws, dir }
    }
}

impl RepoRunner {
    /// Esegue `program <args>` nel repository (stesso timeout e stesso ambiente delle letture git).
    pub fn run_program(&self, program: &str, args: &[&str], cap: OutputCap) -> Result<GitOut, String> {
        self.run_env(program, args, &ENGLISH_MESSAGES, RunLimits::new(READ_TIMEOUT, cap))
    }
}

impl RepoRunner {
    /// Esegue `program <args>` per una scrittura (commit, push, `gh pr create`): senza le opzioni di
    /// sola lettura, con un timeout piu' largo e senza domande interattive.
    pub fn run_write(&self, program: &str, args: &[&str]) -> Result<GitOut, String> {
        self.run_env(program, args, &WRITE_ENV, WRITE_LIMITS)
    }

    /// Esegue `program <args>` con l'ambiente e i limiti scelti dal chiamante.
    pub fn run_env(
        &self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        limits: RunLimits,
    ) -> Result<GitOut, String> {
        run_program_env(&self.ws, &self.dir, program, args, env, limits)
    }

    /// L'ambiente (Windows o WSL) in cui girano i programmi.
    pub fn kind(&self) -> TargetKind {
        self.ws.kind
    }
}

impl GitRunner for RepoRunner {
    fn run(&self, args: &[&str], cap: OutputCap) -> Result<GitOut, String> {
        self.run_program(GIT_PROGRAM, &read_only_args(args), cap)
    }

    fn dir_exists(&self) -> bool {
        crate::automation::path_exists_real(&self.ws, &self.dir)
    }

    fn native_path(&self, git_path: &str) -> String {
        match self.ws.kind {
            TargetKind::Windows if crate::platform::is_windows_style_path(&self.dir) => git_path.replace('/', "\\"),
            TargetKind::Windows => git_path.to_string(),
            TargetKind::Wsl => git_path.to_string(),
        }
    }
}

fn read_only_args<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut full = READ_ONLY_PREFIX.to_vec();
    full.extend_from_slice(args);
    full
}

/// Tetto "primi N byte" per l'output delle query a elenco.
pub fn list_cap() -> OutputCap {
    OutputCap::head(LIST_OUTPUT_BYTES)
}

/// Stdout di un comando riuscito; altrimenti un errore con il contesto (`what`) e lo stderr.
pub fn run_ok(runner: &dyn GitRunner, what: &str, args: &[&str], cap: OutputCap) -> Result<String, String> {
    let out = runner.run(args, cap)?;
    if out.ok {
        Ok(out.stdout)
    } else {
        Err(failure(what, &out))
    }
}

/// Messaggio di errore di un comando fallito.
pub fn failure(what: &str, out: &GitOut) -> String {
    let why = if out.stderr.trim().is_empty() { out.stdout.trim() } else { out.stderr.trim() };
    format!("{what}: {}", crate::validate::clip_chars(why, 300))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_invocation_starts_with_the_read_only_options() {
        let full = read_only_args(&["status", "--porcelain=v2"]);
        assert_eq!(&full[..2], ["--no-optional-locks", "-c"]);
        assert!(full.windows(2).any(|w| w == ["-c", "core.fsmonitor=false"]));
        assert_eq!(&full[full.len() - 2..], ["status", "--porcelain=v2"]);
    }

    #[test]
    fn failure_prefers_stderr_and_falls_back_to_stdout() {
        let out = GitOut { ok: false, stdout: "out".into(), stderr: " boom \n".into(), truncated: false };
        assert_eq!(failure("git log", &out), "git log: boom");
        let out = GitOut { ok: false, stdout: "only out".into(), stderr: String::new(), truncated: false };
        assert_eq!(failure("git log", &out), "git log: only out");
    }
}
