//! sherpa-onnx dalla sua interfaccia C (versione 2.0.4). La libreria si carica dal percorso
//! assoluto dei file che l'app ha appena verificato; i modelli hanno un percorso relativo,
//! perche' con un profilo utente che contiene accenti quello assoluto non funziona.
//!
//! Le strutture sono quelle di `c-api.h` della stessa versione, campo per campo: cambiando
//! versione vanno ricontrollate.

use super::{Detector, Transcriber};
use crate::voice::catalog::{
    DECODER, DETECTOR, DETECTOR_DIR, ENCODER, ENGINE_DIR, ENGINE_LIBRARY, JOINER, SPEECH_DIR, TOKENS,
};
use crate::voice::engine::turns::{BLOCK_SAMPLES, SAMPLE_RATE};
use std::ffi::{c_char, c_void, CStr, CString};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH};

const VERSION: &CStr = c"2.0.4";
/// Thread di trascrizione al massimo: oltre, il guadagno e' piccolo e il PC rallenta.
const MAX_THREADS: usize = 4;
const FEATURES: i32 = 80;
/// Soglia per cominciare a sentire una voce; per finire serve scendere di altri 0,15.
const VOICE_THRESHOLD: f32 = 0.5;
/// Tre blocchi di fila.
const VOICE_MIN_SECONDS: f32 = 0.096;
/// I silenzi li conta `turns`: qui il minimo, un blocco.
const SILENCE_MIN_SECONDS: f32 = 0.032;
/// Oltre, il riconoscitore alza da solo la soglia: i turni finiscono molto prima.
const VOICE_MAX_SECONDS: f32 = 600.0;
const VAD_BUFFER_SECONDS: f32 = 30.0;

type Text = *const c_char;
type Handle = *const c_void;

#[repr(C)]
struct Transducer {
    encoder: Text,
    decoder: Text,
    joiner: Text,
}

/// `SherpaOnnxOfflineModelConfig` fra il trasduttore e `tokens`: modelli che non si usano.
#[repr(C)]
struct OtherModels {
    paraformer: Text,
    nemo_ctc: Text,
    whisper_encoder: Text,
    whisper_decoder: Text,
    whisper_language: Text,
    whisper_task: Text,
    whisper_tail_paddings: i32,
    whisper_token_timestamps: i32,
    whisper_segment_timestamps: i32,
    tdnn: Text,
}

/// `SherpaOnnxOfflineRecognizerConfig`. Dopo `model_type` ci sono solo modelli e opzioni che
/// non si usano: la libreria vi legge zero, cioe' il valore predefinito. Lo spazio e' piu' di
/// quanto ne occupino.
#[repr(C)]
struct RecognizerConfig {
    sample_rate: i32,
    feature_dim: i32,
    transducer: Transducer,
    others: OtherModels,
    tokens: Text,
    num_threads: i32,
    debug: i32,
    provider: Text,
    model_type: Text,
    unused: [usize; 128],
}

#[repr(C)]
struct VadModel {
    model: Text,
    threshold: f32,
    min_silence_duration: f32,
    min_speech_duration: f32,
    window_size: i32,
    max_speech_duration: f32,
}

#[repr(C)]
struct VadConfig {
    silero: VadModel,
    sample_rate: i32,
    num_threads: i32,
    provider: Text,
    debug: i32,
    ten: VadModel,
}

/// `SherpaOnnxOfflineRecognizerResult`: serve solo il primo campo.
#[repr(C)]
struct RecognizerResult {
    text: Text,
}

