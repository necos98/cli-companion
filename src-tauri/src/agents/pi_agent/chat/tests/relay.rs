//! Il ponte vero su una porta effimera, con stdin/stdout finti e un canale
//! verso l'app finto: annuncio, chiave, inoltro nei due sensi, sostituzione
//! della connessione, fine con lo stdin. Usato anche dai test della sessione.

use super::wait_until;
use crate::agents::pi_agent::chat::link::{read_events, Link};
use crate::agents::pi_agent::chat::protocol::{abort_line, send_line, LinkFrame, ATTACH, DETACH};
use crate::agents::pi_agent::chat::relay::{serve, DeadlineRead};
use crate::agents::ChatUplink;
use serde_json::Value;
use std::io::{BufReader, PipeWriter, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Il canale verso l'app: ricorda gli `hello`.
#[derive(Default)]
pub(super) struct FakeUplink {
    hellos: Mutex<Vec<Value>>,
}

impl ChatUplink for FakeUplink {
    fn send(&self, frame: Value) -> Result<(), String> {
        self.hellos.lock().unwrap().push(frame);
        Ok(())
    }
}

impl FakeUplink {
    pub fn count(&self) -> usize {
        self.hellos.lock().unwrap().len()
    }

    pub fn last(&self) -> Option<Value> {
        self.hellos.lock().unwrap().last().cloned()
    }
}

/// Lo stdout del ponte (cio' che legge l'estensione).
#[derive(Clone, Default)]
pub(super) struct Out(Arc<Mutex<Vec<u8>>>);

impl Write for Out {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Out {
    pub fn lines(&self) -> Vec<String> {
        String::from_utf8_lossy(&self.0.lock().unwrap()).lines().map(str::to_string).collect()
    }

    pub fn count(&self, line: &str) -> usize {
        self.lines().iter().filter(|l| *l == line).count()
    }
}

/// Un ponte in esecuzione: `input` e' il suo stdin (l'estensione).
pub(super) struct Bridge {
    pub input: Option<PipeWriter>,
    pub out: Out,
    pub uplink: Arc<FakeUplink>,
    handle: Option<JoinHandle<Result<(), String>>>,
}

impl Bridge {
    pub fn start() -> Self {
        let (reader, writer) = std::io::pipe().unwrap();
        let out = Out::default();
        let uplink = Arc::new(FakeUplink::default());
        let handle = {
            let (out, uplink) = (out.clone(), Arc::clone(&uplink));
            std::thread::spawn(move || {
                serve(uplink.as_ref(), BufReader::new(reader), Box::new(out), Duration::from_millis(30))
            })
        };
        Self { input: Some(writer), out, uplink, handle: Some(handle) }
    }

    /// Il primo `hello` (porta e chiave), aspettandolo.
    pub fn hello(&self) -> Value {
        wait_until("hello del ponte", || self.uplink.count() > 0);
        self.uplink.last().unwrap()
    }

    pub fn endpoint(&self) -> (u16, String) {
        match LinkFrame::parse(&self.hello()) {
            Some(LinkFrame::Hello { port, key }) => (port, key),
            None => panic!("hello non valido"),
        }
    }

    /// Una riga dell'estensione.
    pub fn emit(&mut self, line: &str) {
        let input = self.input.as_mut().expect("stdin gia' chiuso");
        writeln!(input, "{line}").unwrap();
    }

    /// Chiude lo stdin e aspetta la fine del ponte.
    pub fn finish(&mut self) {
        self.input = None;
        let result = self.handle.take().unwrap().join().unwrap();
        assert_eq!(result, Ok(()));
    }
}

/// Gli eventi che arrivano all'app su una connessione, in un canale.
fn events_of(reader: TcpStream) -> Receiver<Option<String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        read_events(reader, |line| {
            let _ = tx.send(Some(line));
        });
        let _ = tx.send(None);
    });
    rx
}

const WAIT: Duration = Duration::from_secs(5);

