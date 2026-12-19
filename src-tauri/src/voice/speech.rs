//! La voce che parla: da un testo a un WAV in memoria, con le voci di Windows. Il resto
//! dell'app conosce solo `voices` e `speak`: cambiando motore si cambia questo file.

use serde::Serialize;
use ts_rs::TS;

/// Caratteri letti in una volta: chi chiama manda una frase.
#[cfg(windows)]
const TEXT_MAX: usize = 1_000;
const ITALIAN: &str = "it";
const NO_ITALIAN_VOICE: &str = "Su questo PC manca una voce italiana: aggiungila da Impostazioni di Windows › \
     Data/ora e lingua › Voce, poi riprova.";

/// Una voce installata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VoiceOption {
    pub id: String,
    pub name: String,
    /// Per esempio `it-IT`.
    pub language: String,
}

impl VoiceOption {
    fn is_italian(&self) -> bool {
        self.language.split('-').next().is_some_and(|code| code.eq_ignore_ascii_case(ITALIAN))
    }
}

/// La voce da usare: quella scelta o, se non c'e' piu', la prima italiana.
pub fn pick<'a>(voices: &'a [VoiceOption], chosen: Option<&str>) -> Result<&'a VoiceOption, String> {
    let wanted = chosen.and_then(|id| voices.iter().find(|voice| voice.id == id));
    wanted.or_else(|| voices.iter().find(|voice| voice.is_italian())).ok_or_else(|| NO_ITALIAN_VOICE.to_string())
}

/// Le voci installate, le italiane per prime. Bloccante.
#[cfg(windows)]
pub fn voices() -> Result<Vec<VoiceOption>, String> {
    windows_voices::list().map_err(|e| format!("Voci di Windows non disponibili: {}", e.message()))
}

/// `text` letto da `voice`, come WAV PCM a 16 bit. `rate`: percentuale della velocita'
/// normale. Ne' il testo ne' l'audio toccano il disco. Bloccante.
#[cfg(windows)]
pub fn speak(text: &str, voice: &VoiceOption, rate: u16) -> Result<Vec<u8>, String> {
    let text: String = text.chars().take(TEXT_MAX).collect();
    windows_voices::speak(&text, &voice.id, rate).map_err(|e| format!("La voce non ha risposto: {}", e.message()))
}

#[cfg(not(windows))]
pub fn voices() -> Result<Vec<VoiceOption>, String> {
    Ok(Vec::new())
}

#[cfg(not(windows))]
pub fn speak(_: &str, _: &VoiceOption, _: u16) -> Result<Vec<u8>, String> {
    Err("La voce funziona solo su Windows.".to_string())
}

#[cfg(windows)]
mod windows_voices {
    use super::VoiceOption;
    use windows::core::{Result, HSTRING};
    use windows::Media::SpeechSynthesis::{SpeechAppendedSilence, SpeechSynthesizer};
    use windows::Storage::Streams::DataReader;

    pub fn list() -> Result<Vec<VoiceOption>> {
        let mut voices = Vec::new();
        for voice in SpeechSynthesizer::AllVoices()? {
            voices.push(VoiceOption {
                id: voice.Id()?.to_string(),
                name: voice.DisplayName()?.to_string(),
                language: voice.Language()?.to_string(),
            });
        }
        voices.sort_by_key(|voice| !voice.is_italian());
        Ok(voices)
    }

    pub fn speak(text: &str, voice: &str, rate: u16) -> Result<Vec<u8>> {
        let synthesizer = SpeechSynthesizer::new()?;
        for candidate in SpeechSynthesizer::AllVoices()? {
            if candidate.Id()? == voice {
                synthesizer.SetVoice(&candidate)?;
            }
        }
        let options = synthesizer.Options()?;
        options.SetSpeakingRate(f64::from(rate) / 100.0)?;
        // Le pause fra le frasi le fa chi le mette in fila.
        options.SetAppendedSilence(SpeechAppendedSilence::Min)?;
        let stream = synthesizer.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
        let size = u32::try_from(stream.Size()?).unwrap_or(u32::MAX);
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        let loaded = reader.LoadAsync(size)?.join()?;
        let mut wav = vec![0u8; loaded as usize];
        reader.ReadBytes(&mut wav)?;
        Ok(wav)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(id: &str, language: &str) -> VoiceOption {
        VoiceOption { id: id.into(), name: id.into(), language: language.into() }
    }

    #[test]
    fn a_missing_voice_is_replaced_by_an_italian_one() {
        let voices = [voice("zira", "en-US"), voice("elsa", "it-IT"), voice("cosimo", "IT")];
        let picked = |chosen| pick(&voices, chosen).unwrap().id.clone();
        assert_eq!(picked(Some("cosimo")), "cosimo");
        assert_eq!(picked(Some("zira")), "zira", "una voce scelta dall'utente vale in ogni lingua");
        assert_eq!(picked(Some("sparita")), "elsa");
        assert_eq!(picked(None), "elsa");
    }

    #[test]
    fn without_an_italian_voice_the_user_knows_what_to_do() {
        let error = pick(&[voice("zira", "en-US"), voice("itelmen", "itl")], None).unwrap_err();
        assert!(error.contains("Impostazioni di Windows"), "{error}");
    }
}
