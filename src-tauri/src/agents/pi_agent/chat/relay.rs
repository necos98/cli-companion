//! Il processo ponte (`cli-companion --chat-bridge pi-agent`), lanciato
//! dall'estensione dentro il TUI di Pi: stdin porta gli eventi della sessione,
//! stdout i comandi della chat. Apre una porta su 127.0.0.1, si annuncia
//! all'app con il segreto del tab finche' nessuno e' collegato e accetta una
//! sola connessione alla volta, quella che conosce la chiave (vedi `protocol`).
//! Esce quando l'estensione chiude lo stdin (Pi finito o sessione cambiata).

use super::protocol::{
    checked_command, key_of, new_key, same_key, LinkFrame, ATTACH, AUTH_LINE_MAX, COMMAND_LINE_MAX, DETACH,
    EVENT_LINE_MAX, HANDSHAKE_TIMEOUT, HELLO_INTERVAL, WRITE_TIMEOUT,
};
use crate::agents::ChatUplink;
use crate::platform::{read_line, Line};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Connessioni servite insieme (la buona piu' qualche tentativo): oltre, si chiudono subito.
const MAX_CONNECTIONS: usize = 4;
/// Passo dell'attesa fra un `hello` e l'altro: la fine dello stdin si nota entro questo tempo.
const TICK: Duration = Duration::from_millis(50);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Lettura dal socket con una scadenza complessiva, non per singola `read`: un
/// client che gocciola un byte alla volta non puo' tenere occupato il posto di una
/// connessione oltre `HANDSHAKE_TIMEOUT`. Finito l'handshake la scadenza si toglie.
pub(super) struct DeadlineRead {
    stream: TcpStream,
    deadline: Option<Instant>,
}

impl DeadlineRead {
    pub fn new(stream: TcpStream, within: Duration) -> Self {
        Self { stream, deadline: Some(Instant::now() + within) }
    }

    /// L'handshake e' finito: da qui le letture non hanno piu' scadenza.
    fn finish_handshake(&mut self) -> io::Result<()> {
        self.deadline = None;
        self.stream.set_read_timeout(None)
    }
}

impl Read for DeadlineRead {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(deadline) = self.deadline {
            let left = deadline
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
                .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "handshake scaduto"))?;
            self.stream.set_read_timeout(Some(left))?;
        }
        self.stream.read(buf)
    }
}

/// L'app collegata.
struct Client {
    id: u64,
    stream: TcpStream,
}

struct Relay {
    key: String,
    /// Verso l'estensione (stdout).
    output: Mutex<Box<dyn Write + Send>>,
    client: Mutex<Option<Client>>,
    ids: AtomicU64,
    connections: AtomicUsize,
    closed: AtomicBool,
}

/// Libera il posto di una connessione al drop.
struct Slot<'a>(&'a AtomicUsize);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Relay {
    fn attached(&self) -> bool {
        lock(&self.client).is_some()
    }

    /// Una riga all'estensione. Un errore vuol dire che l'estensione non c'e'
    /// piu': lo stdin finira' a breve e con lui il ponte.
    fn tell_extension(&self, line: &str) {
        let mut out = lock(&self.output);
        let _ = out.write_all(line.as_bytes()).and_then(|_| out.write_all(b"\n")).and_then(|_| out.flush());
    }

    /// Un evento dell'estensione all'app collegata (se c'e'). Se l'app non lo
    /// riceve, la connessione si chiude e l'estensione smette di mandare.
    fn forward(&self, line: &str) {
        let failed = {
            let mut client = lock(&self.client);
            let Some(current) = client.as_ref() else { return };
            let mut stream = &current.stream;
            let sent = stream.write_all(line.as_bytes()).and_then(|_| stream.write_all(b"\n"));
            if sent.is_ok() {
                return;
            }
            client.take()
        };
        if let Some(old) = failed {
            let _ = old.stream.shutdown(Shutdown::Both);
            self.tell_extension(DETACH);
        }
    }

    /// La nuova connessione sostituisce la vecchia; l'estensione rimanda la storia.
    fn attach(&self, stream: TcpStream) -> u64 {
        let id = self.ids.fetch_add(1, Ordering::SeqCst);
        let old = lock(&self.client).replace(Client { id, stream });
        if let Some(old) = old {
            let _ = old.stream.shutdown(Shutdown::Both);
        }
        self.tell_extension(ATTACH);
        id
    }

