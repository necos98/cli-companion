//! Esecuzione dei comandi dell'utente con timeout e annullamento: output
//! limitato in memoria e terminazione dell'INTERO albero di processi (cmd ->
//! npx -> node -> browser; in WSL anche i processi Linux, che `wsl.exe` non
//! porta con se' quando viene ucciso).

use super::hooks::tail;
use super::worktrees::GitOut;
use super::*;
use crate::board::strip_ansi;
#[cfg(windows)]
use crate::platform::hide_window;
use crate::platform::{output_with_timeout, wsl_run_command};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Instant;

/// Ultimi byte tenuti di ciascuno stream (stdout, stderr).
pub(super) const OUTPUT_KEEP_BYTES: usize = 64 * 1024;
/// Coda dell'output aggiunta ai messaggi di timeout/annullamento.
const ERROR_TAIL_CHARS: usize = 2000;
/// Intervallo con cui si controlla uscita, timeout e annullamento.
const POLL: Duration = Duration::from_millis(50);
/// Attesa massima dei thread che svuotano le pipe dopo la fine del processo
/// (un nipote sopravvissuto puo' tenerle aperte).
const DRAIN_WAIT: Duration = Duration::from_secs(3);
/// Attesa massima di `taskkill` e dello script di kill nella distro.
const KILL_WAIT: Duration = Duration::from_secs(10);
/// Variabile d'ambiente che marca tutti i processi di una esecuzione in WSL.
pub(super) const RUN_MARKER_VAR: &str = "CLI_COMPANION_RUN";

/// Segnale di annullamento condiviso fra chi avvia un comando e chi lo ferma.
#[derive(Debug, Clone, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Come si uccide l'albero di processi di un comando.
pub(super) enum KillTree {
    /// Processo nativo: `taskkill /T` (Windows) o `kill` del figlio.
    Native,
    /// Comando in una distro WSL: prima i processi Linux marcati con
    /// `marker`, poi l'albero di `wsl.exe`.
    Wsl { distro: String, marker: String },
}

/// Marcatore unico di un'esecuzione (solo `[0-9a-z-]`).
pub(super) fn new_run_marker() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{}-{}-{nanos}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// Script eseguito nella distro: uccide ogni processo il cui ambiente ha
/// esattamente `CLI_COMPANION_RUN=$1`. Il marcatore e' un argomento, mai
/// interpolato nello script.
const WSL_KILL_SCRIPT: &str = "for i in 1 2; do for p in /proc/[0-9]*; do \
tr '\\0' '\\n' < \"$p/environ\" 2>/dev/null | grep -qxF \"CLI_COMPANION_RUN=$1\" && kill -KILL \"${p#/proc/}\" 2>/dev/null; \
done; done; true";

fn wsl_kill_command(distro: &str, marker: &str) -> Command {
    wsl_run_command(distro, "/", &["sh", "-c", WSL_KILL_SCRIPT, "sh", marker])
}

/// Quale estremita' dell'output si conserva oltre il tetto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepEnd {
    /// Gli ultimi byte (log di un comando: conta come e' finito).
    Tail,
    /// I primi byte (dati da leggere dall'inizio, es. un diff).
    Head,
}

/// Tetto dell'output catturato di uno stream. Con `KeepEnd::Head` si tiene un
/// byte in piu' di `bytes`: la sua presenza dice al chiamante che l'output e'
/// stato troncato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputCap {
    pub bytes: usize,
    pub keep: KeepEnd,
}

impl OutputCap {
    /// Tetto dei comandi dell'automazione: gli ultimi `OUTPUT_KEEP_BYTES`.
    pub const DEFAULT: OutputCap = OutputCap { bytes: OUTPUT_KEEP_BYTES, keep: KeepEnd::Tail };

    /// I primi `bytes` byte (piu' il byte sentinella del troncamento).
    pub const fn head(bytes: usize) -> OutputCap {
        OutputCap { bytes, keep: KeepEnd::Head }
    }

