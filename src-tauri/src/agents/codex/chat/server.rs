//! Il server `codex app-server` di un tab: un processo figlio dell'app, legato
//! a `127.0.0.1` su una porta libera e protetto da un token casuale. Il token
//! sta solo nella memoria dell'app e nell'ambiente della shell del tab (per il
//! TUI, `--remote-auth-token-env`): sulla riga di comando del server c'e' solo
//! il suo digest SHA-256 (`--ws-token-sha256`), da cui il token non si ricava,
//! e non scende mai su disco. Il TUI nel terminale (`codex --remote`) e la chat
//! sono due client dello stesso server, quindi della stessa sessione.
//!
//! Il server nasce con l'ambiente del terminale (`CLI_COMPANION_*` comprese):
//! il server MCP e gli hook, che gli si danno con `-c` (`overrides`),
//! funzionano come in un TUI con il profilo. Vive quanto il terminale: lo
//! ferma `release_launch` (anche all'uscita dell'app).
//!
//! L'avvio e' in un thread a parte: `prepare_launch` non puo' aspettare (la
//! sonda degli hook costa un secondo, la prima volta) e il terminale non
//! puo' aprirsi dopo. `wait_ready` attende il thread e il server.

use super::overrides::{base_overrides, trust_override};
use super::trust::trusted_hooks;
use super::version;
use super::ws::Endpoint;
use crate::agents::LaunchContext;
use crate::platform::{drain_stderr, forward_slashes, kill_tree, own_process_group, Target};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// La variabile con cui il TUI legge il token del server (`--remote-auth-token-env`).
pub(super) const TOKEN_ENV: &str = "CODEX_CLI_COMPANION_TOKEN";
/// Byte casuali del token (256 bit).
const TOKEN_BYTES: usize = 32;
const READY_POLL: Duration = Duration::from_millis(150);
const PING_TIMEOUT: Duration = Duration::from_secs(2);
/// Ultimi caratteri dello stderr del processo, per spiegare un avvio fallito.
const STDERR_KEEP: usize = 2000;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Il processo del server.
enum ProcessSlot {
    /// Il thread di avvio sta preparando gli override e lanciando il processo.
    Starting,
    Running(Child),
    /// Non e' partito, e perche'.
    Failed(String),
    Stopped,
    /// Un server che non e' figlio dell'app (nei test).
    #[cfg(test)]
    External,
}

pub(super) struct TabServer {
    endpoint: Endpoint,
    process: Mutex<ProcessSlot>,
    stderr_tail: Arc<Mutex<String>>,
    ready: AtomicBool,
    /// Il thread che la riga di avvio ha chiesto (una ripresa), se l'ha chiesto.
    requested_thread: Mutex<Option<String>>,
}

impl TabServer {
    /// Prepara il server con l'ambiente del terminale in `ctx` e ne avvia il
    /// lancio in un thread. Restituisce anche il token, da mettere nell'ambiente
    /// della shell. Non attende che il server sia pronto (`wait_ready`).
    pub fn start(ctx: &LaunchContext) -> Result<(Arc<Self>, String), String> {
        let port = free_port()?;
        let token = new_token()?;
        let server = Arc::new(Self::new(Endpoint::new(port, &token), ProcessSlot::Starting));
        let starter = Arc::clone(&server);
        let ctx = ctx.clone();
        let digest = token_digest(&token);
        std::thread::spawn(move || starter.launch(&ctx, &digest));
        Ok((server, token))
    }

    fn new(endpoint: Endpoint, process: ProcessSlot) -> Self {
        Self {
            endpoint,
            process: Mutex::new(process),
            stderr_tail: Arc::default(),
            ready: AtomicBool::new(false),
            requested_thread: Mutex::new(None),
        }
    }

    /// Un server gia' in ascolto (non figlio dell'app): per i test.
    #[cfg(test)]
    pub fn external(endpoint: Endpoint) -> Arc<Self> {
        Arc::new(Self::new(endpoint, ProcessSlot::External))
    }

    /// Un server esterno che ancora "sta partendo" (come un lancio lento): per i test.
    #[cfg(test)]
    pub fn starting(endpoint: Endpoint) -> Arc<Self> {
        Arc::new(Self::new(endpoint, ProcessSlot::Starting))
    }

    /// Il server che "stava partendo" e' pronto a ricevere (nei test).
    #[cfg(test)]
    pub fn finish_starting(&self) {
        *lock(&self.process) = ProcessSlot::External;
    }

