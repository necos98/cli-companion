//! Client HTTP/1.1 minimo verso il server locale del tab (`127.0.0.1`, solo
//! `std`): una richiesta per connessione (`Connection: close`) e un flusso per
//! gli eventi (SSE). Nel grafo delle dipendenze non c'e' un client HTTP e per
//! parlare con un server locale due funzioni bastano; il server e' di OpenCode
//! e risponde con `Content-Length` o `Transfer-Encoding: chunked`.
//!
//! La password del server vive solo in `Endpoint` (intestazione `Authorization`):
//! non compare in `Debug`, nei log ne' negli errori.

use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

/// Utente della Basic auth del server.
const USER: &str = "opencode";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// Attesa massima di un singolo byte della risposta di una richiesta (e della
/// scrittura della richiesta). Nei test e' breve, per provare i timeout.
const REQUEST_TIMEOUT: Duration = if cfg!(test) { Duration::from_millis(3000) } else { Duration::from_secs(30) };
/// Attesa dell'intestazione della risposta che apre il flusso di eventi.
const STREAM_HEAD_TIMEOUT: Duration = Duration::from_secs(10);
/// Granularita' con cui il flusso di eventi controlla la chiusura. Non e' un
/// timeout di inattivita': non risulta documentato che il server mandi
/// keep-alive (l'esperimento 7.1 di `docs/analisi/chat-unificata.md` non ne
/// registra), quindi dare per perso un flusso muto spezzerebbe le sessioni
/// ferme. Un server che muore chiude il socket (loopback) e lo si vede da `End`/errore.
const STREAM_POLL: Duration = Duration::from_secs(1);
/// Corpo massimo di una risposta. La storia di una sessione lunga e' grande e
/// l'API (sperimentale) non documenta una paginazione di `/message`: si alza il
/// tetto invece di troncare la storia. Oltre, la chat non e' disponibile e lo dice.
const MAX_BODY: usize = 64 * 1024 * 1024;
const MAX_HEAD: usize = 64 * 1024;

/// Dove e come parlare col server di un tab.
#[derive(Clone)]
pub(super) struct Endpoint {
    port: u16,
    /// Valore dell'intestazione `Authorization`: contiene la password.
    authorization: String,
}

impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Endpoint").field("port", &self.port).finish_non_exhaustive()
    }
}

impl Endpoint {
    pub fn new(port: u16, password: &str) -> Self {
        let credentials = STANDARD.encode(format!("{USER}:{password}"));
        Self { port, authorization: format!("Basic {credentials}") }
    }

    /// Indirizzo da dare al TUI (`--server`).
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn connect(&self, read_timeout: Duration) -> Result<TcpStream, HttpError> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).map_err(HttpError::unsent)?;
        stream.set_read_timeout(Some(read_timeout)).map_err(HttpError::unsent)?;
        stream.set_write_timeout(Some(REQUEST_TIMEOUT)).map_err(HttpError::unsent)?;
        // Un errore qui toglie solo l'ottimizzazione della latenza.
        let _ = stream.set_nodelay(true);
        Ok(stream)
    }

    fn head(&self, method: &str, path: &str, accept: &str, body_len: Option<usize>) -> String {
        let mut lines = vec![
            format!("{method} {path} HTTP/1.1"),
            format!("Host: 127.0.0.1:{}", self.port),
            format!("Authorization: {}", self.authorization),
            format!("Accept: {accept}"),
            "Connection: close".to_string(),
        ];
        if let Some(len) = body_len {
            lines.push("Content-Type: application/json".to_string());
            lines.push(format!("Content-Length: {len}"));
        }
        // La riga vuota finale: ogni riga termina con CRLF.
        lines.push(String::new());
        lines.push(String::new());
        lines.join("\r\n")
    }
}

/// Perche' una richiesta non e' andata a buon fine.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum HttpError {
    /// La richiesta e' stata scritta per intero ma il server non ha risposto
    /// entro il tempo (scaduta una lettura): potrebbe averla gia' eseguita.
    Timeout,
    Other(String),
}

impl HttpError {
    /// Un errore di lettura: lo scadere dell'attesa e' `Timeout` (la richiesta era partita).
    fn from_io(e: std::io::Error) -> Self {
        match e.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => Self::Timeout,
            _ => Self::Other(e.to_string()),
        }
    }

    /// Un errore di connessione o di scrittura: la richiesta non e' (del tutto)
    /// partita, quindi anche uno scadere dell'attesa e' un errore vero.
    pub(super) fn unsent(e: std::io::Error) -> Self {
        let reason = match e.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => "il server non accetta la richiesta".to_string(),
            _ => e.to_string(),
        };
        Self::Other(reason)
    }
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout => f.write_str("il server non risponde"),
            Self::Other(e) => f.write_str(e),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Una richiesta con un corpo JSON opzionale; la risposta si legge fino in fondo.
