//! Una conversazione a voce vista dall'app: il processo che ascolta, l'audio che gli si
//! manda, cio' che dice. Finisce se la chiude l'utente, se il motore si perde o se il PC
//! viene bloccato; in ogni caso il processo muore e la memoria torna libera.

use super::engine::protocol::{argument, Message, VoiceEvent, VoiceStop};
use super::engine::turns::Closing;
use crate::platform::{hide_window, kill_tree, read_line, spawn_tied_to_app, Line};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

/// L'argomento che fa partire il processo che ascolta.
pub const ENGINE_FLAG: &str = "--voice-engine";
/// Messaggi in attesa: alcuni secondi di audio. Oltre, il motore e' fermo.
const OUTBOX_MAX: usize = 128;
/// Byte di una riga: un minuto di parole ne occupa pochi KB.
const LINE_MAX: usize = 256 * 1024;
/// Ogni quanto si controlla se il PC e' bloccato.
const LOCK_POLL: Duration = Duration::from_secs(1);

const ENDED: &str = "La conversazione a voce è finita.";

type Publish = dyn Fn(VoiceEvent) + Send + Sync;

pub struct Session {
    child: Mutex<Option<Child>>,
    outbox: SyncSender<Message>,
    publish: Box<Publish>,
    /// Chi la chiude per primo ne dice il motivo.
    ended: AtomicBool,
}

impl Session {
    /// Lancia `exe` nella cartella dei componenti, gia' verificati.
    pub fn start(exe: &str, files: &Path, closing: Closing, publish: Box<Publish>) -> Result<Arc<Self>, String> {
        let mut command = Command::new(exe);
        hide_window(&mut command).current_dir(files).args([ENGINE_FLAG, &argument(closing)]);
        // I messaggi delle librerie native non si conservano: potrebbero citare cio' che si e' detto.
        command.stderr(Stdio::null());
        Self::over(command, publish)
    }

    fn over(mut command: Command, publish: Box<Publish>) -> Result<Arc<Self>, String> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = spawn_tied_to_app(command).map_err(|e| format!("Motore di ascolto non avviato: {e}."))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            kill_tree(child);
            return Err("Motore di ascolto non avviato.".to_string());
        };
        let (outbox, messages) = sync_channel(OUTBOX_MAX);
        let session = Arc::new(Self { child: Mutex::new(Some(child)), outbox, publish, ended: AtomicBool::new(false) });
        std::thread::spawn(move || write_messages(stdin, &messages));
        let heard = Arc::clone(&session);
        std::thread::spawn(move || heard.read_events(BufReader::new(stdout)));
        Ok(session)
    }

    /// Manda audio o un segnale. Se il motore non sta al passo la conversazione finisce.
    pub fn send(&self, message: Message) -> Result<(), String> {
        if self.ended.load(Ordering::SeqCst) {
            return Err(ENDED.to_string());
        }
        self.outbox.try_send(message).map_err(|_| {
            self.end(Some(VoiceStop::EngineLost));
            ENDED.to_string()
        })
    }

    /// La chiude l'utente.
    pub fn close(&self) {
        self.end(None);
    }

    /// Chiude tutto, una volta sola; `reason`: cosa dire se non l'ha chiesto l'utente.
    fn end(&self, reason: Option<VoiceStop>) {
        if self.ended.swap(true, Ordering::SeqCst) {
            return;
        }
        let child = self.child.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(child) = child {
            kill_tree(child);
        }
        if let Some(reason) = reason {
            (self.publish)(VoiceEvent::Stopped { reason });
        }
    }

    fn read_events(&self, mut stdout: impl BufRead) {
        // Un errore di lettura o una riga impossibile valgono come la fine del processo.
        while let Ok(Some(Line::Text(line))) = read_line(&mut stdout, LINE_MAX) {
            let Ok(event) = serde_json::from_str(&line) else { break };
            if self.ended.load(Ordering::SeqCst) {
                return;
            }
            (self.publish)(event);
        }
        self.end(Some(VoiceStop::EngineLost));
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.end(None);
    }
}

/// Finisce quando il processo chiude stdin o la sessione sparisce.
fn write_messages(mut stdin: ChildStdin, messages: &Receiver<Message>) {
    while let Ok(message) = messages.recv() {
        if message.write(&mut stdin).is_err() {
            break;
        }
    }
}

/// Chiude la conversazione quando il PC viene bloccato.
pub fn watch_lock(session: &Arc<Session>, locked: fn() -> bool) {
    let session: Weak<Session> = Arc::downgrade(session);
    std::thread::spawn(move || loop {
        std::thread::sleep(LOCK_POLL);
        let Some(session) = session.upgrade() else { return };
        if session.ended.load(Ordering::SeqCst) {
            return;
        }
        if locked() {
            return session.end(Some(VoiceStop::Locked));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Sender};
    use std::time::Instant;

    const PATIENCE: Duration = Duration::from_secs(30);

    fn publisher(events: Sender<VoiceEvent>) -> Box<Publish> {
        let events = Mutex::new(events);
        Box::new(move |event| {
            let _ = events.lock().unwrap().send(event);
        })
    }

    /// Una sessione su un processo qualunque, che non e' il motore vero.
    fn session(program: &str, args: &[&str], events: Sender<VoiceEvent>) -> Arc<Session> {
        let mut command = Command::new(program);
        command.args(args).stderr(Stdio::null());
        Session::over(command, publisher(events)).unwrap()
    }

    /// Un processo che resta vivo finche' non lo si chiude.
    fn waiting(events: Sender<VoiceEvent>) -> Arc<Session> {
        if cfg!(windows) {
            session("cmd", &["/C", "pause >nul"], events)
        } else {
            session("sleep", &["60"], events)
        }
    }

    #[test]
    fn a_lost_engine_is_told_once() {
        let (events, heard) = channel();
        let (program, args) = if cfg!(windows) { ("cmd", ["/C", "echo boh"]) } else { ("sh", ["-c", "echo boh"]) };
        let session = session(program, &args, events);
        let lost = VoiceEvent::Stopped { reason: VoiceStop::EngineLost };
        assert_eq!(heard.recv_timeout(PATIENCE).unwrap(), lost);
        assert!(session.send(Message::Reset).is_err());
        session.close();
        assert!(heard.try_recv().is_err());
    }

    #[test]
    fn closing_kills_the_process_and_says_nothing() {
        let (events, heard) = channel();
        let session = waiting(events);
        session.send(Message::Reset).unwrap();
        session.close();
        assert!(session.child.lock().unwrap().is_none());
        assert!(session.send(Message::Reset).is_err());
        assert!(heard.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_locked_pc_ends_the_conversation() {
        let (events, heard) = channel();
        let session = waiting(events);
        let started = Instant::now();
        watch_lock(&session, || true);
        assert_eq!(heard.recv_timeout(PATIENCE).unwrap(), VoiceEvent::Stopped { reason: VoiceStop::Locked });
        assert!(started.elapsed() >= LOCK_POLL && session.child.lock().unwrap().is_none());
    }
}
