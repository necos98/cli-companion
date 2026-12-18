//! Limiti di un suono personalizzato: un WAV PCM breve. Il backend non si fida
//! del frontend: intestazione e formato li controlla `crate::wav`, qui durata e
//! dimensione. Puro.

use crate::wav::{self, WavInfo};

/// Durata massima di un suono personalizzato, in millisecondi.
pub const MAX_DURATION_MS: u32 = 8_000;
/// Tolleranza sulla durata: arrotondamenti della codifica e della registrazione.
const DURATION_TOLERANCE_MS: u32 = 50;
/// Dimensione massima del file: 8 s mono 16 bit a 44,1 kHz sono circa 690 KiB,
/// il margine copre intestazione e altri formati PCM brevi.
pub const MAX_BYTES: usize = 1024 * 1024;

/// Controlla che `bytes` sia un WAV PCM di al massimo `MAX_DURATION_MS` (con
/// tolleranza) e `MAX_BYTES`. Gli errori sono per l'interfaccia.
pub fn validate(bytes: &[u8]) -> Result<WavInfo, String> {
    if bytes.len() > MAX_BYTES {
        return Err(too_large());
    }
    let info = wav::parse(bytes)?;
    if info.duration_ms > MAX_DURATION_MS + DURATION_TOLERANCE_MS {
        return Err(format!("Il suono dura più di {} secondi.", MAX_DURATION_MS / 1000));
    }
    Ok(info)
}

/// L'errore di un suono oltre `MAX_BYTES`.
pub fn too_large() -> String {
    format!("Il suono è troppo grande: al massimo {} KiB.", MAX_BYTES / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wav::tests::wav;

    #[test]
    fn duration_up_to_eight_seconds_with_tolerance() {
        assert_eq!(validate(&wav(44_100, 44_100 * 8)).unwrap().duration_ms, 8_000);
        assert!(validate(&wav(44_100, 44_100 * 8 + 44_100 / 50)).is_ok(), "8,02 s sta nella tolleranza");
        let err = validate(&wav(8_000, 8_000 * 9)).unwrap_err();
        assert!(err.contains("8 secondi"), "{err}");
    }

    #[test]
    fn oversized_files_are_refused_before_parsing() {
        let mut big = wav(44_100, 100);
        big.resize(MAX_BYTES + 1, 0);
        assert!(validate(&big).unwrap_err().contains("troppo grande"));
    }

    #[test]
    fn a_malformed_wav_is_refused() {
        assert!(validate(b"ID3").unwrap_err().contains("non è un WAV"));
    }
}