    /// La connessione `id` e' finita: se era quella attuale, l'estensione smette di mandare.
    fn detach(&self, id: u64) {
        let gone = {
            let mut client = lock(&self.client);
            if client.as_ref().is_none_or(|c| c.id != id) {
                return;
            }
            client.take()
        };
        if let Some(gone) = gone {
            let _ = gone.stream.shutdown(Shutdown::Both);
            self.tell_extension(DETACH);
        }
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        if let Some(client) = lock(&self.client).take() {
            let _ = client.stream.shutdown(Shutdown::Both);
        }
    }

    /// Serve una connessione: la prima riga deve portare la chiave, poi i comandi.
    fn serve_client(&self, stream: TcpStream) -> Option<()> {
        let mut reader = BufReader::new(DeadlineRead::new(stream.try_clone().ok()?, HANDSHAKE_TIMEOUT));
        let Line::Text(first) = read_line(&mut reader, AUTH_LINE_MAX).ok()?? else { return None };
        if !key_of(&first).is_some_and(|key| same_key(&key, &self.key)) {
            return None;
        }
        reader.get_mut().finish_handshake().ok()?;
        stream.set_write_timeout(Some(WRITE_TIMEOUT)).ok()?;
        let id = self.attach(stream);
        loop {
            match read_line(&mut reader, COMMAND_LINE_MAX) {
                Ok(Some(Line::Text(line))) => {
                    if let Some(command) = checked_command(&line) {
                        self.tell_extension(&command);
                    }
                }
                Ok(Some(Line::TooLong)) => {}
                Ok(None) | Err(_) => break,
            }
        }
        self.detach(id);
        Some(())
    }
}

fn accept_loop(listener: TcpListener, relay: Arc<Relay>) {
    for stream in listener.incoming() {
        if relay.closed.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else {
            std::thread::sleep(TICK);
            continue;
        };
        if relay.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            relay.connections.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let worker = Arc::clone(&relay);
        let spawned = std::thread::Builder::new().name("chat-relay-conn".to_string()).spawn(move || {
            let _slot = Slot(&worker.connections);
            worker.serve_client(stream);
        });
        if spawned.is_err() {
            // Nessun thread liberera' il posto preso: lo si libera qui.
            relay.connections.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Gli eventi dell'estensione, riga per riga, all'app collegata.
fn pump_events(mut input: impl BufRead, relay: &Relay) {
    loop {
        match read_line(&mut input, EVENT_LINE_MAX) {
            Ok(Some(Line::Text(line))) if !line.trim().is_empty() => relay.forward(&line),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => return,
        }
    }
}

/// Il ponte con ingresso e uscita espliciti: ritorna alla fine di `input`.
pub(super) fn serve(
    uplink: &dyn ChatUplink,
    input: impl BufRead + Send + 'static,
    output: Box<dyn Write + Send>,
    interval: Duration,
) -> Result<(), String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| format!("porta locale non aperta: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let key = new_key()?;
    let hello = serde_json::to_value(LinkFrame::Hello { port, key: key.clone() }).map_err(|e| e.to_string())?;
    let relay = Arc::new(Relay {
        key,
        output: Mutex::new(output),
        client: Mutex::new(None),
        ids: AtomicU64::new(1),
        connections: AtomicUsize::new(0),
        closed: AtomicBool::new(false),
    });
    {
        let relay = Arc::clone(&relay);
        std::thread::Builder::new()
            .name("chat-relay-accept".to_string())
            .spawn(move || accept_loop(listener, relay))
            .map_err(|e| e.to_string())?;
    }
    let done = Arc::new(AtomicBool::new(false));
    {
        let (relay, done) = (Arc::clone(&relay), Arc::clone(&done));
        std::thread::Builder::new()
            .name("chat-relay-events".to_string())
            .spawn(move || {
                pump_events(input, &relay);
                done.store(true, Ordering::SeqCst);
            })
            .map_err(|e| e.to_string())?;
    }
    let mut next_hello = Instant::now();
    while !done.load(Ordering::SeqCst) {
        if Instant::now() >= next_hello {
            if !relay.attached() {
                // App non raggiungibile (chiusa o in riavvio): si riprova al prossimo giro.
                let _ = uplink.send(hello.clone());
            }
            next_hello = Instant::now() + interval;
        }
        std::thread::sleep(TICK);
    }
    relay.close();
    // Sblocca l'accept: il thread vede `closed` ed esce.
    let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), HANDSHAKE_TIMEOUT);
    Ok(())
}

/// Il ponte sui flussi del processo.
pub(super) fn run(uplink: &dyn ChatUplink) -> Result<(), String> {
    serve(uplink, BufReader::new(std::io::stdin()), Box::new(std::io::stdout()), HELLO_INTERVAL)
}
