//! I workspace in attesa di una cartella: si completano una volta sola e senza perdersi.

use super::support::*;
use crate::automation::CancelFlag;
use crate::git::{clone_workspace, RepoSource};
use crate::transfer::pending::{complete, find, relocate, remove};
use crate::transfer::places::Place;
use std::cell::Cell;

fn waiting() -> Pc {
    let source = Pc::new();
    source.add(workspace("ws-a", "C:\\Projects\\Sito"));
    let target = Pc::new();
    target.import(&source.export(), &replacing()).unwrap();
    target
}

fn complete_it(pc: &Pc) -> Result<(), String> {
    complete(&pc.pending, pc.workspaces.json(), &pc.dir, "ws-a")
}

#[test]
fn a_chosen_folder_completes_the_workspace() {
    let pc = waiting();
    relocate(&pc.pending, &pc.dir, "ws-a", Place::local("D:\\qui".into())).unwrap();
    complete_it(&pc).unwrap();
    let state = pc.restarted();
    assert!(state.pending.is_empty());
    assert_eq!((state.workspaces[0].id.as_str(), state.workspaces[0].path.as_str()), ("ws-a", "D:\\qui"));
    assert!(complete_it(&pc).is_err());
}

#[test]
fn a_folder_of_another_workspace_is_refused_and_the_entry_stays() {
    let pc = waiting();
    pc.add(workspace("ws-mio", "c:\\projects\\SITO"));
    let error = complete_it(&pc).unwrap_err();
    assert!(error.contains("SITO"), "{error}");
    assert!(find(&pc.pending, "ws-a").is_ok() && pc.state().workspaces.len() == 1);
}

#[test]
fn a_completion_interrupted_after_the_first_write_does_not_duplicate() {
    let pc = waiting();
    pc.add(find(&pc.pending, "ws-a").unwrap().workspace);
    complete_it(&pc).unwrap();
    assert_eq!((pc.state().workspaces.len(), pc.state().pending.len()), (1, 0));
}

#[test]
fn a_removed_entry_is_gone_after_a_restart() {
    let pc = waiting();
    remove(&pc.pending, &pc.dir, "ws-a").unwrap();
    assert!(pc.restarted().pending.is_empty());
}

/// Un import fatto prima che questi valori si rifiutassero li ha gia' salvati.
#[test]
fn an_unsafe_source_saved_before_is_not_cloned_and_the_entry_stays() {
    let unreachable = |repo: &str| RepoSource {
        repo: repo.into(),
        address: "https://repository.invalid/octo/app.git".into(),
        branch: None,
    };
    for (folder, repos, why) in [
        ("app", vec![".git"], "cartella di servizio"),
        ("app", vec!["a", "a/x/sub"], "sta dentro l'altro"),
        (".git", vec!["."], "cartella di servizio"),
        (".config/git", vec!["."], ".config"),
        (".config", vec!["git"], ".config"),
        ("app", vec!["a", ".config/git"], ".config"),
    ] {
        let pc = waiting();
        let projects = pc.dir.join("progetti");
        std::fs::create_dir(&projects).unwrap();
        edit(&pc.pending, &pc.dir, |list| {
            list[0].workspace.path = projects.join(folder).to_string_lossy().into_owned();
            list[0].repositories = repos.iter().map(|repo| unreachable(repo)).collect();
        });
        let saved = pc.restarted().pending.remove(0);
        let started = Cell::new(false);
        let outcome = clone_workspace(&saved.workspace, &saved.repositories, CancelFlag::default(), &|_| {
            started.set(true);
        });
        let error = outcome.unwrap_err();
        assert!(error.contains(why), "{folder} {repos:?}: {error}");
        assert!(!started.get() && std::fs::read_dir(&projects).unwrap().next().is_none(), "{folder} {repos:?}");
        assert_eq!(pc.restarted().pending, [saved]);
    }
}
