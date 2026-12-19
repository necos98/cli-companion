//! Cartelle diverse: radice, unita', distro e sistema operativo.

use super::support::*;
use crate::git::{FolderState, WorkspaceSources};
use crate::platform::TargetKind;
use crate::transfer::places::{Host, Place, RootMapping};
use crate::transfer::plan::{ImportRequest, Outcome, WorkspaceChoice};

fn source() -> Pc {
    let pc = Pc::new();
    pc.add(workspace("ws-a", "C:\\Projects\\Sito"));
    pc.add(workspace("ws-b", "C:\\Projects\\Clienti\\Api"));
    pc.add(workspace("ws-c", "Y:\\rete"));
    pc.add(wsl_workspace("ws-d", "Debian", "/home/u/d"));
    pc
}

fn paths(pc: &Pc) -> Vec<String> {
    let state = pc.state();
    state.workspaces.iter().chain(state.pending.iter().map(|p| &p.workspace)).map(|w| w.path.clone()).collect()
}

#[test]
fn another_root_points_to_the_right_folders() {
    let request =
        ImportRequest { mappings: vec![mapping("C:\\Projects", "D:\\Lavoro"), mapping("Y:\\", "Z:\\")], ..replacing() };
    let target = Pc::new().with_folders(&["D:\\Lavoro\\Sito", "D:\\Lavoro\\Clienti\\Api", "Z:\\rete"]);
    target.import(&source().export(), &request).unwrap();
    assert_eq!(paths(&target), ["D:\\Lavoro\\Sito", "D:\\Lavoro\\Clienti\\Api", "Z:\\rete", "/home/u/d"]);
    assert_eq!(target.state().pending.len(), 1, "la distro Debian qui non c'e'");
}

#[test]
fn each_workspace_gets_its_outcome() {
    let mut target = Pc::new().with_folders(&["C:\\Projects\\Sito"]);
    target.folders.insert("c:/projects/clienti/api".into(), FolderState::Empty);
    let text = source().export_with(&|ws| if ws.id == "ws-c" { WorkspaceSources::default() } else { cloneable() });
    let plan = target.plan(&text, &ImportRequest::default()).unwrap();
    let outcomes: Vec<Outcome> = plan.iter().map(|p| p.outcome).collect();
    assert_eq!(outcomes, [Outcome::Found, Outcome::Clone, Outcome::Choose, Outcome::Choose]);
}

#[test]
fn the_distro_can_change_and_a_single_folder_can_be_chosen() {
    let ubuntu = |path: &str| Place { kind: TargetKind::Wsl, path: path.into(), distro: Some("Ubuntu".into()) };
    let debian = Place { distro: Some("Debian".into()), ..ubuntu("/home/u") };
    let target = Pc::new().with_folders(&["/home/io/d", "E:\\sito"]);
    let place = Some(Place::local("E:\\sito".into()));
    let request = ImportRequest {
        mappings: vec![RootMapping { from: debian, to: ubuntu("/home/io") }],
        workspaces: vec![WorkspaceChoice { id: "ws-a".into(), place, action: None }],
        replace: true,
    };
    target.import(&source().export(), &request).unwrap();
    let state = target.state();
    let places: Vec<(&str, Option<&str>)> =
        state.workspaces.iter().map(|w| (w.path.as_str(), w.distro.as_deref())).collect();
    assert_eq!(places, [("E:\\sito", None), ("/home/io/d", Some("Ubuntu"))]);
}

#[test]
fn hostile_destinations_are_refused() {
    let text = source().export();
    for to in ["D:\\..\\x", "D:\\.git", "D:\\app\\.GIT.\\x"] {
        let bad = ImportRequest { mappings: vec![mapping("C:\\Projects", to)], ..replacing() };
        assert!(Pc::new().import(&text, &bad).is_err(), "{to}");
    }
    for path in ["relativa", "D:\\app\\.git", "D:\\app\\.worktrees\\x"] {
        let place = Some(Place::local(path.into()));
        let choice = WorkspaceChoice { id: "ws-a".into(), place, action: None };
        let bad = ImportRequest { workspaces: vec![choice], ..replacing() };
        assert!(Pc::new().plan(&text, &bad).is_err(), "{path}");
    }
}

/// Su Linux `\` fa parte del nome; spostando la cartella su Windows diventerebbe un separatore.
#[test]
fn a_linux_name_cannot_become_another_folder_on_windows() {
    for path in ["/srv/x\\.git", "/srv/x\\..\\..\\y"] {
        let source = Pc::new();
        source.add(workspace("ws-a", "/srv/app"));
        let text = source.export().replace("/srv/app", &path.replace('\\', "\\\\"));
        let request = ImportRequest { mappings: vec![mapping("/srv", "D:\\Lavoro")], ..replacing() };
        let target = Pc::new();
        assert!(target.import(&text, &request).is_err(), "{path}");
        assert!(paths(&target).is_empty(), "{path}");
    }
}

#[test]
fn a_windows_export_opens_on_linux_without_what_does_not_apply() {
    let source = source();
    source.edit_workspaces(|list| {
        list[0].shell = Some("pwsh".into());
        list[3].shell = Some("zsh".into());
    });
    let mut linux = Pc::new().with_folders(&["/home/u/d", "/srv/Sito"]);
    linux.host = Host { windows: false, distros: Vec::new() };
    let request = ImportRequest { mappings: vec![mapping("C:\\Projects", "/srv")], ..replacing() };
    linux.import(&source.export(), &request).unwrap();
    let state = linux.state();
    let found: Vec<_> = state.workspaces.iter().map(|w| (w.kind, w.path.as_str(), w.shell.as_deref())).collect();
    assert_eq!(found, [(TargetKind::Windows, "/srv/Sito", None), (TargetKind::Windows, "/home/u/d", Some("zsh"))]);
    assert!(state.workspaces.iter().all(|w| w.distro.is_none()));
    // `Y:\` non ha un posto qui: aspetta una cartella.
    assert!(state.pending.iter().any(|p| p.workspace.path == "Y:\\rete"));
}
