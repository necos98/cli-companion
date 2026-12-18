//! Esecuzione di processi con timeout e output limitato.

use super::spawn_tied_to_app;
use std::io::Read;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Byte tenuti per ciascuno stream (stdout, stderr): il resto si legge e si
/// scarta, cosi' un figlio loquace non si blocca su una pipe piena ne' fa
/// crescere la memoria senza limite.
pub(crate) const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
/// Intervallo di controllo dell'uscita del figlio.
const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// Attesa dello svuotamento delle pipe dopo l'uscita (o il kill) del figlio.
const DRAIN_GRACE: Duration = Duration::from_secs(1);
const READ_CHUNK_BYTES: usize = 8192;

/// Stream di un figlio letto da un thread dedicato.
struct Drain {
    buf: Arc<Mutex<Vec<u8>>>,
    done: mpsc::Receiver<()>,
}

impl Drain {
    fn spawn<R: Read + Send + 'static>(pipe: Option<R>, limit: usize) -> Self {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let (tx, done) = mpsc::channel();
        if let Some(mut pipe) = pipe {
            let shared = buf.clone();
            std::thread::spawn(move || {
                let mut chunk = [0u8; READ_CHUNK_BYTES];
                while let Ok(n) = pipe.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    let mut kept = shared.lock().unwrap();
                    let room = limit.saturating_sub(kept.len());
                    kept.extend_from_slice(&chunk[..n.min(room)]);
                }
                let _ = tx.send(());
            });
        } else {
            let _ = tx.send(());
        }
        Self { buf, done }
    }

    /// Attende la fine della lettura (al massimo `DRAIN_GRACE`: un nipote che
    /// tiene aperta la pipe non deve bloccare) e ritorna quanto raccolto.
    fn collect(&self) -> Vec<u8> {
        let _ = self.done.recv_timeout(DRAIN_GRACE);
        std::mem::take(&mut *self.buf.lock().unwrap())
    }
}

/// Come `Command::output` ma con timeout: allo scadere il figlio viene
/// ucciso e si ritorna `TimedOut`. stdin e' nullo; di ogni stream si tengono
/// al piu' `MAX_OUTPUT_BYTES`.
pub(crate) fn output_with_timeout(cmd: &mut Command, timeout: Duration) -> std::io::Result<Output> {
    output_with_limit(cmd, None, timeout, MAX_OUTPUT_BYTES)
}

/// Come `output_with_timeout`, ma il figlio riceve `input` su stdin (scritto da un
/// thread dedicato, poi chiuso): per passare un contenuto senza file intermedi, per
/// esempio un file da salvare dentro una distro WSL.
pub(crate) fn output_with_input(cmd: &mut Command, input: Vec<u8>, timeout: Duration) -> std::io::Result<Output> {
    output_with_limit(cmd, Some(input), timeout, MAX_OUTPUT_BYTES)
}

/// Come `output_with_input`, per un lavoro lungo che l'utente puo' annullare: appena
/// `cancelled` risponde `true` il figlio viene ucciso e si ritorna `Interrupted`. Il
/// figlio e' legato alla vita dell'app (`spawn_tied_to_app`).
pub(crate) fn output_cancellable(
    mut cmd: Command,
    input: Vec<u8>,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> std::io::Result<Output> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    supervise(spawn_tied_to_app(cmd)?, Some(input), timeout, MAX_OUTPUT_BYTES, cancelled)
}

fn output_with_limit(
    cmd: &mut Command,
    input: Option<Vec<u8>>,
    timeout: Duration,
    limit: usize,
) -> std::io::Result<Output> {
    let stdin = if input.is_some() { Stdio::piped() } else { Stdio::null() };
    let child = cmd.stdin(stdin).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    supervise(child, input, timeout, limit, &|| false)
}

/// Perche' un figlio e' stato fermato prima che uscisse da solo.
enum Stopped {
    TimedOut,
    Cancelled,
}

