//! Un file che non va: si rifiuta senza cambiare nulla.

use super::support::*;
use crate::agents::registry;
use crate::transfer::bundle::{self, MAX_FILE_BYTES};
use serde_json::{json, Value};

fn exported() -> Value {
    let pc = Pc::new();
    pc.add(workspace("ws-a", "C:\\Projects\\Sito"));
    serde_json::from_str(&pc.export()).unwrap()
}

/// Un PC che ha gia' la sua configurazione.
fn target() -> Pc {
    let pc = Pc::new();
    pc.add(workspace("ws-mio", "C:\\mio"));
    pc
}

fn assert_refused(text: &str, why: &str) {
    let pc = target();
    let (files, state) = (pc.files(), pc.state());
    assert!(pc.import(text, &replacing()).is_err(), "accettato: {why}");
    assert_eq!((pc.files(), pc.state()), (files, state), "{why}");
}

#[test]
fn the_unchanged_export_is_accepted() {
    target().import(&exported().to_string(), &replacing()).unwrap();
}

#[test]
fn damaged_foreign_and_oversized_files_are_refused() {
    let text = exported().to_string();
    assert_refused("", "vuoto");
    assert_refused(&text[..text.len() / 2], "troncato");
    assert_refused(r#"{"format":"altro","version":1}"#, "altro formato");
    assert_refused(&format!("{text}{}", " ".repeat(MAX_FILE_BYTES as usize)), "troppo grande");
    assert!(bundle::read(&[0xff, 0xfe, 0x00]).is_err());
}

#[test]
fn voice_choices_travel_and_wild_ones_are_brought_back_within_the_limits() {
    let mut export = exported();
    export["files"]["voice.json"]["data"] = json!({ "mode": "hold", "pause_ms": 60000, "rate": 1, "voice": "Elsa" });
    let pc = target();
    pc.import(&export.to_string(), &replacing()).unwrap();
    let voice = pc.voice.get();
    assert_eq!((voice.mode, voice.pause_ms, voice.rate), (crate::voice::VoiceMode::Hold, 1000, 70));
    assert_eq!(voice.voice.as_deref(), Some("Elsa"));
}

#[test]
fn newer_formats_and_newer_files_are_refused() {
    let mut newer = exported();
    newer["version"] = json!(2);
    newer["campo_nuovo"] = json!({});
    assert!(bundle::read(newer.to_string().as_bytes()).unwrap_err().contains("più recente"));
    assert_refused(&newer.to_string(), "formato");

    let mut newer = exported();
    newer["files"]["workspaces.json"]["schema_version"] = json!(999);
    assert_refused(&newer.to_string(), "schema di un file");

    let mut unknown = exported();
    unknown["files"]["nuove_impostazioni.json"] = json!({ "schema_version": 1, "data": {} });
    assert_refused(&unknown.to_string(), "file sconosciuto");
}

#[test]
fn hostile_values_are_refused() {
    type Change = fn(&mut Value);
    let cases: [(&str, Change); 15] = [
        ("cartella con ..", |b| first(b)["path"] = json!("C:\\Projects\\..\\Windows")),
        ("cartella relativa", |b| first(b)["path"] = json!("Projects")),
        ("percorso di dispositivo", |b| first(b)["path"] = json!("\\\\?\\C:\\x")),
        ("percorso lunghissimo", |b| first(b)["path"] = json!(format!("C:\\{}", "a".repeat(5000)))),
        ("id con un percorso", |b| first(b)["id"] = json!("../../x")),
        ("id ripetuto", |b| {
            let copy = first(b).clone();
            b["files"]["workspaces.json"]["data"].as_array_mut().unwrap().push(copy);
        }),
        ("troppi workspace", |b| {
            let copy = first(b).clone();
            b["files"]["workspaces.json"]["data"] = json!(vec![copy; 1001]);
        }),
        ("workspace illeggibile", |b| first(b)["kind"] = json!("mac")),
        ("repository fuori dal progetto", |b| source(b)["repo"] = json!("../fuori")),
        ("indirizzo che esegue un comando", |b| source(b)["address"] = json!("ext::sh -c calc")),
        ("branch che e' un'opzione", |b| source(b)["branch"] = json!("--upload-pack=calc")),
        ("skill fuori dalla sua cartella", |b| {
            let files = json!([{ "path": "../../evil.md", "content": "x" }]);
            b["skills"] = json!([{ "name": "x", "description": "d", "body": "b", "files": files }]);
        }),
        ("nome di skill con un percorso", |b| {
            b["skills"] = json!([{ "name": "../x", "description": "d", "body": "b", "files": [] }]);
        }),
        ("limite dei task fuori scala", |b| {
            b["files"]["schedule.json"]["data"]["global_max_parallel"] = json!(200);
        }),
        ("suono non valido", |b| b["sounds"] = json!({ "ding": "AAAA" })),
    ];
    for (why, change) in cases {
        let mut bundle = exported();
        change(&mut bundle);
        assert_refused(&bundle.to_string(), why);
    }
}

/// Un export il cui progetto ha questi repository.
fn with_repositories(repos: &[&str]) -> String {
    let mut bundle = exported();
    let template = source(&mut bundle).clone();
    let entry = |repo: &&str| {
        let mut entry = template.clone();
        entry["repo"] = json!(repo);
        entry
    };
    bundle["repositories"]["ws-a"]["repositories"] = repos.iter().map(entry).collect();
    bundle.to_string()
}

fn with_folder(path: &str) -> String {
    let mut bundle = exported();
    first(&mut bundle)["path"] = json!(path);
    bundle.to_string()
}

#[test]
fn service_folders_are_refused() {
    for repo in [
        ".git",
        "sub/.git",
        "sub\\.git",
        ".git/modules/x",
        ".GIT",
        ".git.",
        ".git ./x",
        ".git::$INDEX_ALLOCATION",
        "git~1",
        ".worktrees/x",
        ".. ",
    ] {
        assert_refused(&with_repositories(&[repo]), repo);
    }
    for path in [
        "C:\\Projects\\.git",
        "C:\\Projects\\.git\\x",
        "C:/Projects/.GIT./x",
        "C:\\Projects\\GIT~1\\x",
        "C:\\Projects\\.worktrees\\x",
        "/home/u/.git/x",
    ] {
        assert_refused(&with_folder(path), path);
    }
}

#[test]
fn repositories_inside_one_another_or_repeated_are_refused() {
    for repos in [
        [".", "x/sub"],
        ["x/sub", "."],
        ["a", "a/x/sub"],
        ["a/x/sub", "a"],
        ["A", "a./x"],
        ["a", "a"],
        ["a", "./a/"],
        ["a", "A."],
        [".", "./"],
    ] {
        assert_refused(&with_repositories(&repos), &repos.join(" e "));
    }
}

#[test]
fn the_folders_of_a_real_export_are_accepted() {
    let cases: [&[&str]; 4] =
        [&["."], &["app", "servizi", "app-2"], &[".github", "app.git", "gitlab", "git"], &["git~x", "ab", "a"]];
    for repos in cases {
        let pc = target();
        pc.import(&with_repositories(repos), &replacing()).unwrap();
        let state = pc.state();
        let found: Vec<&str> = state.pending[0].repositories.iter().map(|r| r.repo.as_str()).collect();
        assert_eq!(found, repos);
    }
    for path in ["C:\\Projects\\.github", "C:\\Projects\\app.git", "C:\\gitlab\\app"] {
        let pc = target();
        pc.import(&with_folder(path), &replacing()).unwrap();
        assert_eq!(pc.state().pending[0].workspace.path, path);
    }
}

fn first(bundle: &mut Value) -> &mut Value {
    &mut bundle["files"]["workspaces.json"]["data"][0]
}

fn source(bundle: &mut Value) -> &mut Value {
    &mut bundle["repositories"]["ws-a"]["repositories"][0]
}

#[test]
fn errors_do_not_quote_the_content() {
    let unreadable: [fn(&mut Value); 2] =
        [|b| b["skills"] = json!("ghp_segretissimo"), |b| first(b)["kind"] = json!("ghp_segretissimo")];
    for change in unreadable {
        refusal_without_content(change);
    }
    let refused_values: [fn(&mut Value); 9] = [
        |b| first(b)["path"] = json!("C:\\ghp_segretissimo\\.git"),
        |b| source(b)["repo"] = json!("ghp_segretissimo/.git"),
        |b| source(b)["repo"] = json!("ghp_segretissimo/../x"),
        |b| source(b)["branch"] = json!("ghp_segretissimo..x"),
        |b| first(b)["repos"] = json!({ "ghp_segretissimo/../x": {} }),
        |b| first(b)["repos"] = json!({ "/ghp_segretissimo": {} }),
        |b| first(b)["repos"] = json!({ "app": { "base_branch": "ghp_segretissimo..x" } }),
        |b| first(b)["repos"] = json!({ "app": { "setup": ["ghp_segretissimo\nx"] } }),
        |b| {
            let agent = registry::default_agent().id();
            first(b)["worker_agents"] = json!({ agent: { "allow": ["ghp_segretissimo\nx"] } });
        },
    ];
    for change in refused_values {
        let error = refusal_without_content(change);
        // Il nome del workspace invece serve: dice dove guardare.
        assert!(error.starts_with("workspace “Sito”: "), "{error}");
    }
}

fn refusal_without_content(change: fn(&mut Value)) -> String {
    let mut bundle = exported();
    change(&mut bundle);
    let error = bundle::read(bundle.to_string().as_bytes()).unwrap_err();
    assert!(!error.contains("segretissimo"), "{error}");
    error
}