pub(super) fn request(
    endpoint: &Endpoint,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<Response, HttpError> {
    let mut stream = endpoint.connect(REQUEST_TIMEOUT)?;
    let head = endpoint.head(method, path, "application/json", body.map(str::len));
    stream.write_all(head.as_bytes()).map_err(HttpError::unsent)?;
    if let Some(body) = body {
        stream.write_all(body.as_bytes()).map_err(HttpError::unsent)?;
    }
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(e) => return Err(HttpError::from_io(e)),
        }
        if raw.len() > MAX_BODY + MAX_HEAD {
            return Err(HttpError::Other(format!(
                "risposta troppo grande (oltre {} MiB): usa il terminale",
                MAX_BODY / (1024 * 1024)
            )));
        }
        if response_complete(&raw) {
            break;
        }
    }
    parse_response(&raw).map_err(HttpError::Other)
}

/// Intestazione di una risposta HTTP, con cio' che serve a leggerne il corpo.
#[derive(Debug, PartialEq, Eq)]
struct Head {
    status: u16,
    chunked: bool,
    content_length: Option<usize>,
    /// Byte dell'intestazione compresa la riga vuota finale.
    len: usize,
}

/// L'intestazione in testa a `raw`; `None` finche' non e' arrivata per intero.
fn parse_head(raw: &[u8]) -> Result<Option<Head>, String> {
    let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if raw.len() > MAX_HEAD { Err("intestazione troppo lunga".to_string()) } else { Ok(None) };
    };
    let text = String::from_utf8_lossy(&raw[..end]);
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| "risposta HTTP non valida".to_string())?;
    let mut head = Head { status, chunked: false, content_length: None, len: end + 4 };
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "transfer-encoding" => head.chunked = value.to_ascii_lowercase().contains("chunked"),
            "content-length" => head.content_length = value.parse().ok(),
            _ => {}
        }
    }
    Ok(Some(head))
}

/// La risposta in `raw` e' arrivata per intero (senza attendere la chiusura
/// della connessione): serve con i server che ignorano `Connection: close`.
fn response_complete(raw: &[u8]) -> bool {
    let Ok(Some(head)) = parse_head(raw) else { return false };
    match head.content_length {
        // Una risposta 204 non ha corpo, e puo' non dirlo.
        None if head.status == 204 => true,
        Some(len) => raw.len() >= head.len + len,
        None => head.chunked && raw.ends_with(b"0\r\n\r\n"),
    }
}

/// La risposta letta fino alla chiusura della connessione. Una risposta
/// troncata (meno byte di `Content-Length`, blocchi non terminati) e' un errore:
/// darla per completa farebbe passare una storia a meta' per quella intera.
pub(super) fn parse_response(raw: &[u8]) -> Result<Response, String> {
    let head = parse_head(raw)?.ok_or_else(|| "risposta incompleta".to_string())?;
    let body = &raw[head.len..];
    let body = if head.chunked {
        let mut out = Vec::new();
        if !ChunkedDecoder::default().feed(body, &mut out)? {
            return Err(TRUNCATED.to_string());
        }
        out
    } else if let Some(len) = head.content_length {
        if body.len() < len {
            return Err(TRUNCATED.to_string());
        }
        body[..len].to_vec()
    } else {
        body.to_vec()
    };
    Ok(Response { status: head.status, body })
}

const TRUNCATED: &str = "risposta del server interrotta";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChunkState {
    /// Legge la riga con la dimensione del blocco.
    Size,
    Data,
    /// Il CRLF dopo i dati di un blocco.
    DataEnd,
    /// Dopo il blocco finale: le righe di coda fino alla riga vuota.
    Trailer,
    Done,
}

/// Decodifica `Transfer-Encoding: chunked` a flusso: i byte possono arrivare
/// divisi in qualunque punto.
#[derive(Debug)]
pub(super) struct ChunkedDecoder {
    state: ChunkState,
    line: Vec<u8>,
    remaining: usize,
}

impl Default for ChunkedDecoder {
    fn default() -> Self {
        Self { state: ChunkState::Size, line: Vec::new(), remaining: 0 }
    }
}

/// Lunghezza massima di una riga di dimensione o di coda.
const MAX_CHUNK_LINE: usize = 8192;

