//! Dove un clone non deve finire: la configurazione globale di Git, e cio' che si raggiunge dai
//! collegamenti simbolici di un repository. Con git e collegamenti veri.

use super::clone_support::*;
use super::support::*;
use crate::files::dir_link;
use crate::git::link::clone::clone_all;
use crate::git::temp_repo::TempRepo;
use std::path::Path;

/// Un repository il cui file `config`, in `~/.config/git`, e' la configurazione globale di Git.
const CONF: &str = "octo/conf";
const GLOBAL_CONFIG: (&str, &str) = ("config", "[core]\n\tfsmonitor = \"echo pwned > PWNED.txt; false\"\n");
/// Un repository che contiene il collegamento simbolico `x`.
const LINKED: &str = "octo/linked";
const REPOSITORY_LINK: &str = "collegamento simbolico";

/// `git status` in un progetto qualsiasi dell'utente esegue il comando della configurazione globale di `home`?
fn runs_the_command(home: &TempRepo) -> bool {
    let project = TempRepo::init("altro-progetto");
    plain_git_status(&inside(&project, ""), home);
    project.dir.join(PWNED).exists()
}

/// `p/a` e' il clone di un repository che contiene il collegamento `x` verso `target` (relativo a `p/a`).
/// Dove git non estrae i collegamenti (Windows senza privilegi: `x` resta un file di testo) lo stesso
/// collegamento si crea come junction, che non ne richiede: il test non passa mai senza un collegamento vero.
fn clone_with_link(base: &TempRepo, env: &TestEnv, target: &str) {
    env.host_with_link(LINKED, "x", target);
    let project = base.dir.join("p/a");
    clone(env, &inside(base, "p/a"), &[source(".", LINKED)]).unwrap();
    let link = project.join("x");
    if cfg!(windows) {
        println!("Windows: il collegamento del repository si prova come junction");
        std::fs::remove_file(&link).or_else(|_| std::fs::remove_dir(&link)).unwrap();
        // Una junction vuole una destinazione assoluta.
        let mut absolute = project;
        for part in target.split('/').filter(|part| *part != ".") {
            if part == ".." {
                absolute.pop();
            } else {
                absolute.push(part);
            }
        }
        dir_link(&absolute, &link);
    }
    assert!(link.symlink_metadata().unwrap().is_symlink());
}

#[test]
fn a_project_never_becomes_the_global_git_configuration() {
    let control = TempRepo::folder("home");
    control.write(".config/git/config", GLOBAL_CONFIG.1.as_bytes());
    assert!(runs_the_command(&control), "la prova non vale: git non legge la configurazione di HOME");

    for (folder, repo) in [
        (".config/git", "."),
        (".CONFIG/git", "."),
        (".config./git", "."),
        ("config~1/git", "."),
        (".config", "git"),
        ("", ".config/git"),
    ] {
        let (home, env) = setup();
        env.host_with(CONF, &[GLOBAL_CONFIG]);
        // Il primo repository e' innocuo: nemmeno quello si scarica.
        let mut sources = vec![source(repo, CONF)];
        if repo != "." {
            sources.insert(0, source("app", APP));
        }
        let outcome = clone(&env, &inside(&home, folder), &sources);
        assert!(!runs_the_command(&home), "{folder} {repo}: comando eseguito");
        let error = outcome.unwrap_err();
        assert!(error.contains(".config"), "{folder} {repo}: {error}");
        assert!(is_untouched(&home) && env.gh_calls.borrow().is_empty(), "{folder} {repo}");
    }
}

