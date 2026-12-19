//! Cosa si scarica per la conversazione a voce: versione, indirizzo, dimensione, SHA-256 e
//! licenza, fissati nel codice. Nessun altro file viene mai scaricato o caricato. Le scelte
//! e le misure sono in `docs/analisi/assistente-vocale.md`.
//!
//! La voce che parla e' quella di Windows: non si scarica nulla per lei.
//!
//! Per aggiornare un componente si cambiano insieme cartella, indirizzo, dimensione e
//! impronte: la cartella vecchia si elimina all'avvio.

use crate::packages::{Asset, PackedFile};

const MIB: u64 = 1024 * 1024;

/// Com'e' fatto cio' che si scarica.
#[derive(Debug, Clone, Copy)]
pub enum Packing<'a> {
    /// Un `.tar.bz2` con i file in questa cartella (barra finale compresa).
    TarBz2(&'a str),
    /// Il file stesso: l'unico di `files`.
    Plain,
}

/// Un componente: si scarica e si installa tutto insieme, nella propria cartella.
#[derive(Debug, Clone, Copy)]
pub struct Package<'a> {
    /// Cartella in `<data_dir>/voice`: contiene la versione.
    pub dir: &'a str,
    /// A cosa serve e come si chiama, per il consenso.
    pub title: &'a str,
    pub source: &'a str,
    /// Licenza e attribuzione dovuta.
    pub licence: &'a str,
    pub asset: Asset<'a>,
    pub packing: Packing<'a>,
    pub files: &'a [PackedFile<'a>],
    /// Dimensione massima di un singolo file estratto.
    pub max_file_bytes: u64,
}

pub const ENGINE_DIR: &str = "sherpa-onnx-2.0.4";
pub const ENGINE_LIBRARY: &str = "sherpa-onnx-c-api.dll";
pub const SPEECH_DIR: &str = "parakeet-tdt-0.6b-v3-int8";
pub const ENCODER: &str = "encoder.int8.onnx";
pub const DECODER: &str = "decoder.int8.onnx";
pub const JOINER: &str = "joiner.int8.onnx";
pub const TOKENS: &str = "tokens.txt";
pub const DETECTOR_DIR: &str = "silero-vad-6.3";
pub const DETECTOR: &str = "silero_vad.onnx";

const fn file(name: &'static str, sha256: &'static str) -> PackedFile<'static> {
    PackedFile { name, sha256 }
}

/// I componenti ufficiali. Del motore si estraggono solo le due librerie che servono; la
/// variante "no-tts" non contiene espeak-ng, che e' GPL.
pub static OFFICIAL: [Package<'static>; 3] = [
    Package {
        dir: ENGINE_DIR,
        title: "Motore di ascolto: sherpa-onnx 2.0.4 con ONNX Runtime",
        source: "github.com/k2-fsa/sherpa-onnx",
        licence: "Apache 2.0 (sherpa-onnx) e MIT (ONNX Runtime)",
        asset: Asset {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts.tar.bz2",
            bytes: 32_427_158,
            sha256: "156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8",
        },
        packing: Packing::TarBz2("sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts/lib/"),
        files: &[
            file(ENGINE_LIBRARY, "7040c4df0b2ef8aceed05e63e5ed97fc23377122b84a6b86798695f879dac57e"),
            file("onnxruntime.dll", "7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25"),
        ],
        max_file_bytes: 64 * MIB,
    },
    Package {
        dir: SPEECH_DIR,
        title: "Trascrizione: Parakeet TDT 0.6B v3",
        source: "github.com/k2-fsa/sherpa-onnx",
        licence: "CC BY 4.0 · modello di NVIDIA, convertito in ONNX int8 dal progetto sherpa-onnx",
        asset: Asset {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
            bytes: 488_251_891,
            sha256: "a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1",
        },
        packing: Packing::TarBz2("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/"),
        files: &[
            file(ENCODER, "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8"),
            file(DECODER, "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5"),
            file(JOINER, "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98"),
            file(TOKENS, "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"),
        ],
        max_file_bytes: 1024 * MIB,
    },
    Package {
        dir: DETECTOR_DIR,
        title: "Riconoscimento della voce: Silero VAD 6.3",
        source: "github.com/snakers4/silero-vad",
        licence: "MIT",
        asset: Asset {
            url: "https://github.com/snakers4/silero-vad/raw/v6.3/src/silero_vad/data/silero_vad.onnx",
            bytes: 2_204_103,
            sha256: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
        },
        packing: Packing::Plain,
        files: &[file(DETECTOR, "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31")],
        max_file_bytes: 8 * MIB,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::is_sha256;

    #[test]
    fn every_official_file_is_pinned_over_https_from_the_declared_source() {
        for package in &OFFICIAL {
            let Asset { url, bytes, sha256 } = package.asset;
            assert!(is_sha256(sha256) && bytes > 0, "{url}");
            assert!(url.starts_with(&format!("https://{}/", package.source)), "origine non dichiarata: {url}");
            assert!(!url.contains("/main/") && !url.contains("/master/") && !url.contains("/latest/"), "{url}");
            assert!(package.files.iter().all(|f| is_sha256(f.sha256)));
            assert!(!package.licence.is_empty() && !package.title.is_empty());
        }
    }

    #[test]
    fn folders_and_files_are_plain_names() {
        let names = OFFICIAL.iter().flat_map(|p| p.files.iter().map(|f| f.name).chain([p.dir]));
        for name in names {
            assert!(!name.contains(['/', '\\', ':']) && name != ".." && !name.is_empty(), "{name}");
        }
    }

    #[test]
    fn a_plain_package_is_its_only_file() {
        for package in OFFICIAL.iter().filter(|p| matches!(p.packing, Packing::Plain)) {
            assert_eq!(package.files.len(), 1);
            assert_eq!(package.files[0].sha256, package.asset.sha256);
        }
    }
}
