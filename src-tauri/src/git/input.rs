//! Validazione degli argomenti dei comandi Git: tutto cio' che arriva dal
//! frontend si controlla qui, prima di diventare un argomento di `git`.

use crate::validate::{is_absolute_like, path_segments};

/// Commit elencabili in una sola chiamata.
pub const MAX_LOG_LIMIT: u32 = 200;
/// Commit saltabili (oltre, la paginazione non ha piu' senso).
const MAX_LOG_SKIP: u32 = 1_000_000;
const MIN_HASH_LEN: usize = 4;
/// SHA-256 (repository con `objectFormat = sha256`); SHA-1 ne ha 40.
const MAX_HASH_LEN: usize = 64;
const MAX_REF_LEN: usize = 255;
const MAX_PATH_LEN: usize = 4096;
/// Caratteri che git vieta nei nomi di riferimento (oltre ai controlli e allo spazio).
const REF_FORBIDDEN_CHARS: [char; 6] = ['~', '^', ':', '?', '*', '['];
const REF_LOCK_SUFFIX: &str = ".lock";

/// Pagina di commit richiesta: `limit` ricondotto a `1..=MAX_LOG_LIMIT`.
pub fn log_page(skip: u32, limit: u32) -> Result<(u32, u32), String> {
    if skip > MAX_LOG_SKIP {
        return Err(format!("skip troppo grande (massimo {MAX_LOG_SKIP})"));
    }
    Ok((skip, limit.clamp(1, MAX_LOG_LIMIT)))
}

/// Nome di un riferimento (branch locale o remoto) sicuro da passare a git:
/// regole di `git check-ref-format`, piu' niente `-` iniziale (non diventa
/// mai un'opzione) e niente `\`.
pub fn ref_name(name: &str) -> Result<&str, String> {
    let bad_char = |c: char| c.is_control() || c == ' ' || c == '\\' || REF_FORBIDDEN_CHARS.contains(&c);
    let bad_component = |s: &str| s.is_empty() || s.starts_with('.') || s.ends_with(REF_LOCK_SUFFIX);
    let valid = !name.is_empty()
        && name.len() <= MAX_REF_LEN
        && name != "@"
        && !name.starts_with('-')
        && !name.ends_with(['/', '.'])
        && !name.contains("..")
        && !name.contains("@{")
        && !name.chars().any(bad_char)
        && !name.split('/').any(bad_component);
    if valid {
        Ok(name)
    } else {
        Err(format!("nome di branch non valido: {}", crate::validate::clip(name)))
    }
}

/// Hash di un commit: esadecimale, 4-64 cifre (SHA-1 o SHA-256); ritorna la forma minuscola.
pub fn commit_hash(hash: &str) -> Result<String, String> {
    let valid = (MIN_HASH_LEN..=MAX_HASH_LEN).contains(&hash.len()) && hash.chars().all(|c| c.is_ascii_hexdigit());
    if valid {
        Ok(hash.to_ascii_lowercase())
    } else {
        Err(format!("hash non valido: {}", crate::validate::clip(hash)))
    }
}

/// Percorso di un file nel repository: relativo, con `/`, senza `..`, `.`
/// ne' caratteri di controllo (NUL compreso).
pub fn repo_path(path: &str) -> Result<&str, String> {
    let valid = !path.is_empty()
        && path.len() <= MAX_PATH_LEN
        && !path.chars().any(char::is_control)
        && !is_absolute_like(path)
        && !path.ends_with('/')
        && !path_segments(path).contains(&"..")
        && path_segments(path).len() == path.split('/').count();
    if valid {
        Ok(path)
    } else {
        Err(format!("percorso non valido: {}", crate::validate::clip(path)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_page_clamps_the_limit_and_rejects_absurd_skips() {
        assert_eq!(log_page(0, 0).unwrap(), (0, 1));
        assert_eq!(log_page(10, 50).unwrap(), (10, 50));
        assert_eq!(log_page(0, 10_000).unwrap(), (0, MAX_LOG_LIMIT));
        assert!(log_page(MAX_LOG_SKIP + 1, 10).is_err());
    }

    #[test]
    fn ref_names_accept_real_branches() {
        for ok in ["main", "feat/x", "task/t-12", "origin/release/1.0", "è-branch", "a@b", "fix#12", "a+b", "a;b"] {
            assert_eq!(ref_name(ok).unwrap(), ok);
        }
    }

    #[test]
    fn ref_names_reject_options_and_unsafe_shapes() {
        let long = "a".repeat(MAX_REF_LEN + 1);
        for bad in [
            "",
            "-x",
            "--output=x",
            "@",
            "a..b",
            "a b",
            "a\tb",
            "a\nb",
            "a\\b",
            "a~1",
            "a^",
            "a:b",
            "a?",
            "a*",
            "a[0]",
            "a@{1}",
            "x/",
            "a.",
            "/x",
            "a//b",
            ".hidden",
            "a/.b",
            "a.lock",
            "a/b.lock/c",
            &long,
        ] {
            assert!(ref_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn hashes_are_hex_of_4_to_64_digits() {
        assert_eq!(commit_hash("ABCD1234").unwrap(), "abcd1234");
        assert!(commit_hash(&"a".repeat(40)).is_ok(), "SHA-1");
        assert!(commit_hash(&"b".repeat(64)).is_ok(), "SHA-256");
        assert!(commit_hash(&"a".repeat(MAX_HASH_LEN)).is_ok());
        for bad in ["", "abc", "xyz1", "abcd 12", "--all", "HEAD", "abcd\n", &"a".repeat(MAX_HASH_LEN + 1)] {
            assert!(commit_hash(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn paths_are_relative_and_stay_inside_the_repo() {
        for ok in ["a.txt", "src/lib.rs", "dir with space/è.md", "-dash", ":(top)x", "a..b"] {
            assert_eq!(repo_path(ok).unwrap(), ok);
        }
        let long = "a".repeat(MAX_PATH_LEN + 1);
        for bad in
            ["", "/etc/passwd", "C:/x", "../x", "a/../b", "a/..", "./a", "a/./b", "a//b", "a/", "a\0b", "a\nb", &long]
        {
            assert!(repo_path(bad).is_err(), "{bad:?}");
        }
    }
}
