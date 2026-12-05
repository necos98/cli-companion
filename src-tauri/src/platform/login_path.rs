//! PATH della sessione di login (solo Linux).
//!
//! Un'app lanciata dal menu o da un launcher eredita l'ambiente della sessione grafica, che di
//! solito non contiene le cartelle aggiunte dai file della shell (`~/.local/bin`, nvm, cargo...):
//! lì stanno gli agenti (`claude`, `pi`, `opencode`). All'avvio si chiede il PATH a una shell di
//! login e lo si accoda a quello corrente.

#[cfg(target_os = "linux")]
use std::time::Duration;

/// Attesa massima della shell di login: un rc lento non deve bloccare l'avvio.
#[cfg(target_os = "linux")]
const LOGIN_SHELL_TIMEOUT: Duration = Duration::from_secs(4);

/// Unisce due PATH mantenendo l'ordine e togliendo i doppioni: prima `current`, poi le voci
/// nuove di `login`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn merge_paths(current: &str, login: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    current
        .split(':')
        .chain(login.split(':'))
        .filter(|p| !p.is_empty() && seen.insert(*p))
        .collect::<Vec<_>>()
        .join(":")
}

/// Accoda al PATH del processo quello di una shell di login. Va chiamata all'avvio, prima di
/// creare thread. Se la shell non risponde il PATH resta com'e'.
#[cfg(target_os = "linux")]
pub(crate) fn import_login_path() {
    let shell = std::env::var("SHELL").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = std::process::Command::new(&shell);
    cmd.args(["-lc", "printenv PATH"]).stdin(std::process::Stdio::null());
    let Ok(out) = super::output_with_timeout(&mut cmd, LOGIN_SHELL_TIMEOUT) else {
        log::warn!("PATH di login non letto: {shell} non risponde");
        return;
    };
    // Le shell di login possono stampare rumore prima: conta l'ultima riga.
    let stdout = String::from_utf8_lossy(&out.stdout);
    let Some(login) = stdout.lines().rev().find(|l| l.contains('/')) else { return };
    let current = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", merge_paths(&current, login.trim()));
}

#[cfg(test)]
mod tests {
    use super::merge_paths;

    #[test]
    fn the_current_path_keeps_priority_and_new_entries_follow() {
        assert_eq!(merge_paths("/usr/bin:/bin", "/home/u/.local/bin:/usr/bin"), "/usr/bin:/bin:/home/u/.local/bin");
    }

    #[test]
    fn empty_entries_and_duplicates_are_dropped() {
        assert_eq!(merge_paths("/a::/b", "/b:/c:"), "/a:/b:/c");
        assert_eq!(merge_paths("", "/a"), "/a");
    }
}
