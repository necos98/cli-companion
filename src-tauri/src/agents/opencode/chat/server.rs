//! Il server `opencode serve` di un tab: un processo figlio dell'app, legato a
//! `127.0.0.1` su una porta libera e protetto da una password casuale che sta
//! solo nell'ambiente del suo processo e della shell del tab (mai in `argv`,
//! nei log o nel frontend). Il TUI nel terminale (`opencode --server`) e la
//! chat sono due client dello stesso server, quindi della stessa sessione.
//!
//! Il server nasce con l'ambiente del terminale (`CLI_COMPANION_*` comprese):
//! il plugin e le notifiche funzionano come in un TUI con `--standalone`.
//! Vive quanto il terminale: lo ferma `release_launch` (anche all'uscita dell'app).

use super::api::Api;
use super::http::Endpoint;
use crate::agents::LaunchContext;
use crate::platform::{drain_stderr, kill_tree, own_process_group, Target};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use std::collections::HashMap;
use std::net::{Ipv4Addr, TcpListener};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// La variabile con cui OpenCode legge la password del server (anche il TUI collegato).
pub(super) const PASSWORD_ENV: &str = "OPENCODE_SERVER_PASSWORD";
/// Byte casuali della password (256 bit).
const PASSWORD_BYTES: usize = 32;
const READY_POLL: Duration = Duration::from_millis(150);
/// Ultimi caratteri dello stderr del processo, per spiegare un avvio fallito.
const STDERR_KEEP: usize = 2000;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Il processo del server.
enum ProcessSlot {
    Running(Child),
    Stopped,
    /// Un server che non e' figlio dell'app (nei test).
    #[cfg(test)]
    External,
}

pub(super) struct TabServer {
    api: Api,
    process: Mutex<ProcessSlot>,
    stderr_tail: Arc<Mutex<String>>,
    ready: AtomicBool,
    /// La sessione condivisa da TUI e chat, una volta scelta.
    session: Mutex<Option<String>>,
    /// Si segnala quando `session` e' scelta o il server si ferma.
    session_changed: Condvar,
}

impl TabServer {
    /// Avvia il server con l'ambiente del terminale in `ctx`. Restituisce
    /// anche la password, da mettere nell'ambiente della shell. Non attende
    /// che il server sia pronto (`wait_ready`).
    pub fn start(ctx: &LaunchContext) -> Result<(Arc<Self>, String), String> {
        let port = free_port()?;
        let password = new_password()?;
        // Legato alla vita dell'app: se crasha o viene uccisa il server non resta orfano.
        let mut child = crate::platform::spawn_tied_to_app(serve_command(ctx, port, &password))
            .map_err(|e| format!("avvio del server non riuscito: {e}"))?;
        let stderr_tail = Arc::new(Mutex::new(String::new()));
        if let Some(stderr) = child.stderr.take() {
            drain_stderr(stderr, Arc::clone(&stderr_tail), STDERR_KEEP);
        }
        let server = Self {
            api: Api::new(Endpoint::new(port, &password)),
            process: Mutex::new(ProcessSlot::Running(child)),
            stderr_tail,
            ready: AtomicBool::new(false),
            session: Mutex::new(None),
            session_changed: Condvar::new(),
        };
        Ok((Arc::new(server), password))
    }

    /// Un server gia' in ascolto (non figlio dell'app): per i test.
    #[cfg(test)]
    pub fn external(endpoint: Endpoint) -> Arc<Self> {
        Arc::new(Self {
            api: Api::new(endpoint),
            process: Mutex::new(ProcessSlot::External),
            stderr_tail: Arc::default(),
            ready: AtomicBool::new(false),
            session: Mutex::new(None),
            session_changed: Condvar::new(),
        })
    }

    pub fn api(&self) -> &Api {
        &self.api
    }

    /// Indirizzo da dare al TUI.
    pub fn url(&self) -> String {
        self.api.url()
    }

