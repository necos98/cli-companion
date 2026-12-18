//! Consegna dal pannello della sessione: commit dei file scelti, push del branch e pull
//! request con GitHub CLI. Sono le uniche scritture del modulo Git; ognuna lavora sulla
//! radice dell'editor (il checkout di un repository o il worktree di un task) e non fa nulla
//! di piu' di quello che il nome dice: niente `add` di file non scelti, niente `--force`,
//! niente cambio di branch.
//!
//! `Writer` e' il confine con il processo (sostituibile nei test); le regole (messaggio,
//! percorsi, riconoscimento di una pull request gia' aperta) sono funzioni pure.

use super::gh_errors::{is_missing, is_unauthenticated, not_started, GH_MISSING, GH_NOT_AUTHENTICATED};
use super::gh_login::{linked_account, run_gh_as, GH_PROGRAM};
use super::input::repo_path;
use super::runner::{failure, RepoRunner, GIT_PROGRAM, WRITE_LIMITS};
use crate::automation::GitOut;
use crate::files::{root_runner, FilesRoot};
use tauri::AppHandle;

const GIT: &str = GIT_PROGRAM;
const GH: &str = GH_PROGRAM;
const MAX_MESSAGE_CHARS: usize = 5_000;
const MAX_TITLE_CHARS: usize = 256;
const MAX_PATHS: usize = 500;

/// Esegue un programma (`git` o `gh`) nella radice.
pub(super) trait Writer {
    /// `Err` solo se il programma non parte o scade; un'uscita con errore e' un `GitOut` con `ok == false`.
    fn write(&self, program: &str, args: &[&str]) -> Result<GitOut, String>;
}

impl Writer for RepoRunner {
    fn write(&self, program: &str, args: &[&str]) -> Result<GitOut, String> {
        // `gh` usa l'account con cui il repository e' stato collegato, se c'e'; per `git` ci pensa la
        // configurazione del repository (vedi `link::credentials`).
        let account = if program == GH { linked_account(self)? } else { None };
        match account {
            Some(account) => run_gh_as(self, &account, args, WRITE_LIMITS),
            None => self.run_write(program, args),
        }
    }
}

/// Stdout di un comando riuscito; altrimenti un errore con il contesto (`what`) e lo stderr.
fn run_ok(w: &dyn Writer, what: &str, program: &str, args: &[&str]) -> Result<String, String> {
    let out = w.write(program, args)?;
    if out.ok {
        Ok(out.stdout)
    } else {
        Err(failure(what, &out))
    }
}

/// Il messaggio del commit: non vuoto, senza NUL, di lunghezza ragionevole.
pub(super) fn commit_message(message: &str) -> Result<&str, String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("scrivi il messaggio del commit".to_string());
    }
    if message.contains('\0') || message.chars().count() > MAX_MESSAGE_CHARS {
        return Err("il messaggio del commit non è valido o è troppo lungo".to_string());
    }
    Ok(message)
}

/// I percorsi da consegnare: almeno uno, ognuno relativo e dentro il repository.
pub(super) fn commit_paths(paths: &[String]) -> Result<Vec<&str>, String> {
    if paths.is_empty() {
        return Err("nessun file da consegnare".to_string());
    }
    if paths.len() > MAX_PATHS {
        return Err(format!("troppi file da consegnare (massimo {MAX_PATHS})"));
    }
    paths.iter().map(|p| repo_path(p)).collect()
}

fn add_args<'a>(paths: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["--literal-pathspecs", "add", "-A", "--"];
    args.extend_from_slice(paths);
    args
}

fn commit_args<'a>(message: &'a str, paths: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["--literal-pathspecs", "commit", "-m", message, "--"];
    args.extend_from_slice(paths);
    args
}

