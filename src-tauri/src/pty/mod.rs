//! Terminali: una shell per tab dentro un PTY, con output su un canale
//! dedicato. `registry` tiene le sessioni (limite e unicita' del tab sotto
//! lo stesso lock), `spawn` costruisce comando e PTY, `env` l'ambiente,
//! `io` i thread dei flussi, `exit` la chiusura all'uscita dell'app.

mod env;
mod exit;
mod io;
pub(crate) mod keys;
mod registry;
mod spawn;
mod staged_env;
#[cfg(test)]
mod tests;

use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use ts_rs::TS;

use crate::agents::LaunchContext;
use crate::workspaces::WorkspaceStore;
use env::env_vars;
use io::{spawn_reader, spawn_writer};
pub use registry::TabPlace;
use registry::{PtySession, Reservation, ReserveError, SharedRegistry};
use spawn::{check_start_dir, open_pty, pty_size, session_command, start_dir};
use staged_env::StagedEnv;

/// Messaggi sul canale dedicato di una sessione: `{kind:"output",data}` o
/// `{kind:"exit"}`. Un canale per terminale (invece di un evento globale)
/// evita che ogni tab riceva e scarti l'output di tutti gli altri.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[ts(export)]
pub enum PtyEvent {
    Output { data: String },
    Exit,
}

#[derive(Default)]
pub struct PtyState {
    registry: SharedRegistry,
    /// Ambiente chiesto dalle integrazioni per i tab che il backend ha creato.
    staged_env: StagedEnv,
}

/// Richiesta di apertura di un terminale, come arriva dal frontend.
struct SpawnRequest {
    workspace_id: String,
    tab_id: String,
    cols: u16,
    rows: u16,
    cwd: Option<String>,
}

/// Async: lo spawn verifica la cartella WSL con `wsl.exe` (secondi a VM
/// spenta) e avvia la shell; sul main thread congelerebbe la finestra.
#[tauri::command]
pub async fn pty_spawn(
    app: AppHandle,
    workspace_id: String,
    tab_id: String,
    cols: u16,
    rows: u16,
    cwd: Option<String>,
    on_event: Channel<PtyEvent>,
) -> Result<u32, String> {
    if !crate::ipc::is_valid_tab_id(&tab_id) {
        return Err("id tab non valido".to_string());
    }
    let request = SpawnRequest { workspace_id, tab_id, cols, rows, cwd };
    crate::blocking(move || open_session(&app, &request, on_event)).await
}

/// Prenota lo slot, avvia la shell e la rende viva. Se un passo fallisce la
/// prenotazione si libera da sola (drop).
fn open_session(app: &AppHandle, request: &SpawnRequest, on_event: Channel<PtyEvent>) -> Result<u32, String> {
    let registry = &app.state::<PtyState>().registry;
    // Un'apertura che fallisce prima di preparare l'agente non consuma il lancio
    // annunciato: lo si scarta, o resterebbe per il prossimo tab con lo stesso id.
    let discard_staged = |error: String| {
        crate::chat::discard_staged_launch(app, &request.tab_id);
        error
    };
    let ws = app
        .state::<WorkspaceStore>()
        .find(&request.workspace_id)
        .ok_or_else(|| discard_staged("workspace non trovato".to_string()))?;
    let target = ws.target().map_err(discard_staged)?;
    let reservation = Reservation::new(registry, &request.tab_id, &request.workspace_id).map_err(|e| {
        // Con un tab gia' aperto la richiesta e' di chi lo sta aprendo: non si tocca.
        if e == ReserveError::DuplicateTab {
            e.to_string()
        } else {
            discard_staged(e.to_string())
        }
    })?;

    let dir = start_dir(request.cwd.as_deref(), &ws.path);
    check_start_dir(&target, &dir).map_err(discard_staged)?;
    // Il segreto si emette solo a prenotazione riuscita: se un passo seguente
    // fallisce, il drop della credenziale lo revoca.
    let credential =
        app.state::<crate::automation::AutomationState>().issue_credential(&request.tab_id).map_err(discard_staged)?;
    // Solo il backend prepara queste variabili (per un tab che ha creato lui):
    // la richiesta del frontend non le porta e non le influenza.
    let mut staged = app.state::<PtyState>().staged_env.take(&request.tab_id);
    // L'agente del tab puo' preparare un processo di supporto (con l'ambiente di
    // questo terminale) e chiedere variabili per la shell: la chat lo usa.
    let session_id = reservation.id();
    let support = crate::chat::prepare_launch(app, &request.tab_id, session_id, || LaunchContext {
        tab_id: request.tab_id.clone(),
        target: target.clone(),
        dir: dir.clone(),
        env: env_vars(&request.tab_id, credential.secret(), crate::ipc::listening_port(), target.kind(), None, &staged),
    });
    staged.extend(support);
    let cmd = session_command(&target, &dir, ws.shell.as_deref(), &request.tab_id, credential.secret(), &staged);
    let opened = open_pty(cmd, pty_size(request.cols, request.rows))
        .inspect_err(|_| crate::chat::release_launch(app, &request.tab_id, session_id))?;

    reservation
        .commit(PtySession {
            master: Arc::new(Mutex::new(opened.master)),
            resize_seq: Arc::new(AtomicU64::new(0)),
            writer: spawn_writer(opened.writer),
            child: Mutex::new(opened.child),
            dir,
        })
        .inspect_err(|_| crate::chat::release_launch(app, &request.tab_id, session_id))?;

    let registry = registry.clone();
    let app = app.clone();
    let tab_id = request.tab_id.clone();
    // La credenziale vive quanto il flusso della shell: la revoca avviene alla
    // fine dell'output (shell uscita o `pty_close`), dopo `reap`. Finche' la
    // shell e' viva, i suoi figli possono autenticarsi con quel segreto.
    spawn_reader(opened.reader, on_event, move || {
        reap(&registry, session_id);
        // La chat di un tab non sopravvive al suo terminale, a meno che il tab non sia gia'
        // stato riaperto: `pty_close` toglie la sessione prima che questo flusso finisca, e
        // la chiusura del vecchio terminale non deve toccare la chat e il server del nuovo.
        let reopened = registry.lock().unwrap().session_of_tab(&tab_id).is_some_and(|id| id != session_id);
        crate::chat::close_tab(&app, &tab_id, session_id, reopened);
        drop(credential);
    });
    Ok(session_id)
}

