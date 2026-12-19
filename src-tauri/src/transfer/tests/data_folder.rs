//! Un file di dati nuovo va dichiarato in `data_files`: incluso nell'export o escluso.

use super::support::*;
use crate::transfer::data_files::{included_names, Role, DATA_ENTRIES, PENDING_FILE};
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// Dove nascono i file con un nome deciso a runtime, uno per workspace: le loro cartelle sono escluse.
const NAMED_FILES: [&str; 2] = ["board/persist.rs", "project/files.rs"];
/// Un formato senza un file nella cartella dati: la board sta in `boards/<id>.json`.
const FORMAT_ONLY: &str = "board.json";
/// I file versionati di oggi: se la ricerca ne trova meno, non sta piu' guardando il codice giusto.
const KNOWN_FILES: usize = 14;

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() && name != "tests" {
            sources(&path, found);
        } else if name.ends_with(".rs") && name != "tests.rs" {
            found.push(path);
        }
    }
}

/// Il codice dell'app, senza i test in fondo ai file.
fn production_code() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    let read = |path: PathBuf| {
        let text = std::fs::read_to_string(&path).unwrap();
        let code = text.split("\nmod tests {").next().unwrap_or_default().to_string();
        (path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/"), code)
    };
    files.into_iter().map(read).collect()
}

/// Il primo argomento di ogni `JsonFile::new`.
fn file_names(code: &str) -> impl Iterator<Item = &str> {
    code.split("JsonFile::new(").skip(1).map(|rest| rest.trim_start().split(',').next().unwrap_or_default())
}

#[test]
fn every_data_file_is_declared_as_included_or_excluded() {
    let declared: HashSet<&str> = DATA_ENTRIES.iter().map(|e| e.name).collect();
    assert_eq!(declared.len(), DATA_ENTRIES.len(), "voci ripetute");
    let mut seen = 0;
    for (file, code) in production_code().iter().filter(|(file, _)| !file.starts_with("store/")) {
        for argument in file_names(code) {
            let name = argument.trim_matches('"');
            let known = declared.contains(name) || name == FORMAT_ONLY || argument == "PENDING_FILE";
            assert!(known, "{file}: dichiara {name} in transfer/data_files.rs, incluso nell'export o escluso");
            seen += 1;
        }
        let named = code.contains("JsonFile::named(");
        assert!(!named || NAMED_FILES.contains(&file.as_str()), "{file}: dichiara la cartella in data_files.rs");
    }
    assert!(seen >= KNOWN_FILES, "la ricerca dei file non funziona piu': trovati {seen}");
}

#[test]
fn the_export_holds_exactly_the_included_files() {
    let export: Value = serde_json::from_str(&Pc::new().export()).unwrap();
    let exported: BTreeSet<&str> = export["files"].as_object().unwrap().keys().map(String::as_str).collect();
    let included: BTreeSet<&str> =
        included_names().filter(|name| name.ends_with(".json") && *name != PENDING_FILE).collect();
    assert_eq!(exported, included);
}

#[test]
fn account_data_and_histories_stay_here() {
    let excluded: HashSet<&str> = DATA_ENTRIES.iter().filter(|e| e.role == Role::Excluded).map(|e| e.name).collect();
    for name in ["telegram.json", "session.json", "scrollback", "boards", "projects", "dictation", "voice"] {
        assert!(excluded.contains(name), "{name}");
    }
}
