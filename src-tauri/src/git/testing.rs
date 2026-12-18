//! Runner finti per i test: `git` con risposte preparate in base all'inizio degli argomenti, `gh` con
//! una risposta sola.

use super::gh::GhRunner;
use super::runner::GitRunner;
use crate::automation::{GitOut, OutputCap};
use std::cell::RefCell;

struct Reply {
    prefix: Vec<String>,
    out: GitOut,
}

pub(crate) struct FakeRunner {
    replies: Vec<Reply>,
    calls: RefCell<Vec<Vec<String>>>,
    dir_exists: bool,
}

impl FakeRunner {
    pub fn new() -> Self {
        Self { replies: Vec::new(), calls: RefCell::new(Vec::new()), dir_exists: true }
    }

    fn reply(mut self, prefix: &[&str], out: GitOut) -> Self {
        self.replies.push(Reply { prefix: prefix.iter().map(|a| a.to_string()).collect(), out });
        self
    }

    /// Risponde con successo a ogni chiamata che inizia con `prefix`.
    pub fn on(self, prefix: &[&str], stdout: &str) -> Self {
        self.reply(prefix, GitOut { ok: true, stdout: stdout.to_string(), stderr: String::new(), truncated: false })
    }

    /// Risponde con successo e uno stdout tagliato al tetto dell'output.
    pub fn on_truncated(self, prefix: &[&str], stdout: &str) -> Self {
        self.reply(prefix, GitOut { ok: true, stdout: stdout.to_string(), stderr: String::new(), truncated: true })
    }

    /// Risponde con un errore di git.
    pub fn on_fail(self, prefix: &[&str], stderr: &str) -> Self {
        self.reply(prefix, GitOut { ok: false, stdout: String::new(), stderr: stderr.to_string(), truncated: false })
    }

    pub fn without_dir(mut self) -> Self {
        self.dir_exists = false;
        self
    }

    /// Gli argomenti di ogni chiamata, in ordine.
    pub fn calls(&self) -> Vec<Vec<String>> {
        self.calls.borrow().clone()
    }
}

impl GitRunner for FakeRunner {
    fn run(&self, args: &[&str], _cap: OutputCap) -> Result<GitOut, String> {
        self.calls.borrow_mut().push(args.iter().map(|a| a.to_string()).collect());
        self.replies
            .iter()
            .find(|r| args.len() >= r.prefix.len() && args.iter().zip(&r.prefix).all(|(a, p)| a == p))
            .map(|r| r.out.clone())
            .ok_or_else(|| format!("chiamata git inattesa: {args:?}"))
    }

    fn dir_exists(&self) -> bool {
        self.dir_exists
    }
}

/// In prestito: chi lo ha creato puo' ancora leggerne le chiamate.
impl GitRunner for &FakeRunner {
    fn run(&self, args: &[&str], cap: OutputCap) -> Result<GitOut, String> {
        (**self).run(args, cap)
    }

    fn dir_exists(&self) -> bool {
        self.dir_exists
    }
}

/// `gh` finto: la stessa risposta a ogni chiamata.
pub(crate) struct FakeGh {
    pub reply: Result<GitOut, String>,
    pub dir_exists: bool,
    pub calls: RefCell<Vec<Vec<String>>>,
}

impl FakeGh {
    pub fn replying(reply: Result<GitOut, String>) -> Self {
        Self { reply, dir_exists: true, calls: RefCell::new(Vec::new()) }
    }

    pub fn stdout(stdout: &str) -> Self {
        Self::replying(Ok(GitOut { ok: true, stdout: stdout.into(), stderr: String::new(), truncated: false }))
    }

    pub fn failing(stderr: &str) -> Self {
        Self::replying(Ok(GitOut { ok: false, stdout: String::new(), stderr: stderr.into(), truncated: false }))
    }
}

impl GhRunner for FakeGh {
    fn run(&self, args: &[&str]) -> Result<GitOut, String> {
        self.calls.borrow_mut().push(args.iter().map(|a| a.to_string()).collect());
        self.reply.clone()
    }

    fn dir_exists(&self) -> bool {
        self.dir_exists
    }
}

impl GhRunner for &FakeGh {
    fn run(&self, args: &[&str]) -> Result<GitOut, String> {
        (**self).run(args)
    }

    fn dir_exists(&self) -> bool {
        self.dir_exists
    }
}

/// L'output di `git config -z --get-regexp` per queste voci.
pub(crate) fn config_output(entries: &[(&str, &str)]) -> String {
    entries.iter().map(|(key, value)| format!("{key}\n{value}\0")).collect()
}

/// L'output di `gh auth status --json hosts` con questi account su github.com.
pub(crate) fn gh_hosts(logins: &[&str]) -> String {
    let accounts: Vec<_> = logins.iter().map(|login| serde_json::json!({ "login": login })).collect();
    serde_json::json!({ "hosts": { "github.com": accounts } }).to_string()
}
