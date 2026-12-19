//! Cio' che si esporta si ritrova uguale, e un export vecchio si legge ancora.

use super::support::*;
use crate::agents::{registry, IntegrationsState, PermissionMode};
use crate::git::WorkspaceSources;
use crate::notify_sounds::{self, NotifySoundKind};
use crate::schedule::{save_schedule, Schedule, Window};
use crate::telegram::TelegramAlerts;
use crate::transfer::bundle;
use crate::transfer::export::prepare;
use crate::transfer::pending;
use crate::transfer::places::Place;
use crate::user_skills::{self, SkillFile, SkillInput};
use crate::workspaces::RepoConfig;
use serde_json::{json, Value};

const FOLDERS: [&str; 2] = ["C:\\Projects\\Sito", "/home/u/vecchio"];

/// Un PC con qualcosa di cambiato in ogni file.
fn configured() -> Pc {
    let pc = Pc::new();
    let dir = &pc.dir;
    let mut site = workspace("ws-a", FOLDERS[0]);
    site.group = Some("Clienti".into());
    site.worker.rules = "Scrivi i test.".into();
    site.worker.permission = PermissionMode::Bypass;
    site.shell = Some("pwsh".into());
    site.use_schedule = true;
    site.default_launch = Some("bot:custom-mio".into());
    site.repos = [(".".to_string(), RepoConfig { setup: vec!["npm ci".into()], ..Default::default() })].into();
    let mut old = wsl_workspace("ws-b", "Ubuntu", FOLDERS[1]);
    old.archived = true;
    pc.add(site);
    pc.add(old);
    pc.add_role("custom-mio", "Mio");
    edit(&pc.defaults, dir, |d| d.worker_permission = PermissionMode::Plan);
    edit(&pc.launches, dir, |l| (l.default_launch, l.show_usage) = (Some("bot:custom-mio".into()), false));
    let agent = registry::all()[0].id().to_string();
    let integrations = IntegrationsState { enabled: vec![agent.clone()], default_agent: agent };
    edit(&pc.integrations, dir, |s| *s = integrations);
    edit(&pc.headroom, dir, |h| (h.enabled, h.port) = (true, 9000));
    edit(pc.search.json(), dir, |s| assert!(s.extend_with(&[search_folder()]).is_empty()));
    let schedule = Schedule {
        enabled: true,
        windows: vec![Window { start: "20:00".into(), end: "23:00".into() }],
        ..Schedule::default()
    };
    save_schedule(dir, &schedule).unwrap();
    *pc.schedule.borrow_mut() = schedule;
    let sound = crate::wav::tests::wav(16_000, 1_600);
    notify_sounds::save(dir, &pc.sounds, NotifySoundKind::Attention, &sound).unwrap();
    pc.alerts.set(TelegramAlerts { task_done: false, ..TelegramAlerts::default() });
    user_skills::save(&user_skills::store_dir(dir), &skill()).unwrap();
    pc
}

/// Assoluta sul sistema che esegue i test.
fn search_folder() -> String {
    if cfg!(windows) { "C:\\Projects" } else { "/projects" }.to_string()
}

fn skill() -> SkillInput {
    SkillInput {
        name: "note".into(),
        description: "Le note di rilascio".into(),
        body: "# Passi".into(),
        files: vec![SkillFile { path: "stile/guida.md".into(), content: "Breve.".into() }],
    }
}

#[test]
fn an_empty_data_folder_gets_the_same_configuration() {
    let source = configured();
    let target = Pc::new().with_folders(&FOLDERS);
    target.import(&source.export(), &replacing()).unwrap();

    let mut expected = source.state();
    if !cfg!(windows) {
        // Il PC finto e' Windows: la cartella di ricerca, che e' del sistema vero, qui non vale.
        expected.search_folders = Default::default();
    }
    assert_eq!(target.state(), expected);
    assert_eq!(target.restarted(), expected);
    assert_eq!(target.alerts.get(), source.alerts.get());
    let store = user_skills::store_dir(&target.dir);
    assert_eq!(user_skills::read(&store, "note").unwrap(), skill());
    let sound = |pc: &Pc| notify_sounds::read(&pc.dir, &pc.sounds, NotifySoundKind::Attention).unwrap();
    assert_eq!(sound(&target), sound(&source));
}

