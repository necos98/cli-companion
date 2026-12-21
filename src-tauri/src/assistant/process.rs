//! Il processo vero di una sessione: un thread scrive le righe, uno le legge. Muore con
//! l'app, e quando si ferma si porta via i figli.

use super::lock;
use super::port::{AssistantProcess, ProcessSink};
use crate::platform::{drain_stderr, kill_tree, own_process_group, read_line, spawn_tied_to_app, Line};
use std::io::{BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Byte di una riga: la piu' lunga e' l'elenco iniziale degli strumenti.
const LINE_MAX: usize = 4 * 1024 * 1024;
/// Righe in attesa di essere scritte: ne servono una o due.
const OUTBOX_MAX: usize = 16;
/// Quanto ha il processo per le ultime righe: cancellare una conversazione dura decine di millisecondi.
const FAREWELL_TIME: Duration = Duration::from_millis(400);
/// Caratteri ricordati dello stderr.
const STDERR_KEPT: usize = 500;

pub struct ChildProcess {
    child: Mutex<Option<Child>>,
    outbox: SyncSender<String>,
    stdout: Mutex<Option<ChildStdout>>,
    stderr: Arc<Mutex<String>>,
}

/// Finisce quando il processo chiude stdin o la sessione sparisce.
fn write_lines(mut stdin: ChildStdin, lines: &Receiver<String>) {
    while let Ok(mut line) = lines.recv() {
        line.push('\n');
        if stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush()).is_err() {
            break;
        }
    }
}

impl ChildProcess {
    pub fn spawn(mut command: Command) -> Result<Self, String> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        own_process_group(&mut command);
        let mut child = spawn_tied_to_app(command).map_err(|e| format!("processo non avviato: {e}"))?;
        let channels = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = channels else {
            kill_tree(child);
            return Err("processo senza canali".to_string());
        };
        let tail: Arc<Mutex<String>> = Arc::default();
        drain_stderr(stderr, Arc::clone(&tail), STDERR_KEPT);
        let (outbox, lines) = sync_channel(OUTBOX_MAX);
        std::thread::spawn(move || write_lines(stdin, &lines));
        Ok(Self { child: Mutex::new(Some(child)), outbox, stdout: Mutex::new(Some(stdout)), stderr: tail })
    }
}

impl AssistantProcess for ChildProcess {
    fn listen(&self, sink: Arc<dyn ProcessSink>) {
        let Some(stdout) = lock(&self.stdout).take() else { return };
        let stderr = Arc::clone(&self.stderr);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            // Un errore di lettura vale come la fine del processo.
            while let Ok(Some(line)) = read_line(&mut reader, LINE_MAX) {
                match line {
                    Line::Text(line) => sink.line(&line),
                    Line::TooLong => log::warn!("assistente: riga troppo lunga, scartata"),
                }
            }
            let said = lock(&stderr).clone();
            sink.ended(&said);
        });
    }

    fn send(&self, line: String) {
        // Coda piena o chiusa: il processo non legge piu', e chi aspetta ha un limite di tempo.
        if self.outbox.try_send(line).is_err() {
            log::warn!("assistente: il processo non riceve piu' messaggi");
        }
    }

    fn kill(&self) {
        let child = lock(&self.child).take();
        if let Some(child) = child {
            kill_tree(child);
        }
    }

    fn dismiss(&self, farewell: Vec<String>) {
        if !farewell.is_empty() && lock(&self.child).is_some() {
            for line in farewell {
                self.send(line);
            }
            std::thread::sleep(FAREWELL_TIME);
        }
        self.kill();
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        self.kill();
    }
}
