//! Cio' che l'app e il processo che ascolta si scrivono. Verso il processo: messaggi
//! binari con la lunghezza davanti (audio PCM a 16 bit, 16 kHz, un canale). Dal processo:
//! un evento JSON per riga. Il testo passa solo da qui, mai dai log.

use super::turns::{Closing, SAMPLE_RATE};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use ts_rs::TS;

/// Audio di un messaggio al massimo: due secondi. Il microfono ne manda pochi centesimi.
pub const AUDIO_MAX_BYTES: usize = 2 * SAMPLE_RATE * 2;

const KIND_AUDIO: u8 = 1;
const KIND_RELEASE: u8 = 2;
const KIND_RESET: u8 = 3;
/// Tipo e lunghezza.
const HEADER_BYTES: usize = 5;
/// L'argomento per chiudere il turno al rilascio del tasto.
const ON_RELEASE: &str = "release";

/// Un messaggio per il processo che ascolta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Campioni a 16 bit little endian.
    Audio(Vec<u8>),
    /// L'utente ha rilasciato il tasto: cio' che ha detto e' finito.
    Release,
    /// L'audio che segue non continua quello di prima: si risponde con `VoiceEvent::Reset`.
    Reset,
}

impl Message {
    pub fn write(&self, out: &mut impl Write) -> io::Result<()> {
        let (kind, body): (u8, &[u8]) = match self {
            Self::Audio(bytes) => (KIND_AUDIO, bytes),
            Self::Release => (KIND_RELEASE, &[]),
            Self::Reset => (KIND_RESET, &[]),
        };
        let len = u32::try_from(body.len()).map_err(|_| invalid("messaggio troppo lungo"))?;
        out.write_all(&[kind])?;
        out.write_all(&len.to_le_bytes())?;
        out.write_all(body)?;
        out.flush()
    }

    /// `None` a fine flusso, anche a meta' di un messaggio: l'app non c'e' piu'.
    pub fn read(input: &mut impl Read) -> io::Result<Option<Self>> {
        let mut header = [0u8; HEADER_BYTES];
        if !fill(input, &mut header)? {
            return Ok(None);
        }
        let len = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
        match (header[0], len) {
            (KIND_RELEASE, 0) => Ok(Some(Self::Release)),
            (KIND_RESET, 0) => Ok(Some(Self::Reset)),
            (KIND_AUDIO, len) if len <= AUDIO_MAX_BYTES && len % 2 == 0 => {
                let mut body = vec![0u8; len];
                Ok(fill(input, &mut body)?.then_some(Self::Audio(body)))
            }
            _ => Err(invalid("messaggio non valido")),
        }
    }
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// `false` se il flusso finisce prima.
fn fill(input: &mut impl Read, buffer: &mut [u8]) -> io::Result<bool> {
    match input.read_exact(buffer) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

/// Perche' l'ascolto e' finito senza che l'abbia chiesto l'utente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VoiceStop {
    /// Il PC e' stato bloccato.
    Locked,
    /// Il motore si e' chiuso da solo o non risponde piu'.
    EngineLost,
}

/// Cosa sente chi ascolta, per l'interfaccia. Un turno comincia con `heard` e finisce sempre: con
/// `dropped`, con `reset`, o con `closed` a cui segue il suo `text`. I `text` arrivano nell'ordine dei
/// `closed`, anche dopo che e' cominciato un altro turno.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum VoiceEvent {
    /// Motore e modelli sono caricati.
    Ready,
    /// Forse qualcuno ha cominciato a parlare.
    Heard,
    /// Sta parlando davvero.
    Speaking,
    /// Era un rumore.
    Dropped,
    /// Risposta a ogni `Message::Reset`: il turno aperto, se c'era, e' buttato via. Cio' che si sente da
    /// qui in poi e' arrivato dopo.
    Reset,
    /// Il turno e' finito: la voce taceva gia' da `silence_ms`.
    Closed {
        silence_ms: u32,
    },
    /// Cosa ha detto; vuoto se non c'erano parole.
    Text {
        text: String,
    },
    Stopped {
        reason: VoiceStop,
    },
}

/// L'argomento con cui si lancia il processo.
pub fn argument(closing: Closing) -> String {
    match closing {
        Closing::AfterSilence(ms) => ms.to_string(),
        Closing::OnRelease => ON_RELEASE.to_string(),
    }
}

pub fn parse_argument(argument: &str) -> Option<Closing> {
    if argument == ON_RELEASE {
        return Some(Closing::OnRelease);
    }
    argument.parse().ok().map(Closing::AfterSilence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_the_trip_and_the_end_is_not_an_error() {
        let sent = [Message::Audio(vec![1, 2, 3, 4]), Message::Release, Message::Reset, Message::Audio(Vec::new())];
        let mut bytes = Vec::new();
        for message in &sent {
            message.write(&mut bytes).unwrap();
        }
        let mut input = bytes.as_slice();
        for message in &sent {
            assert_eq!(Message::read(&mut input).unwrap().as_ref(), Some(message));
        }
        assert_eq!(Message::read(&mut input).unwrap(), None);
        assert_eq!(Message::read(&mut &bytes[..7]).unwrap(), None, "troncato");
    }

    #[test]
    fn a_wrong_message_is_refused_before_reading_it() {
        let [a, b, c, d] = (AUDIO_MAX_BYTES as u32 + 2).to_le_bytes();
        for header in [[9, 0, 0, 0, 0], [KIND_RESET, 1, 0, 0, 0], [KIND_AUDIO, 3, 0, 0, 0], [KIND_AUDIO, a, b, c, d]] {
            assert!(Message::read(&mut header.as_slice()).is_err(), "{header:?}");
        }
    }

    #[test]
    fn the_way_to_close_a_turn_survives_the_command_line() {
        for closing in [Closing::AfterSilence(700), Closing::OnRelease] {
            assert_eq!(parse_argument(&argument(closing)), Some(closing));
        }
        assert_eq!(parse_argument("boh"), None);
    }
}