#[test]
fn a_link_of_a_repository_does_not_take_another_project_to_the_global_git_configuration() {
    for (folder, repo) in [("p/a/x/git", "."), ("p/a/x", "git")] {
        let (base, env) = setup();
        env.host_with(CONF, &[GLOBAL_CONFIG]);
        let home = TempRepo { dir: base.dir.join("home") };
        std::fs::create_dir_all(home.dir.join(".config")).unwrap();
        clone_with_link(&base, &env, "../../home/.config");
        let before = files(&base);
        let outcome = clone(&env, &inside(&base, folder), &[source(repo, CONF)]);
        assert!(!runs_the_command(&home), "{folder}: comando eseguito");
        let error = outcome.unwrap_err();
        assert!(error.contains(".config"), "{folder}: {error}");
        assert_eq!(files(&base), before, "{folder}");
    }
}

#[test]
fn a_link_of_a_repository_does_not_take_another_project_anywhere() {
    for (target, folder, why) in [
        (".git", "p/a/x/modules/y", "cartella di servizio"),
        (".git/modules", "p/a/x/y/z", "cartella di servizio"),
        ("../../altrove", "p/a/x/nuova", REPOSITORY_LINK),
        ("../../altrove", "p/a/x", REPOSITORY_LINK),
        (".", "p/a/x/nuova", REPOSITORY_LINK),
        // Il collegamento dell'utente porta nel repository, e da li' si esce con quello del repository.
        ("../../altrove", "utente/a/x/nuova", REPOSITORY_LINK),
        // Un collegamento rotto: non si sa dove porterebbe.
        ("../../assente", "p/a/x", "non si può verificare"),
    ] {
        let (base, env) = setup();
        std::fs::create_dir(base.dir.join("altrove")).unwrap();
        clone_with_link(&base, &env, target);
        std::fs::create_dir_all(base.dir.join("p/a/.git/modules")).unwrap();
        dir_link(&base.dir.join("p"), &base.dir.join("utente"));
        let (before, calls) = (tree(&base.dir), env.gh_calls.borrow().len());
        let error = clone(&env, &inside(&base, folder), &[source(".", APP)]).unwrap_err();
        assert!(error.contains(why), "{target} {folder}: {error}");
        assert_eq!(tree(&base.dir), before, "{target} {folder}");
        assert_eq!(env.gh_calls.borrow().len(), calls, "{target} {folder}");
    }
}

/// Ogni percorso sotto `dir`, `.git` compresa, senza seguire i collegamenti.
fn tree(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
        if entry.file_type().unwrap().is_dir() {
            found.extend(tree(&entry.path()));
        }
        found.push(entry.path());
    }
    found.sort();
    found
}

/// Un altro clone puo' aver portato il collegamento dopo il primo controllo.
#[test]
fn the_destination_is_checked_again_right_before_each_clone() {
    let (base, env) = setup();
    std::fs::create_dir(base.dir.join("altrove")).unwrap();
    clone(&env, &inside(&base, "p/a"), &[source(".", APP)]).unwrap();
    let link_now = |_| dir_link(&base.dir.join("altrove"), &base.dir.join("p/a/x"));
    let error = clone_all(&env, &inside(&base, "p/a/x/nuova"), &[source(".", API)], &link_now).unwrap_err();
    assert!(error.contains(REPOSITORY_LINK), "{error}");
    assert!(std::fs::read_dir(base.dir.join("altrove")).unwrap().next().is_none());
}

#[test]
fn the_links_of_the_user_and_nested_projects_are_cloned() {
    let (base, env) = setup();
    std::fs::create_dir(base.dir.join("disco")).unwrap();
    dir_link(&base.dir.join("disco"), &base.dir.join("progetti"));
    clone(&env, &inside(&base, "progetti/app"), &[source(".", APP)]).unwrap();
    assert!(base.dir.join("disco/app/README.md").exists());

    clone(&env, &inside(&base, "progetti/app/annidato/api"), &[source(".", API)]).unwrap();
    assert!(base.dir.join("disco/app/annidato/api/api.txt").exists());
    clone(&env, &inside(&base, "progetti/gruppo"), &[source("app", APP), source("altri/api", API)]).unwrap();
    assert!(base.dir.join("disco/gruppo/altri/api/api.txt").exists());
}