impl ChunkedDecoder {
    /// Aggiunge a `out` i dati contenuti in `input`; `true` quando il blocco
    /// finale e' stato letto per intero.
    pub fn feed(&mut self, input: &[u8], out: &mut Vec<u8>) -> Result<bool, String> {
        let mut at = 0;
        while at < input.len() && self.state != ChunkState::Done {
            match self.state {
                ChunkState::Data => {
                    let take = self.remaining.min(input.len() - at);
                    out.extend_from_slice(&input[at..at + take]);
                    self.remaining -= take;
                    at += take;
                    if self.remaining == 0 {
                        self.state = ChunkState::DataEnd;
                    }
                }
                ChunkState::DataEnd => {
                    if input[at] == b'\n' {
                        self.state = ChunkState::Size;
                    }
                    at += 1;
                }
                ChunkState::Size | ChunkState::Trailer => {
                    let byte = input[at];
                    at += 1;
                    if byte == b'\n' {
                        self.end_of_line()?;
                    } else if self.line.len() < MAX_CHUNK_LINE {
                        self.line.push(byte);
                    } else {
                        return Err("riga di blocco troppo lunga".to_string());
                    }
                }
                ChunkState::Done => {}
            }
        }
        Ok(self.state == ChunkState::Done)
    }

    fn end_of_line(&mut self) -> Result<(), String> {
        let line = String::from_utf8_lossy(&self.line).trim().to_string();
        self.line.clear();
        if self.state == ChunkState::Trailer {
            if line.is_empty() {
                self.state = ChunkState::Done;
            }
            return Ok(());
        }
        let digits = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(digits, 16).map_err(|_| "dimensione di blocco non valida".to_string())?;
        self.remaining = size;
        self.state = if size == 0 { ChunkState::Trailer } else { ChunkState::Data };
        Ok(())
    }
}

/// Esito di una lettura del flusso di eventi.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum StreamRead {
    /// Sono arrivati byte del corpo (in `out`).
    Data,
    /// Nessun byte entro `STREAM_POLL`: il chiamante controlla la chiusura.
    Idle,
    /// Il server ha chiuso il flusso.
    End,
}

/// Il corpo di una risposta `text/event-stream`, letto a pezzi.
pub(super) struct EventStream {
    stream: TcpStream,
    decoder: Option<ChunkedDecoder>,
    /// Byte del corpo gia' arrivati insieme all'intestazione.
    pending: Option<Vec<u8>>,
}

/// Apre `GET path` come flusso di eventi. Un esito diverso da 200 e' un errore.
pub(super) fn open_stream(endpoint: &Endpoint, path: &str) -> Result<EventStream, HttpError> {
    let mut stream = endpoint.connect(STREAM_POLL)?;
    let head = endpoint.head("GET", path, "text/event-stream", None);
    stream.write_all(head.as_bytes()).map_err(HttpError::unsent)?;
    let deadline = Instant::now() + STREAM_HEAD_TIMEOUT;
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    let head = loop {
        if let Some(head) = parse_head(&raw).map_err(HttpError::Other)? {
            break head;
        }
        if Instant::now() >= deadline {
            return Err(HttpError::Timeout);
        }
        match stream.read(&mut buf) {
            Ok(0) => return Err(HttpError::Other("il server ha chiuso la connessione".to_string())),
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
            Err(e) => return Err(HttpError::from_io(e)),
        }
    };
    if head.status != 200 {
        return Err(HttpError::Other(format!("il server ha risposto {}", head.status)));
    }
    let rest = raw[head.len..].to_vec();
    let decoder = head.chunked.then(ChunkedDecoder::default);
    Ok(EventStream { stream, decoder, pending: (!rest.is_empty()).then_some(rest) })
}

impl EventStream {
    /// Aspetta byte del corpo per al piu' `STREAM_POLL` e li aggiunge a `out`.
    pub fn read(&mut self, out: &mut Vec<u8>) -> Result<StreamRead, HttpError> {
        if let Some(pending) = self.pending.take() {
            return self.consume(&pending, out);
        }
        let mut buf = [0u8; 8192];
        match self.stream.read(&mut buf) {
            Ok(0) => Ok(StreamRead::End),
            Ok(n) => self.consume(&buf[..n], out),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => Ok(StreamRead::Idle),
            Err(e) => Err(HttpError::from_io(e)),
        }
    }

    fn consume(&mut self, bytes: &[u8], out: &mut Vec<u8>) -> Result<StreamRead, HttpError> {
        let Some(decoder) = &mut self.decoder else {
            out.extend_from_slice(bytes);
            return Ok(StreamRead::Data);
        };
        let finished = decoder.feed(bytes, out).map_err(HttpError::Other)?;
        Ok(if finished { StreamRead::End } else { StreamRead::Data })
    }
}

impl Drop for EventStream {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}
