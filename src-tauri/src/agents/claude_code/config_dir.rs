//! Cartella di configurazione di Claude Code.

use std::path::PathBuf;

/// Una variabile d'ambiente, se c'e' e non e' vuota.
fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn configured_dir() -> Option<PathBuf> {
    var("CLAUDE_CONFIG_DIR")
}

fn user_home() -> Result<PathBuf, String> {
    var("USERPROFILE").or_else(|| var("HOME")).ok_or_else(|| "Cartella utente non trovata.".to_string())
}

/// Cartella `.claude` su Windows: `CLAUDE_CONFIG_DIR` se impostata.
pub(super) fn windows_claude_dir() -> Result<PathBuf, String> {
    configured_dir().map_or_else(|| user_home().map(|home| home.join(".claude")), Ok)
}

/// Cartella del file `.claude.json` su Windows: `CLAUDE_CONFIG_DIR` se impostata,
/// altrimenti la cartella utente (non la sua `.claude`).
pub(super) fn windows_state_dir() -> Result<PathBuf, String> {
    configured_dir().map_or_else(user_home, Ok)
}