    /// Cio' che il server ha scritto su stderr (nei test).
    #[cfg(test)]
    pub fn set_stderr_tail(&self, text: &str) {
        *lock(&self.stderr_tail) = text.to_string();
    }

    /// Versione, override e processo. Gira nel thread di avvio.
    fn launch(&self, ctx: &LaunchContext, token_digest: &str) {
        let spawned = self.spawn(ctx, token_digest);
        let mut slot = lock(&self.process);
        if matches!(*slot, ProcessSlot::Stopped) {
            // Il terminale e' finito mentre il server partiva.
            if let Ok(child) = spawned {
                kill_tree(child);
            }
            return;
        }
        *slot = match spawned {
            Ok(child) => ProcessSlot::Running(child),
            Err(reason) => ProcessSlot::Failed(reason),
        };
    }

    fn spawn(&self, ctx: &LaunchContext, token_digest: &str) -> Result<Child, String> {
        version::check()?;
        let overrides = server_overrides(&ctx.dir)?;
        // Legato alla vita dell'app: se crasha o viene uccisa il server non resta orfano.
        let mut child =
            crate::platform::spawn_tied_to_app(serve_command(ctx, self.endpoint.port(), token_digest, &overrides))
                .map_err(|e| format!("avvio del server non riuscito: {e}"))?;
        if let Some(stderr) = child.stderr.take() {
            drain_stderr(stderr, Arc::clone(&self.stderr_tail), STDERR_KEEP);
        }
        Ok(child)
    }

    /// Dove e come parlare col server (con il token).
    pub fn endpoint(&self) -> Endpoint {
        self.endpoint.clone()
    }

    /// Indirizzo da dare al TUI.
    pub fn url(&self) -> String {
        self.endpoint.url()
    }

    /// Il thread che la riga di avvio ha chiesto (la ripresa di un tab).
    pub fn set_requested_thread(&self, thread: Option<String>) {
        *lock(&self.requested_thread) = thread;
    }

    pub fn requested_thread(&self) -> Option<String> {
        lock(&self.requested_thread).clone()
    }

