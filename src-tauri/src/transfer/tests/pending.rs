//! I workspace in attesa di una cartella: si completano una volta sola e senza perdersi.

use super::support::*;
use crate::transfer::pending::{complete, find, relocate, remove};
use crate::transfer::places::Place;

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
