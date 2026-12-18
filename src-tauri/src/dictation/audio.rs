//! Limiti dell'audio da trascrivere: il WAV che il frontend prepara per il motore
//! (PCM 16 bit mono a 16 kHz, il formato interno di Whisper). Puro.

use crate::wav;
use std::time::Duration;

const SAMPLE_RATE: u32 = 16_000;
const CHANNELS: u16 = 1;
const BITS_PER_SAMPLE: u16 = 16;
/// Durata massima di una dettatura (la stessa di `MAX_DICTATION_SECONDS` in `src/lib/dictation.ts`).
const MAX_SECONDS: u32 = 5 * 60;
/// Tolleranza sulla durata: arrotondamenti della registrazione.
const DURATION_TOLERANCE_MS: u32 = 1_000;
/// Margine per l'intestazione del WAV.
const HEADER_MARGIN_BYTES: usize = 4 * 1024;
/// Dimensione massima del corpo: la durata massima, la tolleranza e l'intestazione.
const MAX_BYTES: usize =
    (MAX_SECONDS as usize + 1) * SAMPLE_RATE as usize * (BITS_PER_SAMPLE as usize / 8) + HEADER_MARGIN_BYTES;

/// Controlla l'audio ricevuto e ne restituisce la durata.
pub fn validate(bytes: &[u8]) -> Result<Duration, String> {
    if bytes.len() > MAX_BYTES {
        return Err(too_long());
    }
    let info = wav::parse(bytes)?;
    if (info.sample_rate, info.channels, info.bits_per_sample) != (SAMPLE_RATE, CHANNELS, BITS_PER_SAMPLE) {
        return Err("Il formato della registrazione non è quello atteso (16 kHz, mono, 16 bit).".to_string());
    }
    if info.duration_ms > MAX_SECONDS * 1000 + DURATION_TOLERANCE_MS {
        return Err(too_long());
    }
    Ok(Duration::from_millis(u64::from(info.duration_ms)))
}

fn too_long() -> String {
    format!("La registrazione è troppo lunga: al massimo {} minuti.", MAX_SECONDS / 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wav::tests::wav;

    #[test]
    fn a_16_khz_mono_recording_is_accepted_up_to_five_minutes() {
        assert_eq!(validate(&wav(16_000, 24_000)).unwrap(), Duration::from_millis(1_500));
        assert_eq!(validate(&wav(16_000, 16_000 * 300)).unwrap(), Duration::from_secs(300));
        assert!(validate(&wav(16_000, 16_000 * 300 + 8_000)).is_ok(), "mezzo secondo sta nella tolleranza");
    }

    #[test]
    fn longer_or_different_audio_is_refused() {
        assert!(validate(&wav(16_000, 16_000 * 302)).unwrap_err().contains("5 minuti"));
        assert!(validate(&vec![0; MAX_BYTES + 1]).unwrap_err().contains("5 minuti"));
        assert!(validate(&wav(44_100, 44_100)).unwrap_err().contains("16 kHz"));
        assert!(validate(b"").is_err());
        assert!(validate(&wav(16_000, 0)).is_err());
    }
}
