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

/// Tetto dell'output catturato di uno stream (`GitOut::truncated` dice se lo stdout l'ha superato).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputCap {
    pub bytes: usize,
    pub keep: KeepEnd,
}

impl OutputCap {
    /// Tetto dei comandi dell'automazione: gli ultimi `OUTPUT_KEEP_BYTES`.
    pub const DEFAULT: OutputCap = OutputCap { bytes: OUTPUT_KEEP_BYTES, keep: KeepEnd::Tail };

    /// I primi `bytes` byte.
    pub const fn head(bytes: usize) -> OutputCap {
        OutputCap { bytes, keep: KeepEnd::Head }
    }
}

/// Limiti di un'esecuzione: durata, output tenuto ed eventuale annullamento.
#[derive(Debug, Clone, Copy)]
pub struct RunLimits<'a> {
    pub timeout: Duration,
    pub cap: OutputCap,
    pub cancel: Option<&'a CancelFlag>,
}

impl RunLimits<'_> {
    /// Senza annullamento.
    pub const fn new(timeout: Duration, cap: OutputCap) -> Self {
        Self { timeout, cap, cancel: None }
    }
}

/// Byte letti da uno stream e se se ne sono scartati.
#[derive(Default)]
struct Captured {
    bytes: Vec<u8>,
    cut: bool,
}

/// Uno stream raccolto: il testo (lossy) e se i byte grezzi superavano il tetto.
struct Collected {
    text: String,
    truncated: bool,
}

/// Parte tenuta (secondo `OutputCap`) di uno stream, letto da un thread.
struct Drain {
    buf: Arc<Mutex<Captured>>,
    done: mpsc::Receiver<()>,
    cap: OutputCap,
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>, cap: OutputCap) -> Drain {
    let buf = Arc::new(Mutex::new(Captured::default()));
    let (tx, done) = mpsc::channel();
    let shared = buf.clone();
    std::thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let mut c = lock(&shared);
                match cap.keep {
                    KeepEnd::Tail => {
                        c.bytes.extend_from_slice(&chunk[..n]);
                        // Si taglia a blocchi: memoria limitata a ~2x il tetto.
                        if c.bytes.len() > 2 * cap.bytes {
                            let cut = c.bytes.len() - cap.bytes;
                            c.bytes.drain(..cut);
                            c.cut = true;
                        }
                    }
                    KeepEnd::Head => {
                        // Il resto si legge comunque (la pipe non deve riempirsi) ma si scarta.
                        let room = cap.bytes.saturating_sub(c.bytes.len());
                        c.bytes.extend_from_slice(&chunk[..n.min(room)]);
                        c.cut |= n > room;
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
    /// raccolto (lossy: un taglio dentro una sequenza UTF-8 non fa panico). Il
    /// troncamento si decide sui byte grezzi: la conversione lossy allunga il
    /// testo (ogni byte non UTF-8 diventa U+FFFD, 3 byte).
    fn collect(&self, deadline: Instant) -> Collected {
        let _ = self.done.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        let c = lock(&self.buf);
        let len = c.bytes.len();
        let range = match self.cap.keep {
            KeepEnd::Tail => len.saturating_sub(self.cap.bytes)..len,
            KeepEnd::Head => 0..len.min(self.cap.bytes),
        };
        let truncated = c.cut || range.len() < len;
        Collected { text: String::from_utf8_lossy(&c.bytes[range]).into_owned(), truncated }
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

/// Uccide il gruppo di processi guidato da `pid` (i comandi lanciati con
/// `process_group(0)`). Se `pid` non guida un gruppo non succede nulla.
#[cfg(unix)]
fn kill_process_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn kill_tree(child: &mut Child, how: &KillTree) {
    if let KillTree::Wsl { distro, marker } = how {
        // Il kill non passa da `run_command`: sarebbe ricorsivo.
        let _ = output_with_timeout(&mut wsl_kill_command(distro, marker), KILL_WAIT);
    }
    #[cfg(windows)]
    taskkill_tree(child.id());
    #[cfg(unix)]
    kill_process_group(child.id());
    // Rete di sicurezza.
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
        let stdout = out.collect(deadline);
        GitOut { ok, stdout: stdout.text, stderr: err.collect(deadline).text, truncated: stdout.truncated }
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
    run_wsl_limited(distro, dir, argv, RunLimits::new(timeout, OutputCap::DEFAULT))
}

/// Come `run_wsl` con i limiti scelti dal chiamante.
pub(super) fn run_wsl_limited(distro: &str, dir: &str, argv: &[&str], limits: RunLimits) -> Result<GitOut, String> {
    let marker = new_run_marker();
    let cmd = marked_wsl_command(distro, dir, argv, &marker);
    let how = KillTree::Wsl { distro: distro.to_string(), marker };
    run_command_capped(cmd, limits.timeout, limits.cancel, &how, limits.cap)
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

    fn drained(data: &[u8], cap: OutputCap) -> Collected {
        let d = drain(Some(std::io::Cursor::new(data.to_vec())), cap);
        d.collect(Instant::now() + Duration::from_secs(5))
    }

    #[test]
    fn tail_cap_keeps_the_end_of_the_output() {
        let data = "0123456789".repeat(5_000);
        let out = drained(data.as_bytes(), OutputCap { bytes: 100, keep: KeepEnd::Tail });
        assert_eq!(out.text, data[data.len() - 100..]);
        assert!(out.truncated);
    }

    #[test]
    fn tail_cap_cut_only_at_collect_time_is_still_truncated() {
        let out = drained(&[b'x'; 150], OutputCap { bytes: 100, keep: KeepEnd::Tail });
        assert_eq!((out.text.len(), out.truncated), (100, true));
    }

    #[test]
    fn head_cap_keeps_the_start_and_says_it_cut() {
        let data = "abcdefghij".repeat(5_000);
        let out = drained(data.as_bytes(), OutputCap::head(100));
        assert_eq!(out.text, data[..100]);
        assert!(out.truncated);
    }

    #[test]
    fn output_exactly_at_the_cap_is_not_truncated() {
        let out = drained(&[b'x'; 100], OutputCap::head(100));
        assert_eq!((out.text.len(), out.truncated), (100, false));
    }

    #[test]
    fn head_cap_leaves_short_output_untouched() {
        let out = drained(b"short", OutputCap::head(100));
        assert_eq!((out.text.as_str(), out.truncated), ("short", false));
    }

    #[test]
    fn non_utf8_output_under_the_cap_is_not_truncated() {
        // 80 byte non UTF-8: 240 byte di testo lossy, ma 80 byte grezzi sotto il tetto di 100.
        let out = drained(&[0xE9; 80], OutputCap::head(100));
        assert!(out.text.len() > 100 && !out.truncated, "{}", out.text.len());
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