#[test]
fn the_bridge_announces_itself_until_the_app_attaches_and_forwards_both_ways() {
    let mut bridge = Bridge::start();
    let (port, key) = bridge.endpoint();
    let (link, reader) = Link::connect(port, &key).unwrap();
    let events = events_of(reader);
    wait_until("attach", || bridge.out.count(ATTACH) == 1);

    // Collegato: niente piu' annunci (al piu' uno gia' in volo).
    let announced = bridge.uplink.count();
    std::thread::sleep(Duration::from_millis(150));
    assert!(bridge.uplink.count() <= announced + 1);

    bridge.emit(r#"{"t":"settled","aborted":false}"#);
    assert_eq!(events.recv_timeout(WAIT).unwrap().as_deref(), Some(r#"{"t":"settled","aborted":false}"#));

    link.send(&send_line("ciao")).unwrap();
    link.send(r#"{"t":"eval","code":"x"}"#).unwrap();
    link.send(&abort_line()).unwrap();
    wait_until("abort", || bridge.out.count(&abort_line()) == 1);
    let lines = bridge.out.lines();
    assert_eq!(lines, [ATTACH.to_string(), send_line("ciao"), abort_line()], "comando sconosciuto inoltrato");

    link.close();
    wait_until("detach", || bridge.out.count(DETACH) == 1);
    let before = bridge.uplink.count();
    wait_until("nuovi annunci", || bridge.uplink.count() > before + 1);

    bridge.finish();
}

#[test]
fn a_wrong_key_is_refused_and_nothing_is_forwarded() {
    let mut bridge = Bridge::start();
    let (port, _) = bridge.endpoint();
    let (_link, reader) = Link::connect(port, &"0".repeat(64)).unwrap();
    let events = events_of(reader);
    assert_eq!(events.recv_timeout(WAIT).unwrap(), None, "la connessione doveva chiudersi");
    bridge.emit(r#"{"t":"settled","aborted":false}"#);
    std::thread::sleep(Duration::from_millis(100));
    assert!(bridge.out.lines().is_empty(), "{:?}", bridge.out.lines());
    bridge.finish();
}

#[test]
fn a_new_connection_replaces_the_old_one() {
    let mut bridge = Bridge::start();
    let (port, key) = bridge.endpoint();
    let (_first, first_reader) = Link::connect(port, &key).unwrap();
    let first = events_of(first_reader);
    wait_until("primo attach", || bridge.out.count(ATTACH) == 1);
    let (_second, second_reader) = Link::connect(port, &key).unwrap();
    let second = events_of(second_reader);
    wait_until("secondo attach", || bridge.out.count(ATTACH) == 2);
    assert_eq!(first.recv_timeout(WAIT).unwrap(), None, "la prima connessione doveva chiudersi");
    bridge.emit(r#"{"t":"prompt_end"}"#);
    assert_eq!(second.recv_timeout(WAIT).unwrap().as_deref(), Some(r#"{"t":"prompt_end"}"#));
    // La prima connessione chiusa non stacca la seconda.
    assert_eq!(bridge.out.count(DETACH), 0);
    bridge.finish();
}

#[test]
fn the_bridge_ends_with_its_stdin_even_while_attached() {
    let mut bridge = Bridge::start();
    let (port, key) = bridge.endpoint();
    let (_link, reader) = Link::connect(port, &key).unwrap();
    let events = events_of(reader);
    wait_until("attach", || bridge.out.count(ATTACH) == 1);
    bridge.finish();
    assert_eq!(events.recv_timeout(WAIT).unwrap(), None, "l'app deve vedere la fine del ponte");
}

#[test]
fn the_handshake_has_one_deadline_for_the_whole_line_not_one_per_read() {
    use crate::agents::pi_agent::chat::protocol::AUTH_LINE_MAX;
    use crate::platform::read_line;
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    // Un client che manda un byte ogni 30 ms senza mai finire la riga: ogni singola read e' puntuale.
    let dripper = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        for _ in 0..100 {
            if stream.write_all(b"a").is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    });
    let (server_side, _) = listener.accept().unwrap();
    let mut reader = BufReader::new(DeadlineRead::new(server_side, Duration::from_millis(300)));
    let started = Instant::now();
    assert!(read_line(&mut reader, AUTH_LINE_MAX).is_err(), "la scadenza complessiva doveva scattare");
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    drop(reader);
    dripper.join().unwrap();
}
