//! Conversioni di path fra Windows e le distro WSL.

/// `true` se `path` e' in forma Windows (lettera di unita' o UNC): su Linux i
/// workspace del target locale hanno path POSIX, su Windows path con unita'.
pub fn is_windows_style_path(path: &str) -> bool {
    let b = path.trim().as_bytes();
    path.trim().starts_with("\\\\") || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

/// Separatore da usare per costruire path accanto a `path` (il target locale
/// non ha un separatore fisso: dipende da dove gira l'app).
pub fn separator_of(path: &str) -> char {
    if is_windows_style_path(path) {
        '\\'
    } else {
        '/'
    }
}

/// Converte path Windows in path Linux WSL:
/// - `C:\Users\me\proj` -> `/mnt/c/Users/me/proj`
/// - `\\wsl$\Ubuntu\home\me` -> `/home/me`
pub fn windows_to_wsl_path(win: &str) -> Option<String> {
    let t = win.trim();
    let slashed = t.replace('\\', "/");
    let lower = slashed.to_lowercase();
    if lower.starts_with("//wsl$/") {
        let mut parts = slashed.split('/').filter(|p| !p.is_empty());
        let _ = parts.next()?; // wsl$
        let _ = parts.next()?; // distro
        let rest: Vec<&str> = parts.collect();
        return Some(format!("/{}", rest.join("/")));
    }
    let bytes = t.as_bytes();
    if t.len() >= 3 && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/') {
        let drive = bytes[0] as char;
        if drive.is_ascii_alphabetic() {
            let rest = t[2..].replace('\\', "/");
            return Some(format!("/mnt/{}/{}", drive.to_ascii_lowercase(), rest.trim_start_matches('/')));
        }
    }
    None
}

/// `true` se il path Linux sta su un drive Windows montato (`/mnt/c/...`,
/// mount root predefinita): li' ci sono i programmi di Windows.
pub fn is_windows_drive_path(linux: &str) -> bool {
    let mut comps = linux.trim().split('/').filter(|c| !c.is_empty());
    linux.trim().starts_with('/')
        && comps.next() == Some("mnt")
        && comps.next().is_some_and(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_alphabetic())
}

/// Inverso di `windows_to_wsl_path`: path Linux di `distro` -> path Windows
/// leggibile dall'host.
/// - `/mnt/c/Users/me` -> `C:\Users\me`
/// - `/home/me/x` -> `\\wsl.localhost\Ubuntu\home\me\x`
///
/// `None` se il path non e' assoluto.
pub fn wsl_to_windows_path(distro: &str, linux: &str) -> Option<String> {
    let t = linux.trim();
    if !t.starts_with('/') {
        return None;
    }
    let comps: Vec<&str> = t.split('/').filter(|c| !c.is_empty()).collect();
    if let [mnt, drive, rest @ ..] = comps.as_slice() {
        if *mnt == "mnt" && drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic() {
            let d = drive.to_ascii_uppercase();
            return Some(if rest.is_empty() { format!("{d}:\\") } else { format!("{d}:\\{}", rest.join("\\")) });
        }
    }
    Some(format!("\\\\wsl.localhost\\{distro}\\{}", comps.join("\\")))
}

/// Backslash -> slash e senza prefisso `\\?\` (i validatori degli agenti
/// rifiutano i backslash nei valori).
pub fn forward_slashes(p: &str) -> String {
    p.replace('\\', "/").trim_start_matches("//?/").to_string()
}

/// Chiave di confronto di una cartella: la stessa cartella ha la stessa chiave comunque sia
/// scritta. Slash dritti, senza ripetizioni ne' barra finale e, per un percorso di Windows,
/// senza distinguere le maiuscole. Solo testo: non legge il disco e non segue i link.
pub fn folder_key(dir: &str) -> String {
    let dir = dir.trim();
    let windows = is_windows_style_path(dir);
    let slashed = if windows { forward_slashes(dir).to_lowercase() } else { dir.to_string() };
    let root = if windows && slashed.starts_with("//") {
        "//"
    } else if slashed.starts_with('/') {
        "/"
    } else {
        ""
    };
    let components: Vec<&str> = slashed.split('/').filter(|c| !c.is_empty()).collect();
    format!("{root}{}", components.join("/"))
}

/// La cartella `key` sta dentro `parent`, a qualunque profondita' (nessuna cartella sta
/// dentro se stessa). Entrambe sono chiavi di `folder_key`.
pub fn is_inside_folder(key: &str, parent: &str) -> bool {
    key.strip_prefix(parent).is_some_and(|rest| !rest.is_empty() && (parent.ends_with('/') || rest.starts_with('/')))
}

/// Lunghezza massima del nome di una distro.
const MAX_DISTRO_NAME_LEN: usize = 64;

