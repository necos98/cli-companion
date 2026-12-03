//! Validazione dei percorsi che arrivano dal frontend e verifica che un percorso
//! risolto resti dentro la radice. Funzioni pure: la risoluzione vera (symlink
//! compresi) e' del `FileSystem`.

use crate::platform::TargetKind;
use crate::validate::{clip, is_absolute_like};
use std::path::{Component, Path};

/// Lunghezza massima di un percorso relativo (in byte).
pub const MAX_REL_PATH_BYTES: usize = 4096;
/// Cartelle di servizio (git e worktree dei task): non si elencano, non si leggono, non si aprono.
const SERVICE_NAMES: [&str; 2] = [".git", ".worktrees"];
/// Caratteri finali che Windows toglie dai nomi: `a.exe.` e `a.exe ` sono `a.exe`.
pub const WINDOWS_IGNORED_TAIL: [char; 2] = ['.', ' '];
/// Radice della cartella sfogliata, scritta come il frontend la chiede.
const ROOT_DIR: &str = ".";

/// `name` e' una cartella di servizio? Il confronto ignora le maiuscole e i punti e
/// gli spazi finali: su Windows `.GIT` e `.git.` sono la stessa cartella `.git`.
pub fn is_service_name(name: &str) -> bool {
    let name = name.trim_end_matches(WINDOWS_IGNORED_TAIL);
    SERVICE_NAMES.iter().any(|s| name.eq_ignore_ascii_case(s))
}

/// Cartella da elencare, relativa alla radice: `""` e `"."` sono la radice (nessun segmento).
pub fn rel_dir(input: &str, kind: TargetKind) -> Result<Vec<&str>, String> {
    if input.is_empty() || input == ROOT_DIR {
        return Ok(Vec::new());
    }
    segments(input, kind)
}

/// File (o cartella) da leggere o aprire: un percorso non vuoto relativo alla radice.
pub fn rel_path(input: &str, kind: TargetKind) -> Result<Vec<&str>, String> {
    if input.is_empty() {
        return Err("percorso vuoto".to_string());
    }
    segments(input, kind)
}

/// Segmenti di un percorso relativo con `/`. Rifiuta tutto cio' che potrebbe
/// uscire dalla radice o cambiare significato nel sistema di destinazione:
/// assoluti e unita' (`C:`), `\`, `..`, `.` e segmenti vuoti, caratteri di
/// controllo (NUL compreso), le cartelle di servizio e, su Windows, i `:` (flussi
/// alternativi di NTFS).
fn segments(input: &str, kind: TargetKind) -> Result<Vec<&str>, String> {
    let invalid = || format!("percorso non valido: {}", clip(input));
    let bad_char = |c: char| c.is_control() || c == '\\' || (kind == TargetKind::Windows && c == ':');
    if input.len() > MAX_REL_PATH_BYTES || input.chars().any(bad_char) || is_absolute_like(input) {
        return Err(invalid());
    }
    let segs: Vec<&str> = input.split('/').collect();
    if segs.iter().any(|s| s.is_empty() || *s == "." || *s == ".." || is_service_name(s)) {
        return Err(invalid());
    }
    Ok(segs)
}

