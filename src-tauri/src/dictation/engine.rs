//! Il motore `whisper-cli`: dove funziona, come si lancia e come si legge il risultato.
//! L'audio passa su stdin e il testo torna su stdout: nessun file intermedio.

use super::catalog::{DictationModel, ENGINE_EXE};
use super::layout::Layout;
use super::settings::{DictationLanguage, DictationSettings};
use crate::platform::{hide_window, output_cancellable};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Thread del motore al massimo: oltre, il guadagno e' piccolo e il PC rallenta.
const MAX_THREADS: usize = 4;
/// Attesa minima: caricare il modello e trascrivere una frase su un PC lento.
const TIMEOUT_BASE: Duration = Duration::from_secs(120);
/// Attesa per ogni secondo di audio: il modello `small` con 4 thread ne usa meno di uno.
const TIMEOUT_PER_AUDIO_SECOND: u32 = 4;
/// Librerie di Microsoft Visual C++ che il motore richiede e che non sono nel suo archivio.
const RUNTIME_DLLS: [&str; 4] = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll", "vcomp140.dll"];
const RUNTIME_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
/// `STATUS_DLL_NOT_FOUND`: il processo non e' partito perche' manca una libreria.
const EXIT_DLL_NOT_FOUND: i32 = 0xC000_0135_u32 as i32;

/// Perche' la dettatura non si puo' usare su questo sistema; `None` se si puo'.
pub fn unavailable_reason() -> Option<String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Some("La dettatura vocale funziona solo su Windows: il motore non è disponibile qui.".to_string());
    }
    let missing = missing_runtime(&system_dir());
    (!missing.is_empty()).then(runtime_missing)
}

fn system_dir() -> PathBuf {
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
    root.join("System32")
}

fn missing_runtime(system_dir: &Path) -> Vec<&'static str> {
    RUNTIME_DLLS.into_iter().filter(|name| !system_dir.join(name).is_file()).collect()
}

fn runtime_missing() -> String {
    format!(
        "Per la dettatura serve Microsoft Visual C++ Redistributable (x64): installalo da {RUNTIME_URL} e riavvia l'app."
    )
}

/// Meta' dei core, da uno a `MAX_THREADS`: il PC resta utilizzabile durante la trascrizione.
fn threads_for(cores: usize) -> usize {
    (cores / 2).clamp(1, MAX_THREADS)
}

fn timeout_for(audio: Duration) -> Duration {
    TIMEOUT_BASE + audio * TIMEOUT_PER_AUDIO_SECOND
}

/// Argomenti del motore. `-f -` legge l'audio da stdin; con `-of` e nessun formato di file
/// il testo esce su stdout (con `-f -` da solo, su Windows, andrebbe alla console).
fn engine_args(model: DictationModel, language: DictationLanguage, threads: usize) -> Vec<String> {
    let mut args = vec!["-m".to_string(), Layout::model_from_engine(model).to_string_lossy().into_owned()];
    args.extend(["-l".to_string(), language.engine_code().to_string()]);
    args.extend(["-t".to_string(), threads.to_string()]);
    args.extend(["-f", "-", "-of", "dictation"].map(String::from));
    // Niente orari, niente messaggi, niente annotazioni come "[Musica]".
    args.extend(["--no-timestamps", "--no-prints", "--suppress-nst"].map(String::from));
    args
}

/// Il testo del motore su una riga sola; vuoto se non contiene nemmeno una lettera o una cifra.
fn clean_text(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw).split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().any(char::is_alphanumeric) {
        text
    } else {
        String::new()
    }
}

fn exit_failure(code: Option<i32>) -> String {
    match code {
        Some(EXIT_DLL_NOT_FOUND) => runtime_missing(),
        Some(code) => format!("La trascrizione non è riuscita (codice {code:#x})."),
        None => "La trascrizione si è interrotta.".to_string(),
    }
}

