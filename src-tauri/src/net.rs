//! Client HTTP condiviso: un sottoprocesso `curl`, senza dipendenze di rete in
//! piu' nel binario. Lo usano l'updater (release su GitHub) e le integrazioni
//! degli agenti (es. limiti di utilizzo). `download` scarica un file grande con
//! avanzamento e annullamento (il motore e i modelli della dettatura);
//! `private_call` fa le chiamate in cui anche l'indirizzo e' segreto (Telegram).
//!
//! Scelta: si resta su `curl` (preinstallato su Windows 10+ e nelle distro) invece
//! di aggiungere un crate HTTP (`reqwest`/`ureq` portano TLS e decine di
//! dipendenze per due richieste GET sporadiche).

mod private_call;

pub(crate) use private_call::{CallError, PrivateCall};

use crate::platform::{hide_window, spawn_tied_to_app};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::Duration;

/// Variabile d'ambiente che sostituisce il binario `curl` (test, mock).
const CURL_OVERRIDE_ENV: &str = "CLI_COMPANION_UPDATER_CURL";

/// Valore di una variabile d'ambiente, trim; `None` se assente o vuota.
pub(crate) fn env_override(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn curl_bin() -> String {
    env_override(CURL_OVERRIDE_ENV).unwrap_or_else(|| if cfg!(windows) { "curl.exe" } else { "curl" }.to_string())
}

pub(crate) fn run_curl(args: &[String]) -> Result<Vec<u8>, String> {
    run_curl_with(args, None)
}

/// Come `run_curl` ma scrive `stdin` sullo stdin di curl: serve per passare
/// header segreti con `-H @-` senza metterli nella riga di comando.
pub(crate) fn run_curl_stdin(args: &[String], stdin: &[u8]) -> Result<Vec<u8>, String> {
    run_curl_with(args, Some(stdin))
}

fn run_curl_with(args: &[String], stdin: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let bin = curl_bin();
    let spawn_err = |e: std::io::Error| {
        format!(
            "Impossibile eseguire '{bin}' (curl non trovato nel PATH?): {e}. Su Windows 10+ curl.exe è preinstallato."
        )
    };
    let mut cmd = Command::new(&bin);
    hide_window(&mut cmd).args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = cmd.spawn().map_err(spawn_err)?;
    if let (Some(data), Some(mut pipe)) = (stdin, child.stdin.take()) {
        // Errore ignorato: se curl chiude prima, l'esito si vede dall'exit code.
        let _ = pipe.write_all(data);
    }
    let out = child.wait_with_output().map_err(spawn_err)?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("curl fallito (exit {}): {}", out.status, err.trim()));
    }
    Ok(out.stdout)
}

/// Attesa massima della connessione di un download.
const DOWNLOAD_CONNECT_TIMEOUT_SECS: u32 = 30;
/// Un download sotto questa velocita' (byte/s) per `DOWNLOAD_STALL_SECS` e' fermo: si interrompe.
const DOWNLOAD_STALL_BYTES_PER_SEC: u32 = 1024;
const DOWNLOAD_STALL_SECS: u32 = 60;
/// Ogni quanto si controllano avanzamento, annullamento e uscita di curl.
const DOWNLOAD_POLL: Duration = Duration::from_millis(150);
/// Quanto si legge dei messaggi di curl (con `-sS` e' una riga).
const DOWNLOAD_STDERR_MAX_BYTES: u64 = 4096;

/// Perche' un download non e' arrivato in fondo. Il file parziale resta a chi chiama, che lo elimina.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DownloadError {
    Cancelled,
    /// Messaggio per l'interfaccia.
    Failed(String),
}

/// Scarica `url` (solo HTTPS, anche dopo i redirect) in `dir/file_name`, al massimo
/// `max_bytes`. `on_progress` riceve i byte scritti finora; `cancelled` ferma curl, che e'
/// legato alla vita dell'app. Il contenuto non e' verificato: l'impronta la controlla chi
/// chiama. Bloccante.
pub(crate) fn download(
    url: &str,
    dir: &Path,
    file_name: &str,
    max_bytes: u64,
    on_progress: &dyn Fn(u64),
    cancelled: &dyn Fn() -> bool,
) -> Result<(), DownloadError> {
    let bin = curl_bin();
    let mut cmd = Command::new(&bin);
    // Nome relativo alla cartella corrente: un profilo utente con accenti non passa dagli argomenti.
    hide_window(&mut cmd).current_dir(dir).args(download_args(url, file_name, max_bytes));
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = spawn_tied_to_app(cmd)
        .map_err(|e| DownloadError::Failed(format!("Impossibile eseguire '{bin}' per il download: {e}.")))?;
    let target = dir.join(file_name);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if cancelled() => {
                stop(&mut child);
                return Err(DownloadError::Cancelled);
            }
            Ok(None) => {}
            Err(e) => {
                stop(&mut child);
                return Err(DownloadError::Failed(format!("Download non controllabile: {e}.")));
            }
        }
        // Il file compare con i primi byte: finche' non c'e' l'avanzamento e' zero.
        on_progress(std::fs::metadata(&target).map_or(0, |m| m.len()));
        std::thread::sleep(DOWNLOAD_POLL);
    };
    if status.success() {
        return Ok(());
    }
    let mut detail = String::new();
    if let Some(pipe) = child.stderr.take() {
        // Solo per il log: se non si legge, resta il codice di uscita.
        let _ = pipe.take(DOWNLOAD_STDERR_MAX_BYTES).read_to_string(&mut detail);
    }
    log::warn!("download non riuscito ({status}): {}", detail.trim());
    Err(DownloadError::Failed(download_failure(status)))
}