    /// Byte che `Drain::collect` puo' restituire al massimo.
    const fn kept(self) -> usize {
        match self.keep {
            KeepEnd::Tail => self.bytes,
            KeepEnd::Head => self.bytes + 1,
        }
    }
}

/// Parte tenuta (secondo `OutputCap`) di uno stream, letto da un thread.
struct Drain {
    buf: Arc<Mutex<Vec<u8>>>,
    done: mpsc::Receiver<()>,
    cap: OutputCap,
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>, cap: OutputCap) -> Drain {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let (tx, done) = mpsc::channel();
    let shared = buf.clone();
    std::thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let mut b = lock(&shared);
                match cap.keep {
                    KeepEnd::Tail => {
                        b.extend_from_slice(&chunk[..n]);
                        // Si taglia a blocchi: memoria limitata a ~2x il tetto.
                        if b.len() > 2 * cap.bytes {
                            let cut = b.len() - cap.bytes;
                            b.drain(..cut);
                        }
                    }
                    KeepEnd::Head => {
                        // Il resto si legge comunque (la pipe non deve riempirsi) ma si scarta.
                        let room = cap.kept().saturating_sub(b.len());
                        b.extend_from_slice(&chunk[..n.min(room)]);
                    }
                }
            }
        }
        let _ = tx.send(());
    });
    Drain { buf, done, cap }
}

impl Drain {
    /// Aspetta la fine della lettura fino a `deadline`, poi ritorna quanto
    /// raccolto (lossy: un taglio dentro una sequenza UTF-8 non fa panico).
    fn collect(&self, deadline: Instant) -> String {
        let _ = self.done.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        let b = lock(&self.buf);
        let kept = self.cap.kept();
        let range = match self.cap.keep {
            KeepEnd::Tail => b.len().saturating_sub(kept)..b.len(),
            KeepEnd::Head => 0..b.len().min(kept),
        };
        String::from_utf8_lossy(&b[range]).into_owned()
    }
}

