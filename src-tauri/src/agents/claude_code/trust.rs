//! Le cartelle che l'utente ha confermato a Claude Code, lette da `.claude.json`
//! (`projects["<cartella>"].hasTrustDialogAccepted`, verificato con la CLI 2.1.352).
//! Solo lettura: quel file lo riscrive Claude Code. Cio' che non si riesce a leggere
//! vale "non si sa".

use super::config_dir::windows_state_dir;
use crate::platform::{forward_slashes, is_windows_style_path, Target};
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

const STATE_FILE: &str = ".claude.json";
const PROJECTS_KEY: &str = "projects";
const ACCEPTED_KEY: &str = "hasTrustDialogAccepted";
/// Oltre questa dimensione il file non si legge.
const MAX_STATE_BYTES: u64 = 32 * 1024 * 1024;
/// Una distro ferma deve avviarsi; oltre questo tempo si rinuncia.
const WSL_TIMEOUT: Duration = Duration::from_secs(10);
/// Precede il file nell'output: i profili della shell di login possono scrivere prima.
const WSL_MARKER: &str = "__cli_companion_state__";

/// L'utente ha gia' confermato proprio `dir` (nel formato del target)? `None` = non si sa.
pub(super) fn is_confirmed(target: &Target, dir: &str) -> Option<bool> {
    confirmed_in(&read_state(target)?, dir)
}

fn read_state(target: &Target) -> Option<String> {
    match target {
        Target::Windows => read_file(&windows_state_dir().ok()?.join(STATE_FILE)),
        Target::Wsl { .. } => read_in_distro(target),
    }
}

pub(super) fn read_file(path: &Path) -> Option<String> {
    let mut raw = String::new();
    File::open(path).ok()?.take(MAX_STATE_BYTES).read_to_string(&mut raw).ok()?;
    Some(raw)
}

/// Dentro la distro vale il suo `CLAUDE_CONFIG_DIR`, che solo una shell di login conosce.
fn read_in_distro(target: &Target) -> Option<String> {
    let script = format!("printf %s {WSL_MARKER}; cat -- \"${{CLAUDE_CONFIG_DIR:-$HOME}}/{STATE_FILE}\"");
    let output = target.run_timeout("bash", &["-lc", &script], WSL_TIMEOUT).ok()?;
    output.split_once(WSL_MARKER).map(|(_, state)| state.to_string())
}

pub(super) fn confirmed_in(raw: &str, dir: &str) -> Option<bool> {
    let state: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let Some(projects) = state.as_object()?.get(PROJECTS_KEY) else { return Some(false) };
    let wanted = folder_key(dir);
    // Claude Code puo' tenere la stessa cartella due volte (`C:` e `c:`): basta una conferma.
    let accepted = |(folder, project): (&String, &Value)| folder_key(folder) == wanted && project[ACCEPTED_KEY] == true;
    Some(projects.as_object()?.iter().any(accepted))
}

/// La stessa cartella ha la stessa chiave: slash dritti, senza quello finale e, per un
/// percorso di Windows, senza distinguere le maiuscole.
pub(super) fn folder_key(dir: &str) -> String {
    let dir = dir.trim();
    let windows = is_windows_style_path(dir);
    let key = if windows { forward_slashes(dir).to_lowercase() } else { dir.to_string() };
    key.trim_end_matches('/').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = r"C:\Work\App";

    fn state(projects: &str) -> String {
        format!(r#"{{"numStartups":3,"projects":{projects}}}"#)
    }

    #[test]
    fn a_confirmed_folder_is_recognised_however_it_is_written() {
        let raw = state(r#"{"c:/Work/App":{"hasTrustDialogAccepted":true}}"#);
        for dir in [DIR, "C:/Work/App", r"c:\work\app\"] {
            assert_eq!(confirmed_in(&raw, dir), Some(true), "{dir}");
        }
        let twice = r#"{"C:/Work/App":{"hasTrustDialogAccepted":false},"c:/Work/App":{"hasTrustDialogAccepted":true}}"#;
        assert_eq!(confirmed_in(&state(twice), DIR), Some(true));
    }

    #[test]
    fn another_folder_or_a_missing_confirmation_is_not_a_confirmation() {
        for projects in [
            "{}",
            r#"{"C:/Work/Other":{"hasTrustDialogAccepted":true}}"#,
            r#"{"C:/Work":{"hasTrustDialogAccepted":true}}"#,
            r#"{"C:/Work/App/sub":{"hasTrustDialogAccepted":true}}"#,
            r#"{"C:/Work/App":{"hasTrustDialogAccepted":false}}"#,
            r#"{"C:/Work/App":{}}"#,
            r#"{"C:/Work/App":{"hasTrustDialogAccepted":"true"}}"#,
        ] {
            assert_eq!(confirmed_in(&state(projects), DIR), Some(false), "{projects}");
        }
        assert_eq!(confirmed_in("{}", DIR), Some(false));
    }

    #[test]
    fn linux_folders_keep_their_case() {
        let raw = state(r#"{"/home/me/App":{"hasTrustDialogAccepted":true}}"#);
        assert_eq!(confirmed_in(&raw, "/home/me/App/"), Some(true));
        assert_eq!(confirmed_in(&raw, "/home/me/app"), Some(false));
    }

    #[test]
    fn a_malformed_state_is_unknown() {
        let truncated = r#"{"projects":{"C:/Work/App":{"hasTrustDialogAccepted":tr"#;
        for raw in ["", "not json", "[]", r#"{"projects":[]}"#, r#"{"projects":null}"#, truncated] {
            assert_eq!(confirmed_in(raw, DIR), None, "{raw:?}");
        }
    }

    #[test]
    fn a_missing_or_unreadable_file_is_unknown() {
        let dir = std::env::temp_dir().join(format!("cc-trust-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read_file(&dir.join("missing.json")), None);
        assert_eq!(read_file(&dir), None, "una cartella");
        let file = dir.join(STATE_FILE);
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(read_file(&file), None, "non e' UTF-8");
        std::fs::write(&file, "\u{feff}{\"projects\":{\"C:/Work/App\":{\"hasTrustDialogAccepted\":true}}}").unwrap();
        assert_eq!(read_file(&file).and_then(|raw| confirmed_in(&raw, DIR)), Some(true));
        let _ = std::fs::remove_dir_all(dir);
    }
}