/// Uccide il figlio e lo aspetta, cosi' il file che scriveva si puo' cancellare.
fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn download_args(url: &str, file_name: &str, max_bytes: u64) -> Vec<String> {
    let mut args: Vec<String> =
        ["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout"].map(String::from).to_vec();
    args.push(DOWNLOAD_CONNECT_TIMEOUT_SECS.to_string());
    args.extend(["--speed-limit".to_string(), DOWNLOAD_STALL_BYTES_PER_SEC.to_string()]);
    args.extend(["--speed-time".to_string(), DOWNLOAD_STALL_SECS.to_string()]);
    args.extend(["--max-filesize".to_string(), max_bytes.to_string()]);
    args.extend(["--output".to_string(), file_name.to_string(), "--url".to_string(), url.to_string()]);
    args
}

/// Un file che non si riesce a scrivere: di solito manca lo spazio.
pub(crate) const DISK_WRITE_FAILED: &str =
    "Impossibile scrivere i file scaricati: controlla lo spazio libero sul disco e riprova.";

/// Codici di uscita di curl che l'utente puo' risolvere (`man curl`, "EXIT CODES").
const CURL_HTTP_ERROR: i32 = 22;
const CURL_WRITE_ERROR: i32 = 23;
const CURL_FILE_TOO_LARGE: i32 = 63;
/// Proxy, DNS, connessione, trasferimento parziale, timeout, TLS, risposta vuota, invio e ricezione.
const CURL_NETWORK_ERRORS: [i32; 9] = [5, 6, 7, 18, 28, 35, 52, 55, 56];

fn download_failure(status: ExitStatus) -> String {
    match status.code() {
        Some(CURL_WRITE_ERROR) => DISK_WRITE_FAILED.to_string(),
        Some(CURL_HTTP_ERROR) => "Il server ha rifiutato il download: riprova più tardi.".to_string(),
        Some(CURL_FILE_TOO_LARGE) => "Il file sul server non è quello atteso (troppo grande).".to_string(),
        Some(code) if CURL_NETWORK_ERRORS.contains(&code) => {
            "Download interrotto: controlla la connessione e riprova.".to_string()
        }
        Some(code) => format!("Download non riuscito (curl, codice {code})."),
        None => "Download interrotto.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'esito di un processo uscito con `code`.
    fn exited(code: u8) -> ExitStatus {
        #[cfg(windows)]
        {
            std::os::windows::process::ExitStatusExt::from_raw(u32::from(code))
        }
        #[cfg(unix)]
        {
            // `wait(2)`: il codice di uscita sta nel secondo byte dello stato.
            std::os::unix::process::ExitStatusExt::from_raw(i32::from(code) << 8)
        }
    }

    #[test]
    fn a_download_accepts_only_https_and_is_bounded() {
        let args = download_args("https://example.test/a.bin", "a.part", 1234);
        let value_of = |flag: &str| args.iter().position(|a| a == flag).map(|i| args[i + 1].as_str());
        assert_eq!(value_of("--proto"), Some("=https"));
        assert_eq!(value_of("--proto-redir"), Some("=https"));
        assert_eq!(value_of("--max-filesize"), Some("1234"));
        assert_eq!(value_of("--output"), Some("a.part"));
        assert_eq!(value_of("--url"), Some("https://example.test/a.bin"));
        assert!(value_of("--connect-timeout").is_some() && value_of("--speed-time").is_some());
    }

    #[test]
    fn download_failures_tell_the_user_what_to_check() {
        assert!(download_failure(exited(23)).contains("spazio libero"));
        for code in [6, 7, 18, 28, 56] {
            assert!(download_failure(exited(code)).contains("connessione"), "{code}");
        }
        assert!(download_failure(exited(22)).contains("server"));
        assert!(download_failure(exited(63)).contains("troppo grande"));
        assert!(download_failure(exited(99)).contains("codice 99"));
    }

    #[test]
    fn env_override_trims_and_ignores_empty_values() {
        const VAR: &str = "CLI_COMPANION_NET_TEST_OVERRIDE";
        assert_eq!(env_override(VAR), None);
        std::env::set_var(VAR, "   ");
        assert_eq!(env_override(VAR), None);
        std::env::set_var(VAR, "  value ");
        assert_eq!(env_override(VAR).as_deref(), Some("value"));
        std::env::remove_var(VAR);
    }

    #[test]
    fn a_missing_binary_is_reported_with_its_name() {
        let args = vec!["--version".to_string()];
        let err = {
            std::env::set_var(CURL_OVERRIDE_ENV, "definitely-not-a-curl-binary");
            let result = run_curl(&args);
            std::env::remove_var(CURL_OVERRIDE_ENV);
            result.unwrap_err()
        };
        assert!(err.contains("definitely-not-a-curl-binary"), "{err}");
    }
}