    /// Il server ha risposto almeno una volta.
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    /// Aspetta che il server risponda; un processo che non parte o esce prima e' un errore.
    pub fn wait_ready(&self, timeout: Duration) -> Result<(), String> {
        if self.is_ready() {
            return Ok(());
        }
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(reason) = self.exit_reason() {
                return Err(reason);
            }
            if self.is_running() {
                match ping(self.endpoint.port()) {
                    Ok(()) => {
                        self.ready.store(true, Ordering::SeqCst);
                        return Ok(());
                    }
                    Err(e) if Instant::now() >= deadline => return Err(format!("il server non e' pronto: {e}")),
                    Err(_) => {}
                }
            } else if Instant::now() >= deadline {
                return Err("il server non e' partito in tempo".to_string());
            }
            std::thread::sleep(READY_POLL);
        }
    }

    /// Il processo esiste (nei test, il server esterno conta).
    fn is_running(&self) -> bool {
        match &*lock(&self.process) {
            ProcessSlot::Running(_) => true,
            #[cfg(test)]
            ProcessSlot::External => true,
            _ => false,
        }
    }

    /// Perche' il processo non c'e' piu' o non e' partito; `None` se gira o sta partendo.
    pub fn exit_reason(&self) -> Option<String> {
        let mut process = lock(&self.process);
        match &mut *process {
            ProcessSlot::Running(child) => match child.try_wait() {
                Ok(Some(status)) => Some(format!("il server si e' fermato ({status}){}", self.stderr_hint())),
                _ => None,
            },
            ProcessSlot::Failed(reason) => Some(reason.clone()),
            ProcessSlot::Stopped => Some("il server e' stato fermato".to_string()),
            ProcessSlot::Starting => None,
            #[cfg(test)]
            ProcessSlot::External => None,
        }
    }

    /// `reason` con in coda cio' che il server ha scritto su stderr (se serve a
    /// spiegare e non c'e' gia'): un server che non risponde di solito dice perche'.
    pub fn explain(&self, reason: String) -> String {
        let hint = self.stderr_hint();
        let tail = hint.trim_start_matches(": ");
        if tail.is_empty() || reason.contains(tail) {
            reason
        } else {
            format!("{reason}{hint}")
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

    /// Ferma il server con tutto il suo albero di processi (idempotente).
    pub fn stop(&self) {
        let slot = std::mem::replace(&mut *lock(&self.process), ProcessSlot::Stopped);
        if let ProcessSlot::Running(child) = slot {
            kill_tree(child);
        }
    }
}

impl Drop for TabServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Gli override `-c` del server: server MCP e hook di cli-companion, con
/// l'approvazione degli hook (sonda). `dir` e' la cartella del terminale.
fn server_overrides(dir: &str) -> Result<Vec<String>, String> {
    let exe = std::env::current_exe().map_err(|e| format!("percorso dell'app non trovato: {e}"))?;
    let exe = forward_slashes(&exe.to_string_lossy());
    let mut overrides = base_overrides(&exe)?;
    let trusted = trusted_hooks(dir, &overrides, version::detected().as_deref())?;
    overrides.extend(trust_override(&trusted));
    Ok(overrides)
}

/// Il comando del server: legato a `127.0.0.1` sulla porta data, con
/// l'ambiente del terminale. Sulla riga c'e' solo il digest del token.
pub(super) fn serve_command(ctx: &LaunchContext, port: u16, token_digest: &str, overrides: &[String]) -> Command {
    let mut command = Target::Windows.command(super::super::ID);
    command.args([
        "app-server",
        "--listen",
        &format!("ws://127.0.0.1:{port}"),
        "--ws-auth",
        "capability-token",
        "--ws-token-sha256",
        token_digest,
    ]);
    for value in overrides {
        command.arg("-c").arg(value);
    }
    command
        .current_dir(&ctx.dir)
        .envs(ctx.env.iter().map(|(name, value)| (name, value)))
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

fn new_token() -> Result<String, String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|e| format!("generatore casuale non disponibile: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Il digest SHA-256 del token in esadecimale (`--ws-token-sha256`).
pub(super) fn token_digest(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Il server risponde su `/readyz` (senza token: dice solo se e' pronto).
fn ping(port: u16) -> Result<(), String> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, PING_TIMEOUT).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(PING_TIMEOUT)).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(PING_TIMEOUT)).map_err(|e| e.to_string())?;
    stream
        .write_all(format!("GET /readyz HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let mut head = [0u8; 16];
    let read = stream.read(&mut head).map_err(|e| e.to_string())?;
    if head[..read].starts_with(b"HTTP/1.1 200") {
        Ok(())
    } else {
        Err("il server non e' ancora pronto".to_string())
    }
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

/// I server dei tab in vita (per leggere il catalogo dei modelli da uno qualunque).
pub(super) fn servers() -> Vec<Arc<TabServer>> {
    lock(registry())
        .values()
        .filter_map(|slot| match slot {
            Slot::Ready(server) => Some(Arc::clone(server)),
            Slot::Failed(_) => None,
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::super::tests::fake_server::FakeCodex;
    use super::*;

    fn ctx(tab: &str) -> LaunchContext {
        LaunchContext {
            tab_id: tab.to_string(),
            target: Target::Windows,
            dir: "C:/work/proj".to_string(),
            env: vec![("CLI_COMPANION_SESSION".to_string(), "tab-1".to_string())],
        }
    }

    fn arguments(command: &Command) -> Vec<String> {
        command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn the_command_line_carries_the_digest_of_the_token_never_the_token() {
        let token = new_token().expect("token");
        let digest = token_digest(&token);
        let overrides = ["mcp_servers.x = { command = 'a' }".to_string(), "hooks.Stop = []".to_string()];
        let command = serve_command(&ctx("tab-1"), 4321, &digest, &overrides);
        let args = arguments(&command);
        let at = args.iter().position(|arg| arg == "app-server").expect("sottocomando");
        assert_eq!(
            args[at + 1..at + 7],
            ["--listen", "ws://127.0.0.1:4321", "--ws-auth", "capability-token", "--ws-token-sha256", digest.as_str()]
        );
        // Gli override seguono, ognuno dopo il suo `-c`.
        assert_eq!(args[at + 7..], ["-c", overrides[0].as_str(), "-c", overrides[1].as_str()]);
        assert!(args.iter().all(|arg| !arg.contains(&token)), "il token e' sulla riga di comando");
        assert!(!args.iter().any(|arg| arg.contains("0.0.0.0")));
        let envs: Vec<(String, Option<String>)> = command
            .get_envs()
            .map(|(name, value)| (name.to_string_lossy().into_owned(), value.map(|v| v.to_string_lossy().into_owned())))
            .collect();
        assert!(envs.contains(&("CLI_COMPANION_SESSION".to_string(), Some("tab-1".to_string()))));
        assert_eq!(
            command.get_current_dir().map(|dir| dir.to_string_lossy().into_owned()).as_deref(),
            Some("C:/work/proj")
        );
    }

    #[test]
    fn the_digest_is_the_sha256_of_the_token_in_hex() {
        assert_eq!(token_digest("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn tokens_are_long_random_and_url_safe() {
        let (first, second) = (new_token().expect("token"), new_token().expect("token"));
        assert_eq!(first.len(), 43, "256 bit in base64 senza imbottitura");
        assert_ne!(first, second);
        assert!(first.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }

    #[test]
    fn a_free_port_can_be_bound_right_after() {
        let port = free_port().expect("porta");
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
    }

    #[test]
    fn an_external_server_is_ready_when_readyz_answers() {
        let fake = FakeCodex::start("tok", |_, _| {});
        let server = TabServer::external(fake.endpoint());
        assert!(!server.is_ready() && server.exit_reason().is_none());
        assert_eq!(server.wait_ready(Duration::from_secs(5)), Ok(()));
        assert!(server.is_ready());
        assert_eq!(server.url(), format!("ws://127.0.0.1:{}", fake.port));
    }

    #[test]
    fn a_server_that_does_not_answer_is_not_ready_in_time() {
        let port = free_port().expect("porta");
        let server = TabServer::external(Endpoint::new(port, "tok"));
        let error = server.wait_ready(Duration::from_millis(200)).unwrap_err();
        assert!(error.contains("non e' pronto"), "{error}");
    }

    #[test]
    fn a_server_that_failed_or_was_stopped_says_so() {
        let failed = TabServer::new(Endpoint::new(1, "tok"), ProcessSlot::Failed("Codex non parte".to_string()));
        assert_eq!(failed.wait_ready(Duration::from_secs(1)), Err("Codex non parte".to_string()));
        let fake = FakeCodex::start("tok", |_, _| {});
        let server = TabServer::external(fake.endpoint());
        server.stop();
        server.stop();
        assert_eq!(server.exit_reason().as_deref(), Some("il server e' stato fermato"));
        assert!(server.wait_ready(Duration::from_secs(1)).is_err());
    }

    #[test]
    fn the_stderr_tail_explains_a_failure_once() {
        let server = TabServer::new(Endpoint::new(1, "tok"), ProcessSlot::Stopped);
        assert_eq!(server.explain("non risponde".to_string()), "non risponde");
        server.set_stderr_tail("error: porta occupata\n");
        assert_eq!(server.explain("non risponde".to_string()), "non risponde: error: porta occupata");
        // Se il motivo la contiene gia' (l'uscita del processo la riporta) non si ripete.
        let already = "il server si e' fermato: error: porta occupata".to_string();
        assert_eq!(server.explain(already.clone()), already);
    }

    #[test]
    fn a_starting_server_has_not_failed_yet() {
        let starting = TabServer::new(Endpoint::new(1, "tok"), ProcessSlot::Starting);
        assert_eq!(starting.exit_reason(), None);
        let error = starting.wait_ready(Duration::from_millis(100)).unwrap_err();
        assert!(error.contains("non e' partito in tempo"), "{error}");
    }

    #[test]
    fn the_requested_thread_is_remembered() {
        let server = TabServer::new(Endpoint::new(1, "tok"), ProcessSlot::Stopped);
        assert_eq!(server.requested_thread(), None);
        server.set_requested_thread(Some("019abc".to_string()));
        assert_eq!(server.requested_thread().as_deref(), Some("019abc"));
    }

    #[test]
    fn the_registry_remembers_stops_and_forgets_servers() {
        let fake = FakeCodex::start("tok", |_, _| {});
        let server = TabServer::external(fake.endpoint());
        register("server-registry", Slot::Ready(Arc::clone(&server)));
        assert!(matches!(slot_of("server-registry"), Some(Slot::Ready(_))));
        assert!(servers().iter().any(|known| Arc::ptr_eq(known, &server)));
        // Un server nuovo per lo stesso tab ferma quello vecchio.
        let replacement = TabServer::external(fake.endpoint());
        register("server-registry", Slot::Ready(Arc::clone(&replacement)));
        assert!(server.exit_reason().is_some());
        fail("server-registry", "non parte");
        assert!(matches!(slot_of("server-registry"), Some(Slot::Failed(reason)) if reason == "non parte"));
        assert!(replacement.exit_reason().is_some());
        remove("server-registry");
        assert!(slot_of("server-registry").is_none());
        remove("server-registry");
    }
}