    /// Aspetta che il server risponda; un processo uscito prima e' un errore.
    pub fn wait_ready(&self, timeout: Duration) -> Result<(), String> {
        if self.ready.load(Ordering::SeqCst) {
            return Ok(());
        }
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(reason) = self.exit_reason() {
                return Err(reason);
            }
            match self.api.ping() {
                Ok(()) => {
                    self.ready.store(true, Ordering::SeqCst);
                    return Ok(());
                }
                Err(e) if Instant::now() >= deadline => return Err(format!("il server non e' pronto: {e}")),
                Err(_) => std::thread::sleep(READY_POLL),
            }
        }
    }

    /// Perche' il processo non c'e' piu'; `None` se gira.
    pub fn exit_reason(&self) -> Option<String> {
        let mut process = lock(&self.process);
        match &mut *process {
            ProcessSlot::Running(child) => match child.try_wait() {
                Ok(Some(status)) => Some(format!("il server si e' fermato ({status}){}", self.stderr_hint())),
                _ => None,
            },
            ProcessSlot::Stopped => Some("il server e' stato fermato".to_string()),
            #[cfg(test)]
            ProcessSlot::External => None,
        }
    }

    fn stderr_hint(&self) -> String {
        let tail = lock(&self.stderr_tail);
        let tail = tail.trim();
        if tail.is_empty() {
            String::new()
        } else {
            format!(": {tail}")
        }
    }

    /// La sessione condivisa: quella chiesta (la ripresa di un tab), altrimenti
    /// quella gia' scelta, altrimenti una nuova. Un id chiesto non si verifica:
    /// se il server non lo conosce lo crea il TUI, come con un TUI normale.
    ///
    /// La sessione nuova si crea senza tenere il lock (la richiesta puo' durare
    /// fino al timeout e `stop` non deve restare bloccato). Se nel frattempo
    /// un altro l'ha scelta vince la scelta gia' fatta, cosi' TUI e chat non
    /// finiscono su sessioni diverse; quella creata di troppo resta vuota nel server.
    pub fn resolve_session(&self, requested: Option<&str>) -> Result<String, String> {
        {
            let mut session = lock(&self.session);
            if let Some(id) = requested {
                *session = Some(id.to_string());
            }
            if let Some(id) = session.as_ref() {
                self.session_changed.notify_all();
                return Ok(id.clone());
            }
        }
        let created = self.api.create_session()?;
        let mut session = lock(&self.session);
        let id = session.get_or_insert(created).clone();
        self.session_changed.notify_all();
        Ok(id)
    }

    /// La sessione scelta dalla riga di avvio, attendendola fino a `timeout`:
    /// la chat puo' aprirsi prima che il terminale scriva la riga e non deve
    /// scegliere lei la sessione (la ripresa di un tab ne indica una). `None`
    /// se il tempo scade o il server si ferma.
    pub fn wait_for_session(&self, timeout: Duration) -> Option<String> {
        let deadline = Instant::now() + timeout;
        let mut session = lock(&self.session);
        loop {
            if session.is_some() {
                return session.clone();
            }
            if self.exit_reason().is_some() {
                return None;
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            let (guard, _) = self.session_changed.wait_timeout(session, left).unwrap_or_else(|e| e.into_inner());
            session = guard;
        }
    }

    /// Ferma il server con tutto il suo albero di processi (idempotente).
    pub fn stop(&self) {
        let slot = std::mem::replace(&mut *lock(&self.process), ProcessSlot::Stopped);
        if let ProcessSlot::Running(child) = slot {
            kill_tree(child);
        }
        // Chi attende la sessione deve accorgersi che il server non c'e' piu'.
        let _session = lock(&self.session);
        self.session_changed.notify_all();
    }
}

impl Drop for TabServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Il comando del server: legato a `127.0.0.1` sulla porta data, con
/// l'ambiente del terminale e la password solo nell'ambiente (mai in `argv`).
pub(super) fn serve_command(ctx: &LaunchContext, port: u16, password: &str) -> Command {
    let mut command = Target::Windows.command(super::super::PROGRAM);
    command
        .args(["serve", "--hostname", "127.0.0.1", "--port", &port.to_string()])
        .current_dir(&ctx.dir)
        .envs(ctx.env.iter().map(|(name, value)| (name, value)))
        .env(PASSWORD_ENV, password)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // Un gruppo di processi a parte: lo si ferma per intero.
    own_process_group(&mut command);
    command
}

/// Una porta libera su `127.0.0.1`. Fra qui e l'avvio del server un altro
/// processo potrebbe prenderla: il server allora non parte e `wait_ready` lo riporta.
fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| format!("nessuna porta libera: {e}"))?;
    listener.local_addr().map(|addr| addr.port()).map_err(|e| format!("nessuna porta libera: {e}"))
}

fn new_password() -> Result<String, String> {
    let mut bytes = [0u8; PASSWORD_BYTES];
    getrandom::fill(&mut bytes).map_err(|e| format!("generatore casuale non disponibile: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Cio' che si sa del server di un tab.
#[derive(Clone)]
pub(super) enum Slot {
    Ready(Arc<TabServer>),
    /// Il server non c'e' e perche' (messaggio per l'utente).
    Failed(String),
}

type Registry = Mutex<HashMap<String, Slot>>;

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn slot_of(tab_id: &str) -> Option<Slot> {
    lock(registry()).get(tab_id).cloned()
}

/// Ricorda il server del tab; quello che sostituisce, se c'e', si ferma.
pub(super) fn register(tab_id: &str, slot: Slot) {
    let replaced = lock(registry()).insert(tab_id.to_string(), slot);
    if let Some(Slot::Ready(server)) = replaced {
        server.stop();
    }
}

/// Il server del tab non e' utilizzabile: si ferma e resta il motivo.
pub(super) fn fail(tab_id: &str, reason: &str) {
    register(tab_id, Slot::Failed(reason.to_string()));
}

/// Il terminale e' finito: il server si ferma e il tab si dimentica.
pub(super) fn remove(tab_id: &str) {
    let removed = lock(registry()).remove(tab_id);
    if let Some(Slot::Ready(server)) = removed {
        server.stop();
    }
}
