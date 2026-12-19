//! Lato app del canale: la connessione al processo ponte annunciato da un
//! `hello` (vedi `protocol`). Un thread legge gli eventi riga per riga; le
//! scritture (i comandi) passano da `send`.

use super::protocol::{auth_line, EVENT_LINE_MAX, HANDSHAKE_TIMEOUT, WRITE_TIMEOUT};
use crate::platform::{read_line, Line};
use std::io::{BufReader, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::sync::Mutex;

/// La connessione al ponte.
pub(super) struct Link {
    stream: Mutex<TcpStream>,
}

impl Link {
    /// Si collega al ponte su `127.0.0.1:port` e si presenta con `key`.
    /// Ritorna il collegamento e il lato da cui leggere gli eventi.
    pub fn connect(port: u16, key: &str) -> Result<(Self, TcpStream), String> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut stream = TcpStream::connect_timeout(&addr, HANDSHAKE_TIMEOUT).map_err(|e| e.to_string())?;
        stream.set_write_timeout(Some(WRITE_TIMEOUT)).map_err(|e| e.to_string())?;
        stream.write_all(format!("{}\n", auth_line(key)).as_bytes()).map_err(|e| e.to_string())?;
        let reader = stream.try_clone().map_err(|e| e.to_string())?;
        Ok((Self { stream: Mutex::new(stream) }, reader))
    }

    /// Una riga di comando al ponte.
    pub fn send(&self, line: &str) -> Result<(), String> {
        let mut stream = self.stream.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        stream
            .write_all(line.as_bytes())
            .and_then(|_| stream.write_all(b"\n"))
            .and_then(|_| stream.flush())
            .map_err(|e| format!("Pi non raggiungibile: {e}"))
    }

    /// Chiude la connessione: il lettore vede la fine e il ponte stacca l'estensione.
    pub fn close(&self) {
        let stream = self.stream.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = stream.shutdown(Shutdown::Both);
    }
}

/// Legge gli eventi fino alla chiusura: ogni riga va a `on_line`, le righe
/// troppo lunghe si scartano. Blocca: va chiamata dal thread del lettore.
pub(super) fn read_events(reader: TcpStream, mut on_line: impl FnMut(String)) {
    let mut reader = BufReader::new(reader);
    loop {
        match read_line(&mut reader, EVENT_LINE_MAX) {
            Ok(Some(Line::Text(line))) => on_line(line),
            Ok(Some(Line::TooLong)) => log::debug!("chat pi: riga dell'estensione troppo lunga, scartata"),
            Ok(None) | Err(_) => return,
        }
    }
}