#[test]
fn an_older_export_goes_through_the_migrations_of_each_file() {
    let mut old: Value = serde_json::from_str(&configured().export()).unwrap();
    // Senza busta: la versione 0 di ogni file. I file nati dopo non ci sono.
    let files = old["files"].as_object_mut().unwrap();
    files["workspaces.json"] =
        json!([{ "id": "ws-a", "name": "Sito", "kind": "windows", "path": FOLDERS[0], "created_at": 5 }]);
    files["launch_settings.json"] = json!({ "default_launch": null });
    files.remove("search_folders.json");
    files.remove("bots.json");
    old["repositories"] = json!({});
    old["app_version"] = json!("0.9.0");
    let target = Pc::new().with_folders(&FOLDERS);
    target.import(&old.to_string(), &replacing()).unwrap();
    let state = target.state();
    assert_eq!((state.workspaces.len(), state.workspaces[0].created_at), (1, 5));
    assert!(state.launch_settings.show_usage);
    assert_eq!(state.bots, Default::default());
}

#[test]
fn secrets_never_reach_the_file() {
    const TOKEN: &str = "ghp_0123456789abcdefABCD";
    let pc = configured();
    edit(&pc.headroom, &pc.dir, |h| h.executable = "C:\\Users\\nome\\headroom.exe".into());
    // Cio' che sta nella cartella dati ma non e' configurazione.
    std::fs::write(pc.dir.join("telegram.json"), r#"{"bot":{"id":42424242,"username":"mio_bot"}}"#).unwrap();
    let text = pc.export_with(&|_| {
        let mut sources = cloneable();
        sources.repositories[0].address = format!("https://git.example.com/{TOKEN}/app.git");
        sources
    });
    for secret in [TOKEN, "42424242", "mio_bot", "headroom.exe"] {
        assert!(!text.contains(secret), "{secret}");
    }
    let opened = bundle::read(text.as_bytes()).unwrap();
    let WorkspaceSources { repositories, manual } = opened.config.sources_of("ws-a");
    assert!(repositories.is_empty() && manual.len() == 1);
}

#[test]
fn the_preview_says_what_the_file_holds_and_flags_suspects() {
    let pc = configured();
    let mut risky = workspace("ws-c", "C:\\Projects\\Altro");
    risky.launches[0].command = "deploy --token abcdef123456".into();
    pc.add(risky);
    let config = pc.config(&|_| cloneable());
    let (preview, export) = prepare("1".into(), &config, chrono::Local::now(), Vec::new()).unwrap();
    assert_eq!((preview.workspaces.len(), preview.skills), (3, vec!["note".to_string()]));
    assert_eq!(preview.settings.len(), 10);
    let places: Vec<&str> = preview.suspects.iter().map(|s| s.place.as_str()).collect();
    assert_eq!(places, ["Altro › avvio “Dev”"]);
    assert!(!format!("{:?}", preview.suspects).contains("abcdef123456"));
    assert!(export.file_name.starts_with("cli-companion-") && export.file_name.ends_with(".json"));
}

/// Solo un clone non puo' finire in `.config`: un progetto che c'e' gia' resta dov'e'.
#[test]
fn a_project_already_in_the_configuration_folder_is_exported_and_imported() {
    for folder in ["C:\\Users\\u\\.config\\nvim", "/home/u/.config/nvim"] {
        let source = Pc::new();
        source.add(workspace("ws-a", folder));
        let mut target = Pc::new().with_folders(&[folder]);
        target.host.windows = !folder.starts_with('/');
        target.import(&source.export(), &replacing()).unwrap();
        assert_eq!(target.state().workspaces, source.state().workspaces);
        assert!(target.state().pending.is_empty());

        // Se qui manca aspetta la sua cartella, e la si puo' ancora scegliere.
        let waiting = Pc::new();
        waiting.import(&source.export(), &replacing()).unwrap();
        pending::relocate(&waiting.pending, &waiting.dir, "ws-a", Place::local(folder.into())).unwrap();
        pending::complete(&waiting.pending, waiting.workspaces.json(), &waiting.dir, "ws-a").unwrap();
        assert_eq!(waiting.state().workspaces[0].path, folder);
    }
}

#[test]
fn workspaces_still_waiting_for_a_folder_are_exported_with_the_others() {
    let source = configured();
    let middle = Pc::new();
    middle.import(&source.export(), &replacing()).unwrap();
    assert_eq!((middle.state().workspaces.len(), middle.state().pending.len()), (0, 2));
    let target = Pc::new().with_folders(&FOLDERS);
    target.import(&middle.export(), &replacing()).unwrap();
    assert_eq!(target.state().workspaces, source.state().workspaces);
}
