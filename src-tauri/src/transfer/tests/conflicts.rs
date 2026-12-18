//! Un PC gia' configurato: niente si perde, niente si duplica.

use super::support::*;
use crate::transfer::plan::{Action, ImportRequest, Outcome};
use crate::user_skills::{self, SkillInput};

fn source() -> Pc {
    let pc = Pc::new();
    pc.add(workspace("ws-a", "C:\\Projects\\Sito"));
    pc.add(workspace("ws-b", "C:\\Projects\\Api"));
    pc
}

const BOTH: [&str; 2] = ["C:\\Projects\\Sito", "C:\\Projects\\Api"];

#[test]
fn importing_twice_changes_nothing_the_second_time() {
    let text = source().export();
    // Una cartella c'e', l'altra e' da clonare.
    let target = Pc::new().with_folders(&BOTH[..1]);
    for replace in [true, false] {
        let request = ImportRequest { replace, ..ImportRequest::default() };
        target.import(&text, &request).unwrap();
        let (state, files) = (target.state(), target.files());
        assert_eq!((state.workspaces.len(), state.pending.len()), (1, 1));
        target.import(&text, &request).unwrap();
        assert_eq!((target.state(), target.files()), (state, files));
    }
}

#[test]
fn a_workspace_already_here_is_kept_or_updated() {
    let text = source().export();
    let target = Pc::new().with_folders(&BOTH);
    let mut mine = workspace("ws-mio", "c:/projects/sito/");
    mine.worker.rules = "Le mie regole".into();
    target.add(mine.clone());

    let merged = target.import(&text, &ImportRequest::default()).unwrap();
    assert_eq!((merged.counts.kept, merged.counts.added), (1, 1));
    assert_eq!(target.state().workspaces[0], mine);

    let request = ImportRequest { workspaces: vec![choose("ws-a", Action::Update)], ..ImportRequest::default() };
    let merged = target.import(&text, &request).unwrap();
    assert_eq!((merged.counts.updated, merged.counts.kept), (1, 1));
    let updated = &target.state().workspaces[0];
    assert_eq!((updated.id.as_str(), updated.path.as_str()), ("ws-mio", "c:/projects/sito/"));
    assert!(updated.worker.rules.is_empty());
    assert_eq!(updated.launches[0].id, "ln-ws-a");
}

#[test]
fn an_id_used_by_another_workspace_is_regenerated() {
    let target = Pc::new().with_folders(&BOTH);
    let mut other = workspace("ws-a", "C:\\altro");
    other.created_at = 1;
    target.add(other.clone());
    target.import(&source().export(), &ImportRequest::default()).unwrap();
    let workspaces = target.state().workspaces;
    assert_eq!(workspaces[0], other);
    assert_eq!((workspaces[1].id.as_str(), workspaces[1].path.as_str()), ("ws-new-1", BOTH[0]));
    assert_eq!(workspaces[2].id, "ws-b");
}

#[test]
fn a_role_with_another_id_keeps_its_default_launches() {
    let source = source();
    source.add_role("custom-x", "Mio");
    source.edit_workspaces(|list| list[0].default_launch = Some("bot:custom-x".into()));
    let target = Pc::new().with_folders(&BOTH);
    target.add_role("custom-x", "Di un altro");
    target.import(&source.export(), &ImportRequest::default()).unwrap();
    let state = target.state();
    let mine = state.bots.agents.iter().find(|b| b.name == "Mio").unwrap();
    assert_ne!(mine.id, "custom-x");
    assert_eq!(state.workspaces[0].default_launch, Some(format!("bot:{}", mine.id)));
}

#[test]
fn merging_keeps_what_was_changed_here_and_replacing_does_not() {
    let source = source();
    source.set_headroom_port(1111);
    edit(&source.launches, &source.dir, |l| l.show_usage = false);
    let skill = |body: &str| SkillInput {
        name: "note".into(),
        description: "Note".into(),
        body: body.into(),
        files: Vec::new(),
    };
    user_skills::save(&user_skills::store_dir(&source.dir), &skill("importata")).unwrap();
    for (replace, port, body) in [(false, 2222, "mia"), (true, 1111, "importata")] {
        let target = Pc::new();
        target.set_headroom_port(2222);
        let store = user_skills::store_dir(&target.dir);
        user_skills::save(&store, &skill("mia")).unwrap();
        target.import(&source.export(), &ImportRequest { replace, ..ImportRequest::default() }).unwrap();
        let state = target.state();
        assert_eq!(state.headroom.port, port);
        assert!(!state.launch_settings.show_usage, "qui era ancora quella di fabbrica");
        assert_eq!(user_skills::read(&store, "note").unwrap().body, body);
    }
}

#[test]
fn skipped_workspaces_are_left_out_and_unknown_choices_refused() {
    let text = source().export();
    let target = Pc::new().with_folders(&BOTH);
    let skip = |id| ImportRequest { workspaces: vec![choose(id, Action::Skip)], ..ImportRequest::default() };
    assert!(target.import(&text, &skip("ws-altro")).is_err());
    assert_eq!(target.import(&text, &skip("ws-a")).unwrap().counts.skipped, 1);
    let state = target.state();
    assert_eq!((state.workspaces.len(), state.workspaces[0].id.as_str(), state.pending.len()), (1, "ws-b", 0));
}

#[test]
fn two_workspaces_cannot_end_in_the_same_folder() {
    let text = source().export();
    let request = ImportRequest { mappings: vec![mapping(BOTH[0], BOTH[1])], ..ImportRequest::default() };
    let target = Pc::new().with_folders(&BOTH);
    let plan = target.plan(&text, &request).unwrap();
    assert_eq!((plan[0].outcome, plan[1].outcome), (Outcome::Found, Outcome::Choose));
    assert!(plan[1].reason.as_ref().unwrap().contains("Sito"));
    target.import(&text, &request).unwrap();
    assert_eq!((target.state().workspaces.len(), target.state().pending.len()), (1, 1));
}