/// `taskkill /PID <pid> /T /F` con attesa limitata. Solo Windows.
#[cfg(windows)]
fn taskkill_tree(pid: u32) {
    let spawned = hide_window(
        Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )
    .spawn();
    if let Ok(mut tk) = spawned {
        let start = Instant::now();
        while matches!(tk.try_wait(), Ok(None)) {
            if start.elapsed() > KILL_WAIT {
                let _ = tk.kill();
                let _ = tk.wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn kill_tree(child: &mut Child, how: &KillTree) {
    if let KillTree::Wsl { distro, marker } = how {
        // Il kill non passa da `run_command`: sarebbe ricorsivo.
        let _ = output_with_timeout(&mut wsl_kill_command(distro, marker), KILL_WAIT);
    }
    #[cfg(windows)]
    taskkill_tree(child.id());
    // Rete di sicurezza (e unico meccanismo fuori da Windows).
    let _ = child.kill();
    let _ = child.wait();
}

/// Ultimi caratteri dell'output, da accodare a un errore (vuoto se non c'e').
fn error_with_tail(msg: String, out: &GitOut) -> String {
    let t = tail(&strip_ansi(&format!("{}\n{}", out.stdout.trim(), out.stderr.trim())), ERROR_TAIL_CHARS);
    if t.is_empty() {
        msg
    } else {
        format!("{msg}\n--- last output ---\n{t}")
    }
}

/// Esegue `cmd` (stdin nullo, output catturato: solo gli ultimi
/// `OUTPUT_KEEP_BYTES` per stream) fino a uscita, `timeout` o `cancel`; in
/// questi ultimi due casi uccide l'albero di processi e ritorna `Err`
/// ("timed out after N s" / "cancelled", con la coda dell'output).
pub(super) fn run_command(
    cmd: Command,
    timeout: Duration,
    cancel: Option<&CancelFlag>,
    how: &KillTree,
) -> Result<GitOut, String> {
    run_command_capped(cmd, timeout, cancel, how, OutputCap::DEFAULT)
}

/// Come `run_command` con un tetto d'output scelto dal chiamante.
pub(super) fn run_command_capped(
    mut cmd: Command,
    timeout: Duration,
    cancel: Option<&CancelFlag>,
    how: &KillTree,
    cap: OutputCap,
) -> Result<GitOut, String> {
    let cancelled = || cancel.is_some_and(CancelFlag::is_cancelled);
    if cancelled() {
        return Err("cancelled".to_string());
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let (out, err) = (drain(child.stdout.take(), cap), drain(child.stderr.take(), cap));
    let start = Instant::now();
    let finish = |ok: bool| {
        let deadline = Instant::now() + DRAIN_WAIT;
        GitOut { ok, stdout: out.collect(deadline), stderr: err.collect(deadline) }
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(finish(status.success())),
            Ok(None) => {}
            Err(e) => {
                kill_tree(&mut child, how);
                return Err(e.to_string());
            }
        }
        let why = if cancelled() {
            "cancelled".to_string()
        } else if start.elapsed() >= timeout {
            format!("timed out after {} s", timeout.as_secs())
        } else {
            std::thread::sleep(POLL);
            continue;
        };
        kill_tree(&mut child, how);
        return Err(error_with_tail(why, &finish(false)));
    }
}

/// Esegue `argv` nella distro `distro` (cartella `dir`) con `run_command`.
/// Ogni discendente Linux porta il marcatore dell'esecuzione
/// (`env CLI_COMPANION_RUN=...`): a timeout si uccidono anche loro, non solo
/// `wsl.exe`.
pub(super) fn run_wsl(distro: &str, dir: &str, argv: &[&str], timeout: Duration) -> Result<GitOut, String> {
    run_wsl_capped(distro, dir, argv, timeout, OutputCap::DEFAULT)
}

/// Come `run_wsl` con un tetto d'output scelto dal chiamante.
pub(super) fn run_wsl_capped(
    distro: &str,
    dir: &str,
    argv: &[&str],
    timeout: Duration,
    cap: OutputCap,
) -> Result<GitOut, String> {
    let marker = new_run_marker();
    let cmd = marked_wsl_command(distro, dir, argv, &marker);
    run_command_capped(cmd, timeout, None, &KillTree::Wsl { distro: distro.to_string(), marker }, cap)
}

fn marked_wsl_command(distro: &str, dir: &str, argv: &[&str], marker: &str) -> Command {
    let marked = format!("{RUN_MARKER_VAR}={marker}");
    let mut full = vec!["env", marked.as_str()];
    full.extend_from_slice(argv);
    wsl_run_command(distro, dir, &full)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_kill_passes_the_marker_as_a_separate_argv_item() {
        let marker = "12-3-456";
        let c = wsl_kill_command("Ubuntu", marker);
        let args: Vec<String> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(&args[..5], ["-d", "Ubuntu", "--cd", "/", "-e"]);
        assert_eq!(&args[5..], ["sh", "-c", WSL_KILL_SCRIPT, "sh", marker]);
        assert!(!WSL_KILL_SCRIPT.contains(marker));
    }

    #[test]
    fn wsl_commands_carry_the_run_marker_as_an_env_assignment() {
        let c = marked_wsl_command("Ubuntu", "/r", &["git", "status", "--porcelain"], "12-3-456");
        let args: Vec<String> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(
            args,
            ["-d", "Ubuntu", "--cd", "/r", "-e", "env", "CLI_COMPANION_RUN=12-3-456", "git", "status", "--porcelain"]
        );
    }

    #[test]
    fn run_markers_are_unique_and_safe() {
        let (a, b) = (new_run_marker(), new_run_marker());
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || c == '-'));
    }

    fn drained(data: &[u8], cap: OutputCap) -> String {
        let d = drain(Some(std::io::Cursor::new(data.to_vec())), cap);
        d.collect(Instant::now() + Duration::from_secs(5))
    }

    #[test]
    fn tail_cap_keeps_the_end_of_the_output() {
        let data = "0123456789".repeat(5_000);
        let out = drained(data.as_bytes(), OutputCap { bytes: 100, keep: KeepEnd::Tail });
        assert_eq!(out, data[data.len() - 100..]);
    }

    #[test]
    fn head_cap_keeps_the_start_and_one_sentinel_byte() {
        let data = "abcdefghij".repeat(5_000);
        let out = drained(data.as_bytes(), OutputCap::head(100));
        assert_eq!(out.len(), 101, "the extra byte tells the caller the output was cut");
        assert!(data.starts_with(&out));
    }

    #[test]
    fn head_cap_leaves_short_output_untouched() {
        assert_eq!(drained(b"short", OutputCap::head(100)), "short");
    }

    #[test]
    fn cancel_flag_is_shared_between_clones() {
        let a = CancelFlag::default();
        let b = a.clone();
        assert!(!b.is_cancelled());
        a.cancel();
        assert!(b.is_cancelled());
    }

    #[cfg(windows)]
    mod windows {
        use super::*;

        fn cmd_c(script: &str) -> Command {
            use std::os::windows::process::CommandExt;
            let mut c = Command::new("cmd.exe");
            c.raw_arg(format!("/D /S /C \"{script}\"")).current_dir(std::env::temp_dir());
            hide_window(&mut c);
            c
        }

        fn run(script: &str, timeout_s: u64, cancel: Option<&CancelFlag>) -> Result<GitOut, String> {
            run_command(cmd_c(script), Duration::from_secs(timeout_s), cancel, &KillTree::Native)
        }

        fn cancel_after(flag: &CancelFlag, ms: u64) {
            let f = flag.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(ms));
                f.cancel();
            });
        }

        #[test]
        fn exit_codes_and_output() {
            let o = run("echo hello", 20, None).unwrap();
            assert!(o.ok && o.stdout.contains("hello"), "{o:?}");
            let o = run("echo oops 1>&2 && exit 3", 20, None).unwrap();
            assert!(!o.ok && o.stderr.contains("oops"), "{o:?}");
        }

        #[test]
        fn output_is_bounded_and_keeps_the_end() {
            let o = run("for /L %i in (1,1,20000) do @echo line%i", 60, None).unwrap();
            assert!(o.ok);
            assert!(o.stdout.len() <= OUTPUT_KEEP_BYTES, "{}", o.stdout.len());
            assert!(o.stdout.contains("line20000"));
        }

        #[test]
        fn cancel_kills_the_command() {
            let flag = CancelFlag::default();
            cancel_after(&flag, 300);
            let t = Instant::now();
            let e = run("ping -n 60 127.0.0.1", 120, Some(&flag)).unwrap_err();
            assert!(e.starts_with("cancelled"), "{e}");
            assert!(t.elapsed() < Duration::from_secs(10));
        }

        #[test]
        fn already_cancelled_does_not_spawn() {
            let flag = CancelFlag::default();
            flag.cancel();
            let marker = std::env::temp_dir().join(format!("cc-proc-{}.txt", new_run_marker()));
            let e = run(&format!("echo x> {}", marker.display()), 20, Some(&flag)).unwrap_err();
            assert_eq!(e, "cancelled");
            assert!(!marker.exists());
        }

        #[test]
        fn timeout_kills_the_command() {
            let t = Instant::now();
            let e = run("echo before && ping -n 60 127.0.0.1", 1, None).unwrap_err();
            assert!(e.starts_with("timed out after 1 s"), "{e}");
            assert!(e.contains("--- last output ---") && e.contains("before"), "{e}");
            assert!(t.elapsed() < Duration::from_secs(10));
        }

        #[test]
        fn grandchildren_are_killed_with_the_tree() {
            let flag = CancelFlag::default();
            cancel_after(&flag, 500);
            let t = Instant::now();
            let e = run("cmd /c ping -n 60 127.0.0.1", 120, Some(&flag)).unwrap_err();
            assert!(e.starts_with("cancelled"), "{e}");
            assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
        }
    }
}
