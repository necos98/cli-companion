//! Una chiamata di `curl` in cui tutto e' riservato, anche l'indirizzo: la
//! configurazione intera (URL, intestazioni, corpo) passa da stdin, mai dagli
//! argomenti del processo, e cio' che curl scrive su stderr si scarta. L'errore
//! porta solo il codice di uscita.
//!
//! La chiamata puo' durare a lungo (long polling): chi la esegue aspetta senza
//! controlli periodici e `PrivateCall::cancel`, da un altro thread, la interrompe
//! uccidendo curl. Il processo e' comunque legato alla vita dell'app.

use super::curl_bin;
use crate::platform::{hide_window, spawn_tied_to_app};
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Perche' una chiamata non ha dato una risposta. Nessuna variante porta testo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallError {
    Cancelled,
    /// curl non parte (manca nel PATH, risorse esaurite).
    NotStarted,
    /// curl e' uscito con questo codice (`man curl`, "EXIT CODES").
    Exit(Option<i32>),
    /// La risposta supera il tetto.
    TooLarge,
}

#[derive(Default)]
struct Slot {
    cancelled: bool,
    child: Option<Child>,
}

/// Le chiamate di un thread, una alla volta. Dopo `cancel` non ne partono altre.
#[derive(Default)]
pub(crate) struct PrivateCall(Mutex<Slot>);

impl PrivateCall {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Interrompe la chiamata in corso e rifiuta le successive.
    pub fn cancel(&self) {
        let mut slot = self.slot();
        slot.cancelled = true;
        if let Some(child) = slot.child.as_mut() {
            kill(child);
        }
    }

    /// Esegue curl con `config` (il formato di `--config`) e restituisce al piu'
    /// `max_bytes` di risposta. Bloccante: la durata la limita `max-time` nella
    /// configurazione.
    pub fn run(&self, config: &[u8], max_bytes: u64) -> Result<Vec<u8>, CallError> {
        let mut curl = Command::new(curl_bin());
        // `-q`: un `.curlrc` dell'utente potrebbe scrivere la richiesta in un file di traccia.
        curl.args(["-q", "--config", "-"]);
        self.run_command(curl, config, max_bytes)
    }

    fn run_command(&self, mut command: Command, input: &[u8], max_bytes: u64) -> Result<Vec<u8>, CallError> {
        if self.slot().cancelled {
            return Err(CallError::Cancelled);
        }
        hide_window(&mut command).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = spawn_tied_to_app(command).map_err(|_| CallError::NotStarted)?;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        {
            let mut slot = self.slot();
            if slot.cancelled {
                // Annullata mentre il processo partiva.
                kill(&mut child);
            }
            slot.child = Some(child);
        }
        if let Some(mut pipe) = stdin {
            // Se curl esce prima di leggere tutto, lo dice il suo codice di uscita.
            let _ = pipe.write_all(input);
        }
        let mut output = Vec::new();
        let read = stdout.map_or(Ok(0), |pipe| pipe.take(max_bytes.saturating_add(1)).read_to_end(&mut output));
        let too_large = output.len() as u64 > max_bytes;

        let (child, cancelled) = {
            let mut slot = self.slot();
            (slot.child.take(), slot.cancelled)
        };
        let Some(mut child) = child else { return Err(CallError::Exit(None)) };
        if too_large || read.is_err() {
            kill(&mut child);
        }
        let status = child.wait();
        match status {
            _ if cancelled => Err(CallError::Cancelled),
            _ if too_large => Err(CallError::TooLarge),
            Ok(status) if status.success() => Ok(output),
            Ok(status) => Err(CallError::Exit(status.code())),
            Err(_) => Err(CallError::Exit(None)),
        }
    }
}

/// Un processo gia' uscito non si puo' uccidere: non e' un errore.
fn kill(child: &mut Child) {
    let _ = child.kill();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const MAX: u64 = 1024;

    /// Un figlio che ripete su stdout cio' che legge da stdin.
    fn echo() -> Command {
        if cfg!(windows) {
            let mut command = Command::new("findstr");
            command.arg("^");
            command
        } else {
            Command::new("cat")
        }
    }

    /// Un figlio che non finisce prima di mezzo minuto.
    fn slow() -> Command {
        if cfg!(windows) {
            let mut command = Command::new("ping");
            command.args(["-n", "30", "127.0.0.1"]);
            command
        } else {
            let mut command = Command::new("sleep");
            command.arg("30");
            command
        }
    }

    #[test]
    fn the_input_travels_on_stdin_and_the_output_comes_back() {
        let output = PrivateCall::default().run_command(echo(), b"riservato\n", MAX).unwrap();
        assert_eq!(String::from_utf8(output).unwrap().trim_end(), "riservato");
    }

    #[test]
    fn an_output_over_the_limit_is_refused() {
        let result = PrivateCall::default().run_command(echo(), b"0123456789\n", 4);
        assert_eq!(result, Err(CallError::TooLarge));
    }

    #[test]
    fn a_missing_program_is_reported_without_details() {
        let missing = Command::new("programma-che-non-esiste-cli-companion");
        assert_eq!(PrivateCall::default().run_command(missing, b"", MAX), Err(CallError::NotStarted));
    }

    #[test]
    fn cancelling_kills_the_running_child_and_refuses_the_next_calls() {
        let call = Arc::new(PrivateCall::default());
        let running = call.clone();
        let started = Instant::now();
        let worker = std::thread::spawn(move || running.run_command(slow(), b"", MAX));
        // Annullata prima o dopo il lancio del figlio: l'esito non cambia.
        call.cancel();
        assert_eq!(worker.join().unwrap(), Err(CallError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(20), "il figlio non e' stato ucciso");
        assert!(call.slot().child.is_none());
        assert_eq!(call.run_command(echo(), b"x\n", MAX), Err(CallError::Cancelled));
    }
}
