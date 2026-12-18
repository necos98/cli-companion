//! Un import che non arriva in fondo lascia la configurazione di prima.

use super::support::*;
use crate::notify_sounds::{self, NotifySoundKind};
use crate::telegram::TelegramAlerts;
use crate::transfer::backup::{recover, Backup, BACKUPS_DIR, MARKER};
use crate::user_skills::{self, SkillInput};
use std::path::PathBuf;

fn source() -> Pc {
    let pc = Pc::new();
    pc.add(workspace("ws-a", "C:\\Projects\\Sito"));
    pc.set_headroom_port(1111);
    let sound = crate::wav::tests::wav(16_000, 1_600);
    notify_sounds::save(&pc.dir, &pc.sounds, NotifySoundKind::Ding, &sound).unwrap();
    let skill = SkillInput { name: "nuova".into(), description: "d".into(), body: "b".into(), files: Vec::new() };
    user_skills::save(&user_skills::store_dir(&pc.dir), &skill).unwrap();
    pc.alerts.set(TelegramAlerts { waiting: false, ..TelegramAlerts::default() });
    pc
}

fn target() -> Pc {
    let pc = Pc::new().with_folders(&["C:\\Projects\\Sito"]);
    pc.add(workspace("ws-mio", "C:\\mio"));
    pc
}

fn copies(pc: &Pc) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> =
        std::fs::read_dir(pc.dir.join(BACKUPS_DIR)).unwrap().map(|e| e.unwrap().path()).collect();
    found.sort();
    found
}

#[test]
fn a_failure_at_the_last_step_undoes_everything() {
    let pc = target();
    let (files, state) = (pc.files(), pc.state());
    pc.alerts_fail.set(true);
    let error = pc.import(&source().export(), &replacing()).unwrap_err();
    assert!(error.contains("quella di prima") && error.contains("disco pieno"), "{error}");
    assert_eq!((pc.files(), pc.state(), pc.restarted()), (files, state.clone(), state));
    // Il tentativo fallito non impedisce il successivo.
    pc.alerts_fail.set(false);
    pc.import(&source().export(), &replacing()).unwrap();
    assert_eq!((pc.state().workspaces.len(), pc.state().headroom.port), (2, 1111));
}

#[test]
fn a_change_made_in_the_meantime_stops_the_import() {
    let pc = target();
    let before = pc.state();
    let planned = target().import(&source().export(), &replacing()).unwrap();
    pc.set_headroom_port(3333);
    let files = pc.files();
    assert!(pc.apply(&before, &planned).unwrap_err().contains("nel frattempo"));
    assert_eq!(pc.files(), files);
    assert_eq!(pc.state().headroom.port, 3333);
}

#[test]
fn an_import_interrupted_by_a_crash_is_undone_at_the_next_start() {
    let pc = target();
    let (files, state) = (pc.files(), pc.state());
    assert_eq!(recover(&pc.dir), Ok(false));
    Backup::create(&pc.dir, now()).unwrap();
    // L'app si chiude qui: qualche file e' gia' quello nuovo.
    pc.edit_workspaces(Vec::clear);
    pc.set_headroom_port(1);
    let skill = pc.dir.join("user-skills").join("nuova");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(skill.join("SKILL.md"), "x").unwrap();
    assert!(Backup::create(&pc.dir, now()).is_err(), "un altro import aspetta il ripristino");
    assert_eq!(recover(&pc.dir), Ok(true));
    assert_eq!((pc.files(), pc.restarted()), (files, state));
    assert_eq!(recover(&pc.dir), Ok(false));
}

#[test]
fn a_tampered_marker_never_restores_from_another_folder() {
    let pc = target();
    let root = pc.dir.join(BACKUPS_DIR);
    std::fs::create_dir_all(pc.dir.join("altrove")).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(MARKER), "../altrove").unwrap();
    let files = pc.files();
    assert!(recover(&pc.dir).is_err());
    assert_eq!(pc.files(), files);
}

#[test]
fn every_import_leaves_a_copy_and_only_the_last_ones_are_kept() {
    let pc = target();
    let before = std::fs::read(pc.dir.join("workspaces.json")).unwrap();
    let text = source().export();
    pc.import(&text, &replacing()).unwrap();
    assert_eq!(std::fs::read(copies(&pc)[0].join("workspaces.json")).unwrap(), before);
    for _ in 0..6 {
        pc.import(&text, &replacing()).unwrap();
    }
    assert_eq!(copies(&pc).len(), 5);
}
