//! Processi che ne lanciano altri (gli shim npm, un CLI coi suoi server): si fermano per
//! intero, e il loro stderr si svuota tenendone la coda.

use std::io::Read;
#[cfg(any(windows, unix))]
use std::process::Stdio;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, PoisonError};

/// Il processo nasce in un gruppo suo, cosi' `kill_tree` ne ferma anche i figli. Su Windows
/// non serve: li trova `taskkill`.
pub(crate) fn own_process_group(command: &mut Command) -> &mut Command {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    command
}

/// Termina il processo e i suoi figli, e ne aspetta la fine. Il processo va lanciato con
/// `own_process_group`.
pub(crate) fn kill_tree(mut child: Child) {
    #[cfg(windows)]
    {
        let mut kill = Command::new("taskkill");
        kill.args(["/T", "/F", "/PID", &child.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null());
        super::hide_window(&mut kill);
        let _ = kill.status();
    }
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Tiene gli ultimi `keep` caratteri di `text`.
fn keep_tail(text: &mut String, keep: usize) {
    let excess = text.chars().count().saturating_sub(keep);
    if excess > 0 {
        let at = text.char_indices().nth(excess).map_or(text.len(), |(at, _)| at);
        text.drain(..at);
    }
}

/// Svuota lo stderr del processo (se si riempisse lo bloccherebbe) tenendone in `tail` gli
/// ultimi `keep` caratteri.
pub(crate) fn drain_stderr(mut stderr: impl Read + Send + 'static, tail: Arc<Mutex<String>>, keep: usize) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            let mut tail = tail.lock().unwrap_or_else(PoisonError::into_inner);
            tail.push_str(&String::from_utf8_lossy(&buf[..n]));
            keep_tail(&mut tail, keep);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_keeps_the_last_characters() {
        let tail_of = |text: &str, keep| {
            let mut text = text.to_string();
            keep_tail(&mut text, keep);
            text
        };
        assert_eq!(tail_of("abcdef", 4), "cdef");
        assert_eq!(tail_of("abc", 4), "abc");
        assert_eq!(tail_of("perché", 2), "hé");
    }
}