/// Le funzioni usate, con i nomi e i tipi di `c-api.h`.
macro_rules! functions {
    ($($field:ident: $name:literal, fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
        #[derive(Clone, Copy)]
        struct Api { $($field: unsafe extern "C" fn($($argument),*) $(-> $result)?,)* }

        impl Api {
            /// # Safety
            /// `library` e' sherpa-onnx nella versione di queste dichiarazioni.
            unsafe fn find(library: HMODULE) -> Result<Self, String> {
                Ok(Self { $($field: {
                    let found = GetProcAddress(library, concat!($name, "\0").as_ptr())
                        .ok_or_else(|| format!("funzione assente: {}", $name))?;
                    std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        unsafe extern "C" fn($($argument),*) $(-> $result)?,
                    >(found)
                },)* })
            }
        }
    };
}

functions! {
    version: "SherpaOnnxGetVersionStr", fn() -> Text;
    create_recognizer: "SherpaOnnxCreateOfflineRecognizer", fn(*const RecognizerConfig) -> Handle;
    create_stream: "SherpaOnnxCreateOfflineStream", fn(Handle) -> Handle;
    accept: "SherpaOnnxAcceptWaveformOffline", fn(Handle, i32, *const f32, i32);
    decode: "SherpaOnnxDecodeOfflineStream", fn(Handle, Handle);
    result: "SherpaOnnxGetOfflineStreamResult", fn(Handle) -> *const RecognizerResult;
    destroy_result: "SherpaOnnxDestroyOfflineRecognizerResult", fn(*const RecognizerResult);
    destroy_stream: "SherpaOnnxDestroyOfflineStream", fn(Handle);
    create_vad: "SherpaOnnxCreateVoiceActivityDetector", fn(*const VadConfig, f32) -> Handle;
    vad_accept: "SherpaOnnxVoiceActivityDetectorAcceptWaveform", fn(Handle, *const f32, i32);
    vad_detected: "SherpaOnnxVoiceActivityDetectorDetected", fn(Handle) -> i32;
    vad_clear: "SherpaOnnxVoiceActivityDetectorClear", fn(Handle);
    vad_reset: "SherpaOnnxVoiceActivityDetectorReset", fn(Handle);
}

/// Un percorso dei componenti per la libreria.
fn model_path(dir: &str, name: &str) -> Result<CString, String> {
    CString::new(format!("{dir}/{name}")).map_err(|e| e.to_string())
}

fn open_library(path: &Path) -> Result<HMODULE, String> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` finisce con zero e vive fino al ritorno. Senza finestre di sistema un
    // errore della libreria chiude solo questo processo: l'app se ne accorge da stdout.
    let module = unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        // Cerca onnxruntime.dll accanto a questa, non quella di Windows.
        LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH)
    };
    if module.is_null() {
        return Err(format!("libreria non caricata: {}", std::io::Error::last_os_error()));
    }
    Ok(module)
}

/// Meta' dei core, da uno a `MAX_THREADS`: il PC resta utilizzabile mentre si trascrive.
fn threads() -> i32 {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    (cores / 2).clamp(1, MAX_THREADS) as i32
}

/// La cartella corrente e' quella dei componenti.
pub fn load() -> Result<(Vad, Recognizer), String> {
    let root = std::env::current_dir().map_err(|e| format!("cartella dei componenti: {e}"))?;
    let module = open_library(&root.join(ENGINE_DIR).join(ENGINE_LIBRARY))?;
    // SAFETY: il file e' quello verificato dall'app, della versione dichiarata qui; `version`
    // restituisce una stringa statica.
    let (api, version) = unsafe {
        let api = Api::find(module)?;
        (api, CStr::from_ptr((api.version)()))
    };
    if version != VERSION {
        return Err("versione del motore inattesa".to_string());
    }
    Ok((Vad::new(api)?, Recognizer::new(api)?))
}

/// Vive quanto il processo: lo libera il sistema.
pub struct Vad {
    api: Api,
    handle: Handle,
}

impl Vad {
    fn new(api: Api) -> Result<Self, String> {
        let model = model_path(DETECTOR_DIR, DETECTOR)?;
        let config = VadConfig {
            silero: VadModel {
                model: model.as_ptr(),
                threshold: VOICE_THRESHOLD,
                min_silence_duration: SILENCE_MIN_SECONDS,
                min_speech_duration: VOICE_MIN_SECONDS,
                window_size: BLOCK_SAMPLES as i32,
                max_speech_duration: VOICE_MAX_SECONDS,
            },
            sample_rate: SAMPLE_RATE as i32,
            num_threads: 1,
            provider: c"cpu".as_ptr(),
            debug: 0,
            // SAFETY: zero e' valido per puntatori e numeri, e vuol dire "non usato".
            ten: unsafe { std::mem::zeroed() },
        };
        // SAFETY: la libreria copia la configurazione prima di tornare.
        let handle = unsafe { (api.create_vad)(&config, VAD_BUFFER_SECONDS) };
        if handle.is_null() {
            return Err("riconoscimento della voce non avviato".to_string());
        }
        Ok(Self { api, handle })
    }
}

impl Detector for Vad {
    fn has_voice(&mut self, block: &[f32]) -> bool {
        // SAFETY: `handle` e' valido e il blocco si legge prima di tornare.
        unsafe {
            (self.api.vad_accept)(self.handle, block.as_ptr(), block.len() as i32);
            let voice = (self.api.vad_detected)(self.handle) != 0;
            if !voice {
                // I segmenti che mette da parte non servono: l'audio lo tiene `turns`.
                (self.api.vad_clear)(self.handle);
            }
            voice
        }
    }

    fn reset(&mut self) {
        // SAFETY: `handle` e' valido.
        unsafe {
            (self.api.vad_clear)(self.handle);
            (self.api.vad_reset)(self.handle);
        }
    }
}

/// Vive quanto il processo: lo libera il sistema.
pub struct Recognizer {
    api: Api,
    handle: Handle,
}

// SAFETY: lo usa un thread solo, quello che trascrive, dopo che gli e' stato ceduto.
unsafe impl Send for Recognizer {}

impl Recognizer {
    fn new(api: Api) -> Result<Self, String> {
        let encoder = model_path(SPEECH_DIR, ENCODER)?;
        let decoder = model_path(SPEECH_DIR, DECODER)?;
        let joiner = model_path(SPEECH_DIR, JOINER)?;
        let tokens = model_path(SPEECH_DIR, TOKENS)?;
        // SAFETY: zero e' valido per puntatori e numeri, e vuol dire "non usato".
        let mut config: RecognizerConfig = unsafe { std::mem::zeroed() };
        config.sample_rate = SAMPLE_RATE as i32;
        config.feature_dim = FEATURES;
        config.transducer =
            Transducer { encoder: encoder.as_ptr(), decoder: decoder.as_ptr(), joiner: joiner.as_ptr() };
        config.tokens = tokens.as_ptr();
        config.num_threads = threads();
        config.provider = c"cpu".as_ptr();
        config.model_type = c"nemo_transducer".as_ptr();
        // SAFETY: la libreria copia la configurazione prima di tornare.
        let handle = unsafe { (api.create_recognizer)(&config) };
        if handle.is_null() {
            return Err("modello di trascrizione non caricato".to_string());
        }
        Ok(Self { api, handle })
    }
}

impl Transcriber for Recognizer {
    fn transcribe(&mut self, audio: &[f32]) -> String {
        let Ok(len) = i32::try_from(audio.len()) else { return String::new() };
        // SAFETY: gli oggetti creati qui si liberano qui; il testo si copia prima.
        unsafe {
            let stream = (self.api.create_stream)(self.handle);
            if stream.is_null() {
                return String::new();
            }
            (self.api.accept)(stream, SAMPLE_RATE as i32, audio.as_ptr(), len);
            (self.api.decode)(self.handle, stream);
            let result = (self.api.result)(stream);
            let mut text = String::new();
            if !result.is_null() {
                if !(*result).text.is_null() {
                    text = CStr::from_ptr((*result).text).to_string_lossy().trim().to_string();
                }
                (self.api.destroy_result)(result);
            }
            (self.api.destroy_stream)(stream);
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    /// Gli spostamenti dei campi come li calcola un compilatore C a 64 bit.
    #[test]
    fn the_structures_match_the_c_header() {
        assert_eq!(offset_of!(RecognizerConfig, transducer), 8);
        assert_eq!(offset_of!(RecognizerConfig, others), 32);
        assert_eq!(offset_of!(RecognizerConfig, tokens), 104);
        assert_eq!(offset_of!(RecognizerConfig, provider), 120);
        assert_eq!(offset_of!(RecognizerConfig, model_type), 128);
        assert_eq!(size_of::<VadModel>(), 32);
        assert_eq!(offset_of!(VadConfig, provider), 40);
        assert_eq!(offset_of!(VadConfig, ten), 56);
    }
}
