//! Un repository git vero in una cartella temporanea, per i test.

use super::runner::RepoRunner;
use crate::platform::TargetKind;
use crate::workspaces::Workspace;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);
/// Orologio dei commit di test (secondi Unix): ogni invocazione di git lo fa
/// avanzare, cosi' due commit consecutivi non cadono mai nello stesso secondo
/// e l'ordine per data della storia e' stabile.
static COMMIT_CLOCK: AtomicI64 = AtomicI64::new(1_700_000_000);

/// `git <args>` in `dir`, con un'identita' fissa, date crescenti e senza firme:
/// stdout, o panico con lo stderr.
pub(super) fn git_in(dir: &Path, args: &[&str]) -> String {
    let date = format!("@{} +0000", COMMIT_CLOCK.fetch_add(1, Ordering::Relaxed));
    let out = Command::new("git")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "core.autocrlf=false"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub(super) struct TempRepo {
    pub dir: PathBuf,
}

impl TempRepo {
    /// Cartella vuota (non ancora un repository).
    pub fn folder(name: &str) -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mc-git-{name}-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    pub fn init(name: &str) -> Self {
        let repo = Self::folder(name);
        repo.git(&["init", "-q", "-b", "main"]);
        repo
    }

    pub fn git(&self, args: &[&str]) -> String {
        git_in(&self.dir, args)
    }

    pub fn write(&self, rel: &str, content: &[u8]) {
        let path = self.dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    pub fn commit_all(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    pub fn runner(&self) -> RepoRunner {
        let ws = Workspace::new("ws".into(), "ws".into(), TargetKind::Windows, path_str(&self.dir));
        RepoRunner::new(ws, None)
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub(super) fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
