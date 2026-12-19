//! Cio' che serve a provare i cloni: i repository su GitHub, le cartelle e un git come quello dell'utente.

use super::support::*;
use crate::git::link::clone::clone_all;
use crate::git::link::sources::RepoSource;
use crate::git::temp_repo::{path_str, TempRepo};
use std::process::Command;

pub const API: &str = "octo/api";
/// Il file che il comando dell'attaccante crea nel repository: innocuo, dice solo che e' partito.
pub const PWNED: &str = "PWNED.txt";

pub fn source(repo: &str, full_name: &str) -> RepoSource {
    let address = format!("https://github.com/{full_name}.git");
    RepoSource { repo: repo.into(), address, branch: Some("main".into()) }
}

/// Una cartella che contiene i progetti, con due repository su GitHub.
pub fn setup() -> (TempRepo, TestEnv) {
    let parent = TempRepo::folder("clone");
    let env = TestEnv::new(&parent);
    env.host_with(APP, &[("README.md", "app\n")]);
    env.host_with(API, &[("api.txt", "api\n")]);
    env.reply("auth status", Ok(done(r#"{"hosts":{"github.com":[{"login":"octo","active":true}]}}"#)));
    (parent, env)
}

pub fn clone(env: &TestEnv, dir: &str, sources: &[RepoSource]) -> Result<(), String> {
    clone_all(env, dir, sources, &|_| {})
}

pub fn inside(parent: &TempRepo, name: &str) -> String {
    path_str(&parent.dir.join(name))
}

pub fn is_untouched(parent: &TempRepo) -> bool {
    files(parent).is_empty()
}

/// Cio' che fa un terminale, un agente o un worker: git senza le opzioni di sicurezza dell'app, con la
/// configurazione globale di `home` e mai con quella vera.
pub fn plain_git_status(dir: &str, home: &TempRepo) {
    let out = Command::new("git")
        .args(["status", "--short"])
        .current_dir(dir)
        .env("HOME", &home.dir)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("GIT_CONFIG_GLOBAL")
        .output()
        .unwrap();
    // Con il comando dell'attaccante git puo' anche fallire: conta solo se e' partito.
    drop(out);
}