fn run_failure(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::Interrupted => "Trascrizione annullata.".to_string(),
        io::ErrorKind::TimedOut => {
            "La trascrizione ha richiesto troppo tempo: prova con una frase più breve o con il modello base."
                .to_string()
        }
        _ => format!("Impossibile avviare il motore della dettatura: {error}."),
    }
}

/// Trascrive `wav` (gia' controllato, lungo `duration`). Vuoto se il motore non ha
/// riconosciuto parole. Ne' l'audio ne' il testo vengono registrati. Bloccante.
pub fn transcribe(
    layout: &Layout,
    settings: DictationSettings,
    wav: Vec<u8>,
    duration: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<String, String> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let mut cmd = Command::new(layout.engine_file(ENGINE_EXE));
    hide_window(&mut cmd).current_dir(layout.engine_dir()).args(engine_args(
        settings.model,
        settings.language,
        threads_for(cores),
    ));
    let output = output_cancellable(cmd, wav, timeout_for(duration), cancelled).map_err(|e| run_failure(&e))?;
    if !output.status.success() {
        log::warn!("il motore della dettatura e' uscito con {}", output.status);
        return Err(exit_failure(output.status.code()));
    }
    Ok(clean_text(&output.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::testing::TempDir;

    #[test]
    fn half_of_the_cores_at_most_four() {
        assert_eq!([0, 1, 2, 4, 8, 32].map(threads_for), [1, 1, 1, 2, 4, 4]);
    }

    #[test]
    fn the_timeout_grows_with_the_recording() {
        assert_eq!(timeout_for(Duration::ZERO), TIMEOUT_BASE);
        assert_eq!(timeout_for(Duration::from_secs(300)), Duration::from_secs(120 + 1200));
    }

    #[test]
    fn the_engine_reads_stdin_and_gets_a_relative_model_path() {
        let args = engine_args(DictationModel::Small, DictationLanguage::Auto, 3);
        let value_of = |flag: &str| args.iter().position(|a| a == flag).map(|i| args[i + 1].as_str());
        assert_eq!(value_of("-f"), Some("-"));
        assert_eq!(value_of("-l"), Some("auto"));
        assert_eq!(value_of("-t"), Some("3"));
        let model = value_of("-m").unwrap();
        assert!(Path::new(model).is_relative() && model.ends_with("ggml-small.bin"), "{model}");
        assert!(value_of("-of").is_some_and(|name| name != "-"));
    }

    #[test]
    fn segments_become_one_line_of_text() {
        let raw = "\r\n Aggiungi un test.\r\n È più veloce così.\r\n".as_bytes();
        assert_eq!(clean_text(raw), "Aggiungi un test. È più veloce così.");
    }

    #[test]
    fn output_without_words_is_empty() {
        for raw in ["", " \r\n ", "...", "\n -\n"] {
            assert_eq!(clean_text(raw.as_bytes()), "", "{raw:?}");
        }
        assert_eq!(clean_text(b"ok \xff"), "ok \u{fffd}");
    }

    #[test]
    fn failures_are_explained() {
        assert!(exit_failure(Some(EXIT_DLL_NOT_FOUND)).contains("Visual C++"));
        assert!(exit_failure(Some(3)).contains("0x3"));
        assert!(run_failure(&io::Error::from(io::ErrorKind::TimedOut)).contains("troppo tempo"));
        assert!(run_failure(&io::Error::from(io::ErrorKind::Interrupted)).contains("annullata"));
        assert!(run_failure(&io::Error::from(io::ErrorKind::NotFound)).contains("Impossibile avviare"));
    }

    #[test]
    fn the_missing_runtime_libraries_are_found() {
        let dir = TempDir::new("runtime");
        assert_eq!(missing_runtime(dir.path()), RUNTIME_DLLS);
        for name in RUNTIME_DLLS {
            std::fs::write(dir.path().join(name), b"").unwrap();
        }
        assert!(missing_runtime(dir.path()).is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn elsewhere_the_reason_is_given() {
        assert!(unavailable_reason().unwrap().contains("solo su Windows"));
    }
}