/// Segue un figlio gia' lanciato con le pipe aperte: gli passa `input`, ne raccoglie
/// l'output e lo uccide allo scadere di `timeout` o quando `cancelled` lo chiede.
fn supervise(
    mut child: Child,
    input: Option<Vec<u8>>,
    timeout: Duration,
    limit: usize,
    cancelled: &dyn Fn() -> bool,
) -> std::io::Result<Output> {
    if let (Some(input), Some(mut pipe)) = (input, child.stdin.take()) {
        // Un figlio che non legge tutto (o esce prima) fa fallire la scrittura: lo dira' il suo exit code.
        std::thread::spawn(move || {
            let _ = std::io::Write::write_all(&mut pipe, &input);
        });
    }
    let stdout = Drain::spawn(child.stdout.take(), limit);
    let stderr = Drain::spawn(child.stderr.take(), limit);

    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Ok(status);
        }
        let stopped = if cancelled() {
            Some(Stopped::Cancelled)
        } else if Instant::now() >= deadline {
            Some(Stopped::TimedOut)
        } else {
            None
        };
        if let Some(reason) = stopped {
            let _ = child.kill();
            let _ = child.wait();
            break Err(reason);
        }
        std::thread::sleep(POLL_INTERVAL);
    };
    let (stdout, stderr) = (stdout.collect(), stderr.collect());
    match status {
        Ok(status) => Ok(Output { status, stdout, stderr }),
        Err(Stopped::TimedOut) => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("nessuna risposta entro {}s", timeout.as_secs()),
        )),
        Err(Stopped::Cancelled) => Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "annullato")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn output_with_timeout_kills_hung_child_and_captures_output() {
        let mut slow = Command::new("ping");
        slow.args(["-n", "30", "127.0.0.1"]);
        let t = Instant::now();
        let err = output_with_timeout(&mut slow, Duration::from_millis(300)).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
        assert!(t.elapsed() < Duration::from_secs(5));

        let mut ok = Command::new("cmd");
        ok.args(["/c", "echo ciao"]);
        let out = output_with_timeout(&mut ok, Duration::from_secs(10)).unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("ciao"));
    }

    #[cfg(windows)]
    #[test]
    fn output_is_truncated_to_the_limit_without_blocking_the_child() {
        let mut cmd = Command::new("cmd");
        cmd.args(["/c", "echo 0123456789 & echo 0123456789 & echo 0123456789"]);
        let out = output_with_limit(&mut cmd, None, Duration::from_secs(10), 16).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), 16);
    }

    /// Un figlio che ripete su stdout cio' che legge da stdin.
    fn echo_command() -> Command {
        #[cfg(windows)]
        {
            // `findstr` ripete le righe che corrispondono: "^" le prende tutte.
            let mut c = Command::new("findstr");
            c.arg("^");
            c
        }
        #[cfg(not(windows))]
        Command::new("cat")
    }

    /// Un figlio che non finisce prima di mezzo minuto.
    fn slow_command() -> Command {
        #[cfg(windows)]
        {
            let mut c = Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        }
        #[cfg(not(windows))]
        {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        }
    }

    fn without_carriage_returns(bytes: Vec<u8>) -> Vec<u8> {
        bytes.into_iter().filter(|b| *b != b'\r').collect()
    }

    #[test]
    fn the_input_reaches_the_child_on_stdin() {
        let input = b"riga uno\nriga due \xE2\x9C\x93\n".to_vec();
        let out = output_with_input(&mut echo_command(), input.clone(), Duration::from_secs(10)).unwrap();
        assert!(out.status.success());
        assert_eq!(without_carriage_returns(out.stdout), input);
    }

    #[test]
    fn a_cancellable_child_gets_its_input_and_returns_its_output() {
        let input = b"una riga\n".to_vec();
        let out = output_cancellable(echo_command(), input.clone(), Duration::from_secs(10), &|| false).unwrap();
        assert!(out.status.success());
        assert_eq!(without_carriage_returns(out.stdout), input);
    }

    #[test]
    fn cancelling_kills_the_child_long_before_its_timeout() {
        let started = Instant::now();
        let err = output_cancellable(slow_command(), Vec::new(), Duration::from_secs(25), &|| true).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::Interrupted);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_cancellable_child_still_times_out() {
        let err = output_cancellable(slow_command(), Vec::new(), Duration::from_millis(100), &|| false).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
    }

    #[test]
    fn drain_keeps_at_most_the_limit_and_reads_the_whole_stream() {
        let source = std::io::repeat(b'x').take(100_000);
        let drain = Drain::spawn(Some(source), 1000);
        assert_eq!(drain.collect().len(), 1000);
    }

    #[test]
    fn drain_without_a_pipe_is_empty() {
        let drain = Drain::spawn(None::<std::io::Empty>, 10);
        assert!(drain.collect().is_empty());
    }
}