/// Nome di distro sicuro da usare in un path UNC: niente separatori o
/// caratteri insoliti.
pub(crate) fn is_valid_distro_name(name: &str) -> bool {
    name.len() <= MAX_DISTRO_NAME_LEN
        && name != ".."
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_drive_paths_are_recognized() {
        for p in ["/mnt/c/Users/me/AppData/Roaming/npm/claude", "/mnt/D/x", "/mnt/c", " /mnt/c/x "] {
            assert!(is_windows_drive_path(p), "{p}");
        }
        for p in ["/home/u/.local/bin/claude", "/mnt/cd/x", "/mnt/wsl/x", "/mnt", "/usr/mnt/c/x", "mnt/c/x", ""] {
            assert!(!is_windows_drive_path(p), "{p}");
        }
    }

    #[test]
    fn wsl_to_windows_converts_mnt_and_distro_paths() {
        let w = |p: &str| wsl_to_windows_path("Ubuntu", p);
        assert_eq!(w("/mnt/c/Users/me/x.jsonl").as_deref(), Some(r"C:\Users\me\x.jsonl"));
        assert_eq!(w("/mnt/d").as_deref(), Some(r"D:\"));
        assert_eq!(
            w("/home/u/.claude/projects/p/s.jsonl").as_deref(),
            Some(r"\\wsl.localhost\Ubuntu\home\u\.claude\projects\p\s.jsonl")
        );
        // `/mnt/cd` non e' un drive.
        assert_eq!(w("/mnt/cd/x").as_deref(), Some(r"\\wsl.localhost\Ubuntu\mnt\cd\x"));
        assert_eq!(w("relativo/x"), None);
        assert_eq!(w(r"C:\x"), None);
        // Inverso di windows_to_wsl_path per i drive.
        let back = windows_to_wsl_path(&w("/mnt/c/a/b").unwrap()).unwrap();
        assert_eq!(back, "/mnt/c/a/b");
    }

    #[test]
    fn windows_to_wsl_converts_drives_and_unc_and_rejects_the_rest() {
        assert_eq!(windows_to_wsl_path(r"C:\Users\me\proj").as_deref(), Some("/mnt/c/Users/me/proj"));
        assert_eq!(windows_to_wsl_path("d:/x").as_deref(), Some("/mnt/d/x"));
        assert_eq!(windows_to_wsl_path(r"\\wsl$\Ubuntu\home\me").as_deref(), Some("/home/me"));
        assert_eq!(windows_to_wsl_path(r"\\wsl$"), None);
        assert_eq!(windows_to_wsl_path("relativo\\x"), None);
        assert_eq!(windows_to_wsl_path("/home/me"), None);
    }

    #[test]
    fn forward_slashes_strips_the_verbatim_prefix() {
        assert_eq!(forward_slashes(r"\\?\C:\a\b.exe"), "C:/a/b.exe");
    }

    #[test]
    fn the_same_folder_has_the_same_key_however_it_is_written() {
        let same = [
            r"C:\Projects\App",
            r"c:\projects\app\",
            "C:/Projects/App//",
            r" C:\\Projects\\App ",
            r"\\?\C:\Projects\App",
        ];
        for path in same {
            assert_eq!(folder_key(path), "c:/projects/app", "{path}");
        }
        assert_eq!(folder_key(r"\\Server\Share\\App\"), "//server/share/app");
        assert_ne!(folder_key(r"C:\Projects\App"), folder_key(r"C:\Projects\App2"));
    }

    #[test]
    fn linux_keys_keep_the_case_and_the_root() {
        assert_eq!(folder_key("/home/me/App/"), "/home/me/App");
        assert_ne!(folder_key("/home/me/App"), folder_key("/home/me/app"));
        assert_eq!(folder_key("/"), "/");
        assert_eq!(folder_key(""), "");
    }

    #[test]
    fn a_folder_is_inside_its_ancestors_only() {
        assert!(is_inside_folder("c:/projects/app/web", "c:/projects"));
        assert!(is_inside_folder("/home", "/"));
        for (key, parent) in [("c:/projects", "c:/projects"), ("c:/projects2", "c:/projects"), ("c:", "c:/projects")] {
            assert!(!is_inside_folder(key, parent), "{key} {parent}");
        }
    }

    #[test]
    fn distro_names_are_validated_for_unc_paths() {
        for ok in ["Ubuntu", "Ubuntu-24.04", "my_distro 2"] {
            assert!(is_valid_distro_name(ok), "{ok}");
        }
        for bad in ["..", "a/b", "a\\b", "x:y", &"a".repeat(65)] {
            assert!(!is_valid_distro_name(bad), "{bad}");
        }
    }
}