/// Aggiunge e committa solo i `paths`; risponde con l'hash corto del nuovo commit.
pub(super) fn commit(w: &dyn Writer, paths: &[String], message: &str) -> Result<String, String> {
    let message = commit_message(message)?;
    let paths = commit_paths(paths)?;
    run_ok(w, "git add", GIT, &add_args(&paths))?;
    run_ok(w, "git commit", GIT, &commit_args(message, &paths))?;
    let head = run_ok(w, "git rev-parse", GIT, &["rev-parse", "--short", "HEAD"])?;
    Ok(head.trim().to_string())
}

/// Il push del branch corrente; se non ha ancora un upstream lo crea su `origin`. Risponde con il nome del branch.
pub(super) fn push(w: &dyn Writer) -> Result<String, String> {
    let branch = run_ok(w, "git rev-parse", GIT, &["rev-parse", "--abbrev-ref", "HEAD"])?.trim().to_string();
    if branch.is_empty() || branch == "HEAD" {
        return Err("il repository non è su un branch: impossibile fare il push".to_string());
    }
    let upstream = w.write(GIT, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"])?;
    let args: &[&str] = if upstream.ok { &["push"] } else { &["push", "-u", "origin", "HEAD"] };
    run_ok(w, "git push", GIT, args)?;
    Ok(branch)
}

/// Il primo indirizzo web che compare nel testo.
fn first_url(text: &str) -> Option<String> {
    text.split_whitespace().find(|w| w.starts_with("https://") || w.starts_with("http://")).map(str::to_string)
}

/// Se `gh` dice che la pull request esiste gia', il suo indirizzo.
pub(super) fn existing_pr_url(stderr: &str) -> Option<String> {
    if stderr.to_lowercase().contains("already exists") {
        first_url(stderr)
    } else {
        None
    }
}

/// Apre la pull request del branch corrente (il branch dev'essere gia' sul remote); se esiste gia'
/// risponde con la sua. Risponde con l'indirizzo.
pub(super) fn pr_create(w: &dyn Writer, title: &str, body: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() || title.contains('\0') || title.chars().count() > MAX_TITLE_CHARS {
        return Err("il titolo della pull request non è valido".to_string());
    }
    if body.contains('\0') || body.chars().count() > MAX_MESSAGE_CHARS {
        return Err("la descrizione della pull request non è valida".to_string());
    }
    let title_arg = format!("--title={title}");
    let body_arg = format!("--body={body}");
    let out = match w.write(GH, &["pr", "create", &title_arg, &body_arg]) {
        Ok(out) => out,
        Err(e) if not_started(&e) => return Err(GH_MISSING.to_string()),
        Err(e) => return Err(e),
    };
    if out.ok {
        return Ok(first_url(&out.stdout).unwrap_or_else(|| out.stdout.trim().to_string()));
    }
    if let Some(url) = existing_pr_url(&out.stderr) {
        return Ok(url);
    }
    if is_missing(&out.stderr) {
        return Err(GH_MISSING.to_string());
    }
    if is_unauthenticated(&out.stderr) {
        return Err(GH_NOT_AUTHENTICATED.to_string());
    }
    Err(failure("gh pr create", &out))
}

/// Aggiunge e committa i file scelti della radice (checkout o worktree); risponde con l'hash corto.
#[tauri::command]
pub async fn git_commit(
    app: AppHandle,
    workspace_id: String,
    root: FilesRoot,
    paths: Vec<String>,
    message: String,
) -> Result<String, String> {
    crate::blocking(move || commit(&root_runner(&app, &workspace_id, &root)?, &paths, &message)).await
}

/// Push del branch corrente della radice (con upstream su `origin` se manca); risponde con il branch.
#[tauri::command]
pub async fn git_push(app: AppHandle, workspace_id: String, root: FilesRoot) -> Result<String, String> {
    crate::blocking(move || push(&root_runner(&app, &workspace_id, &root)?)).await
}

/// Apre la pull request del branch corrente con GitHub CLI; risponde con il suo indirizzo.
#[tauri::command]
pub async fn git_pr_create(
    app: AppHandle,
    workspace_id: String,
    root: FilesRoot,
    title: String,
    body: String,
) -> Result<String, String> {
    crate::blocking(move || pr_create(&root_runner(&app, &workspace_id, &root)?, &title, &body)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeWriter {
        replies: Vec<(Vec<String>, Result<GitOut, String>)>,
        calls: RefCell<Vec<Vec<String>>>,
    }

    fn ok(stdout: &str) -> Result<GitOut, String> {
        Ok(GitOut { ok: true, stdout: stdout.into(), stderr: String::new(), truncated: false })
    }

    fn fail(stderr: &str) -> Result<GitOut, String> {
        Ok(GitOut { ok: false, stdout: String::new(), stderr: stderr.into(), truncated: false })
    }

    impl FakeWriter {
        fn new() -> Self {
            Self { replies: Vec::new(), calls: RefCell::new(Vec::new()) }
        }

        /// Risposta alle chiamate il cui `program arg…` inizia con `prefix`.
        fn on(mut self, prefix: &[&str], reply: Result<GitOut, String>) -> Self {
            self.replies.push((prefix.iter().map(|a| a.to_string()).collect(), reply));
            self
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.calls.borrow().clone()
        }
    }

    impl Writer for FakeWriter {
        fn write(&self, program: &str, args: &[&str]) -> Result<GitOut, String> {
            let mut call = vec![program.to_string()];
            call.extend(args.iter().map(|a| a.to_string()));
            self.calls.borrow_mut().push(call.clone());
            self.replies
                .iter()
                .find(|(prefix, _)| call.len() >= prefix.len() && call.iter().zip(prefix).all(|(a, p)| a == p))
                .map(|(_, reply)| reply.clone())
                .unwrap_or_else(|| Err(format!("chiamata inattesa: {call:?}")))
        }
    }

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn the_message_must_be_filled_in_and_sane() {
        assert_eq!(commit_message("  Correggi il bug \n").unwrap(), "Correggi il bug");
        assert!(commit_message("   ").is_err());
        assert!(commit_message("a\0b").is_err());
        assert!(commit_message(&"x".repeat(MAX_MESSAGE_CHARS + 1)).is_err());
    }

    #[test]
    fn paths_are_relative_and_inside_the_repository() {
        assert_eq!(commit_paths(&paths(&["src/a.ts", "b.md"])).unwrap(), ["src/a.ts", "b.md"]);
        assert!(commit_paths(&[]).is_err());
        assert!(commit_paths(&paths(&["../fuori.txt"])).is_err());
        assert!(commit_paths(&paths(&["/etc/passwd"])).is_err());
    }

    #[test]
    fn commit_adds_and_commits_only_the_chosen_files() {
        let w = FakeWriter::new()
            .on(&["git", "--literal-pathspecs", "add"], ok(""))
            .on(&["git", "--literal-pathspecs", "commit"], ok("[main abc1234] msg"))
            .on(&["git", "rev-parse"], ok("abc1234\n"));
        assert_eq!(commit(&w, &paths(&["src/a.ts"]), "msg").unwrap(), "abc1234");
        let calls = w.calls();
        assert_eq!(calls[0], ["git", "--literal-pathspecs", "add", "-A", "--", "src/a.ts"]);
        assert_eq!(calls[1], ["git", "--literal-pathspecs", "commit", "-m", "msg", "--", "src/a.ts"]);
    }

    #[test]
    fn a_failed_commit_reports_git_and_skips_the_hash() {
        let w = FakeWriter::new()
            .on(&["git", "--literal-pathspecs", "add"], ok(""))
            .on(&["git", "--literal-pathspecs", "commit"], fail("nothing to commit"));
        assert_eq!(commit(&w, &paths(&["a.ts"]), "msg").unwrap_err(), "git commit: nothing to commit");
        assert_eq!(w.calls().len(), 2);
    }

    #[test]
    fn nothing_runs_with_an_invalid_message_or_path() {
        let w = FakeWriter::new();
        assert!(commit(&w, &paths(&["a.ts"]), " ").is_err());
        assert!(commit(&w, &paths(&["../a.ts"]), "msg").is_err());
        assert!(w.calls().is_empty());
    }

    #[test]
    fn push_uses_the_existing_upstream() {
        let w = FakeWriter::new()
            .on(&["git", "rev-parse", "--abbrev-ref", "HEAD"], ok("task/x\n"))
            .on(&["git", "rev-parse", "--abbrev-ref", "--symbolic-full-name"], ok("origin/task/x\n"))
            .on(&["git", "push"], ok(""));
        assert_eq!(push(&w).unwrap(), "task/x");
        assert_eq!(w.calls().last().unwrap(), &["git", "push"]);
    }

    #[test]
    fn push_creates_the_upstream_on_origin_when_missing() {
        let w = FakeWriter::new()
            .on(&["git", "rev-parse", "--abbrev-ref", "HEAD"], ok("task/x\n"))
            .on(&["git", "rev-parse", "--abbrev-ref", "--symbolic-full-name"], fail("no upstream configured"))
            .on(&["git", "push"], ok(""));
        push(&w).unwrap();
        assert_eq!(w.calls().last().unwrap(), &["git", "push", "-u", "origin", "HEAD"]);
    }

    #[test]
    fn push_refuses_a_detached_head() {
        let w = FakeWriter::new().on(&["git", "rev-parse"], ok("HEAD\n"));
        assert!(push(&w).unwrap_err().contains("non è su un branch"));
        assert_eq!(w.calls().len(), 1);
    }

    #[test]
    fn a_failed_push_reports_git() {
        let w = FakeWriter::new()
            .on(&["git", "rev-parse", "--abbrev-ref", "HEAD"], ok("main\n"))
            .on(&["git", "rev-parse", "--abbrev-ref", "--symbolic-full-name"], ok("origin/main\n"))
            .on(&["git", "push"], fail("rejected"));
        assert_eq!(push(&w).unwrap_err(), "git push: rejected");
    }

    #[test]
    fn a_new_pull_request_answers_with_its_url() {
        let w = FakeWriter::new().on(&["gh", "pr", "create"], ok("\nhttps://github.com/o/r/pull/7\n"));
        assert_eq!(pr_create(&w, " Titolo ", "Corpo").unwrap(), "https://github.com/o/r/pull/7");
        assert_eq!(w.calls()[0], ["gh", "pr", "create", "--title=Titolo", "--body=Corpo"]);
    }

    #[test]
    fn an_existing_pull_request_answers_with_its_url() {
        let stderr =
            "a pull request for branch \"x\" into branch \"main\" already exists:\nhttps://github.com/o/r/pull/3";
        let w = FakeWriter::new().on(&["gh"], fail(stderr));
        assert_eq!(pr_create(&w, "T", "").unwrap(), "https://github.com/o/r/pull/3");
    }

    #[test]
    fn gh_problems_have_a_plain_message() {
        let spawn = FakeWriter::new().on(&["gh"], Err("gh pr create: file non trovato (os error 2)".into()));
        assert_eq!(pr_create(&spawn, "T", "").unwrap_err(), GH_MISSING);
        let distro = FakeWriter::new().on(&["gh"], fail("env: 'gh': No such file or directory"));
        assert_eq!(pr_create(&distro, "T", "").unwrap_err(), GH_MISSING);
        let auth = FakeWriter::new().on(&["gh"], fail("To get started with GitHub CLI, please run:  gh auth login"));
        assert_eq!(pr_create(&auth, "T", "").unwrap_err(), GH_NOT_AUTHENTICATED);
        let other = FakeWriter::new().on(&["gh"], fail("GraphQL: boom"));
        assert_eq!(pr_create(&other, "T", "").unwrap_err(), "gh pr create: GraphQL: boom");
    }

    #[test]
    fn an_empty_title_runs_nothing() {
        let w = FakeWriter::new();
        assert!(pr_create(&w, "  ", "").is_err());
        assert!(w.calls().is_empty());
    }
}