/// Fine del flusso della shell: toglie la sessione dalla tabella (se non l'ha
/// gia' fatto `pty_close`) e ne attende il processo.
fn reap(registry: &SharedRegistry, session_id: u32) {
    let session = registry.lock().unwrap().take_session(session_id);
    if let Some(session) = session {
        let _ = session.child.lock().unwrap().wait();
    }
}

/// Id del workspace in cui e' aperto il tab `tab_id` (None se non ha un pty vivo).
pub fn workspace_of_tab(app: &AppHandle, tab_id: &str) -> Option<String> {
    let state = app.state::<PtyState>();
    let registry = state.registry.lock().unwrap();
    registry.workspace_of_tab(tab_id).map(str::to_string)
}

/// Workspace e cartella di partenza del tab `tab_id` (None se non ha un pty vivo).
pub fn place_of_tab(app: &AppHandle, tab_id: &str) -> Option<TabPlace> {
    app.state::<PtyState>().registry.lock().unwrap().place_of_tab(tab_id)
}

/// Scrive `data` nel terminale del tab `tab_id` come se l'utente lo digitasse. Il lock
/// della tabella si tiene solo per clonare la coda di scrittura: l'I/O lo fa il thread
/// di scrittura della sessione, quindi nessun lock resta in mano mentre si scrive.
pub fn write_to_tab(app: &AppHandle, tab_id: &str, data: &[u8]) -> Result<(), String> {
    let writer = {
        let state = app.state::<PtyState>();
        let registry = state.registry.lock().unwrap();
        registry.writer_of_tab(tab_id)
    };
    writer
        .ok_or_else(|| "sessione non trovata".to_string())?
        .send(data.to_vec())
        .map_err(|_| "sessione chiusa".to_string())
}

/// Prepara le variabili d'ambiente del PTY del tab `tab_id`, che il frontend
/// aprira' a breve: `pty_spawn` le applica una volta sola. Si chiama prima di
/// annunciare il tab al frontend.
pub fn stage_env(app: &AppHandle, tab_id: &str, vars: Vec<(String, String)>) {
    app.state::<PtyState>().staged_env.stage(tab_id, vars);
}

/// Scarta le variabili preparate per il tab, se non sono state usate.
pub fn discard_staged_env(app: &AppHandle, tab_id: &str) {
    app.state::<PtyState>().staged_env.discard(tab_id);
}

/// Chiude tutti i terminali all'uscita dell'app, con un'attesa massima breve.
pub fn close_all_on_exit(app: &AppHandle) {
    exit::close_all(&app.state::<PtyState>().registry, exit::EXIT_CLOSE_TIMEOUT);
}

/// Async: gira sul runtime e non sul main thread. Accoda i byte (O(1)) e
/// delega altrove la notifica all'automazione, che prende i suoi lock.
#[tauri::command]
pub async fn pty_write(app: AppHandle, pty: State<'_, PtyState>, session_id: u32, data: String) -> Result<(), String> {
    let (writer, tab_id) =
        pty.registry.lock().unwrap().writer(session_id).ok_or_else(|| "sessione non trovata".to_string())?;
    crate::chat::on_terminal_input(&app, &tab_id);
    // Invio nel terminale di un worker che aspettava l'utente: ha risposto.
    if data.contains('\r') {
        tauri::async_runtime::spawn_blocking(move || crate::automation::user_input(&app, &tab_id));
    }
    writer.send(data.into_bytes()).map_err(|_| "sessione chiusa".to_string())
}

#[tauri::command]
pub async fn pty_resize(pty: State<'_, PtyState>, session_id: u32, cols: u16, rows: u16) -> Result<(), String> {
    // Il lock della mappa e' rilasciato prima del resize (puo' essere lento).
    let (master, seq) = pty
        .registry
        .lock()
        .unwrap()
        .session(session_id)
        .map(|sess| (sess.master.clone(), sess.resize_seq.clone()))
        .ok_or_else(|| "sessione non trovata".to_string())?;
    let mine = seq.fetch_add(1, Ordering::SeqCst) + 1;
    crate::blocking(move || {
        let master = master.lock().unwrap();
        // Superato da un resize piu' recente: lo applichera' quello.
        if seq.load(Ordering::SeqCst) != mine {
            return Ok(());
        }
        master.resize(pty_size(cols, rows)).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn pty_close(pty: State<'_, PtyState>, session_id: u32) -> Result<(), String> {
    let session = pty.registry.lock().unwrap().take_session(session_id);
    if let Some(session) = session {
        // kill e drop del master (ClosePseudoConsole) possono bloccarsi:
        // fuori dal main thread.
        crate::blocking(move || {
            session.shutdown();
            Ok(())
        })
        .await?;
    }
    Ok(())
}