/// Segmenti di `resolved` sotto `root` (entrambi percorsi reali, gia' risolti),
/// oppure un errore se `resolved` e' fuori dalla radice o passa da una cartella di
/// servizio (un symlink dentro la radice puo' puntare a `.git`).
pub fn segments_within(root: &Path, resolved: &Path) -> Result<Vec<String>, String> {
    let outside = || format!("il percorso esce dalla cartella sfogliata: {}", clip(&resolved.to_string_lossy()));
    let rest = resolved.strip_prefix(root).map_err(|_| outside())?;
    let mut segs = Vec::new();
    for component in rest.components() {
        // Un percorso reale ha solo nomi: un `..` rimasto significa che non e' stato risolto davvero.
        let Component::Normal(name) = component else { return Err(outside()) };
        segs.push(name.to_string_lossy().into_owned());
    }
    match segs.iter().find(|s| is_service_name(s)) {
        Some(name) => Err(format!("percorso non consentito: {name}")),
        None => Ok(segs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TargetKind::{Windows, Wsl};

    #[test]
    fn the_root_is_empty_or_a_dot() {
        assert!(rel_dir("", Windows).unwrap().is_empty());
        assert!(rel_dir(".", Wsl).unwrap().is_empty());
    }

    #[test]
    fn accepts_plain_relative_paths() {
        assert_eq!(rel_dir("src/lib", Windows).unwrap(), ["src", "lib"]);
        assert_eq!(rel_path("dir with space/è.md", Wsl).unwrap(), ["dir with space", "è.md"]);
        assert_eq!(rel_path("a..b/-dash/.env", Windows).unwrap(), ["a..b", "-dash", ".env"]);
        assert_eq!(rel_path("dir/a:b", Wsl).unwrap(), ["dir", "a:b"], "i due punti sono leciti su Linux");
    }

    #[test]
    fn rejects_traversal_absolute_and_odd_paths() {
        let long = "a".repeat(MAX_REL_PATH_BYTES + 1);
        let cases = [
            "..",
            "../x",
            "a/../b",
            "a/..",
            "./a",
            "a/./b",
            "/etc/passwd",
            "C:/x",
            "C:",
            "c:x",
            "a:b/c",
            "\\\\server\\share",
            "//server/share",
            "a\\b",
            "..\\x",
            "a//b",
            "a/",
            "/",
            "a\0b",
            "a\nb",
            "a\tb",
            long.as_str(),
        ];
        for bad in cases {
            assert!(rel_dir(bad, Windows).is_err(), "dir {bad:?}");
            assert!(rel_path(bad, Wsl).is_err(), "path {bad:?}");
        }
        assert!(rel_path("", Windows).is_err(), "un file ha sempre un percorso");
        assert!(rel_path("a".repeat(MAX_REL_PATH_BYTES).as_str(), Windows).is_ok());
    }

    #[test]
    fn windows_rejects_alternate_data_streams() {
        assert!(rel_path("file.txt:stream", Windows).is_err());
        assert!(rel_path("file.txt::$DATA", Windows).is_err());
    }

    #[test]
    fn service_folders_are_never_reachable() {
        for bad in [
            ".git",
            ".git/config",
            "a/.git/HEAD",
            ".worktrees",
            ".worktrees/t1/x",
            "a/.GIT",
            ".Worktrees",
            ".git./config",
            ".git /HEAD",
            ".worktrees. ./t1",
        ] {
            assert!(rel_dir(bad, Windows).is_err(), "{bad}");
            assert!(rel_path(bad, Wsl).is_err(), "{bad}");
        }
        assert!(rel_path(".gitignore", Windows).is_ok());
        assert!(rel_path(".github/workflows/ci.yml", Windows).is_ok());
        assert!(rel_path("my.git/x", Windows).is_ok());
    }

    #[test]
    fn a_resolved_path_must_stay_under_the_root() {
        let root = Path::new("/home/me/proj");
        assert_eq!(segments_within(root, Path::new("/home/me/proj/src/a.rs")).unwrap(), ["src", "a.rs"]);
        assert!(segments_within(root, root).unwrap().is_empty());
        for outside in ["/home/me/proj2/a", "/home/me", "/etc/passwd", "/home/me/other/proj/a", "/home/me/proj/../x"] {
            assert!(segments_within(root, Path::new(outside)).is_err(), "{outside}");
        }
    }

    #[test]
    fn a_resolved_path_cannot_enter_a_service_folder() {
        let root = Path::new("/p");
        assert!(segments_within(root, Path::new("/p/link-to-git/HEAD")).is_ok());
        assert!(segments_within(root, Path::new("/p/.git/HEAD")).is_err());
        assert!(segments_within(root, Path::new("/p/a/.worktrees/t")).is_err());
    }
}
