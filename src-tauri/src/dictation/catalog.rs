//! Cosa si scarica: versione, indirizzo, dimensione e SHA-256 di motore e modelli,
//! fissati nel codice. Nessun altro file viene mai scaricato o eseguito.
//!
//! Fonti ufficiali:
//! - motore: `github.com/ggml-org/whisper.cpp` (licenza MIT). Le release `vX.Y.Z` non hanno
//!   file allegati: i binari sono nella build `bNNNN` collegata nelle note. La build
//!   `b5454` e' lo stesso commit di `v1.9.5`;
//! - modelli: `huggingface.co/ggerganov/whisper.cpp` (licenza MIT), a un commit fissato.
//!
//! Per aggiornare si cambiano insieme build, dimensioni e impronte; cambiando la build
//! cambia anche la cartella del motore, e quella vecchia si elimina all'avvio.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Versione di whisper.cpp mostrata all'utente.
pub const ENGINE_VERSION: &str = "1.9.5";
/// Cartella del motore: il nome contiene la build, cosi' una nuova non usa i file della vecchia.
pub const ENGINE_DIR: &str = "engine-b5454";
/// Eseguibile del motore nella sua cartella.
pub const ENGINE_EXE: &str = "whisper-cli.exe";
/// Da dove arrivano i file, per la richiesta di consenso.
pub const ENGINE_SOURCE: &str = "github.com/ggml-org/whisper.cpp";
pub const MODELS_SOURCE: &str = "huggingface.co/ggerganov/whisper.cpp";

/// Modello di trascrizione, multilingue.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DictationModel {
    #[default]
    Base,
    Small,
}

impl DictationModel {
    pub const ALL: [Self; 2] = [Self::Base, Self::Small];

    pub fn file_name(self) -> &'static str {
        match self {
            Self::Base => "ggml-base.bin",
            Self::Small => "ggml-small.bin",
        }
    }
}

/// Un file da scaricare.
#[derive(Debug, Clone, Copy)]
pub struct Asset<'a> {
    pub url: &'a str,
    pub bytes: u64,
    /// SHA-256 in esadecimale minuscolo.
    pub sha256: &'a str,
}

/// Un file del motore dentro l'archivio.
#[derive(Debug, Clone, Copy)]
pub struct EngineFile<'a> {
    pub name: &'a str,
    pub sha256: &'a str,
}

/// L'insieme dei file installabili; i test ne usano uno con contenuti finti.
#[derive(Debug, Clone, Copy)]
pub struct Catalog<'a> {
    pub engine_archive: Asset<'a>,
    /// Cartella dei file dentro l'archivio, con la barra finale.
    pub engine_prefix: &'a str,
    pub engine_files: &'a [EngineFile<'a>],
    pub base: Asset<'a>,
    pub small: Asset<'a>,
}

impl<'a> Catalog<'a> {
    pub fn model(&self, model: DictationModel) -> Asset<'a> {
        match model {
            DictationModel::Base => self.base,
            DictationModel::Small => self.small,
        }
    }
}

const fn engine_file(name: &'static str, sha256: &'static str) -> EngineFile<'static> {
    EngineFile { name, sha256 }
}

/// I file ufficiali. Dell'archivio si estraggono solo il programma da riga di comando e le
/// sue librerie: `ggml-cpu-*` sono le varianti per le diverse CPU, scelte dal motore.
pub static OFFICIAL: Catalog<'static> = Catalog {
    engine_archive: Asset {
        url: "https://github.com/ggml-org/whisper.cpp/releases/download/b5454/whisper-bin-x64.zip",
        bytes: 8_928_640,
        sha256: "6ba69e3482d7826214f90a6a9c84ca07782aec1e1d0c6a7c30c994fd5d816ccb",
    },
    engine_prefix: "Release/",
    engine_files: &[
        engine_file(ENGINE_EXE, "331dba46d6427105d2b802cdbc7eae916ea1c5abf9b0d3b5cfe460d8db8e4366"),
        engine_file("whisper.dll", "034396d75bb5720c1851674ff64a96192b58f6927b68d334ebd254ce6cad9674"),
        engine_file("ggml.dll", "31fe18616d872af9b6134b47a6dff8072ae4ecbe5df0273f4f8dc36766c9db8e"),
        engine_file("ggml-base.dll", "bede0d6b2d387236ecd2b5dd676d51c8984b5b6e0ae461a12174e9c01345c5f0"),
        engine_file("ggml-cpu-alderlake.dll", "d8f5c56ea490394eeae8b271650f2647aecd039a542d6df9e0140726e62a4603"),
        engine_file("ggml-cpu-cannonlake.dll", "74127b40abd4f595d9db6af0fa313a02e18ff42fc228bfa05281e7c788dd4507"),
        engine_file("ggml-cpu-cascadelake.dll", "4b11c427b844eeac87529af9a8d94b35aad2024666beb2a35e59fe3077e4b81e"),
        engine_file("ggml-cpu-haswell.dll", "1306b1014c8118d27234d8ddc0e66ced1f8c8476bf85071595fd182ea9b7263b"),
        engine_file("ggml-cpu-icelake.dll", "2b4dc4c66e7d8fe2807283816e9cf3b7f7d0556f59df34069871e37eab8aed40"),
        engine_file("ggml-cpu-sandybridge.dll", "04edbdebc01a1d421062a960881a4f34d520d99693999518243f332406444c6e"),
        engine_file("ggml-cpu-skylakex.dll", "1774714cf93621406ff35344b54715619a83242ae3e331e44d98a3b35ce801be"),
        engine_file("ggml-cpu-sse42.dll", "f060318772c4c2dbac312bbfff6ea700b85dbc502bb38585a7186d06d549301a"),
        engine_file("ggml-cpu-x64.dll", "4b4b05caba40d4309b5d710ef74c59ba190516b8489f27bdb1ba11ae33c6e9d3"),
    ],
    base: Asset {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.bin",
        bytes: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
    small: Asset {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.bin",
        bytes: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    fn is_sha256(text: &str) -> bool {
        text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    #[test]
    fn every_official_file_is_pinned_over_https() {
        for asset in [OFFICIAL.engine_archive, OFFICIAL.base, OFFICIAL.small] {
            assert!(is_sha256(asset.sha256) && asset.bytes > 0, "{}", asset.url);
            let declared =
                [ENGINE_SOURCE, MODELS_SOURCE].iter().any(|s| asset.url.starts_with(&format!("https://{s}/")));
            assert!(declared, "origine non dichiarata all'utente: {}", asset.url);
            assert!(!asset.url.contains("/main/") && !asset.url.contains("/latest/"), "versione mobile: {}", asset.url);
        }
        assert!(OFFICIAL.engine_files.iter().all(|f| is_sha256(f.sha256)));
    }

    #[test]
    fn engine_files_are_plain_names_and_include_the_executable() {
        assert!(OFFICIAL.engine_files.iter().any(|f| f.name == ENGINE_EXE));
        assert!(OFFICIAL.engine_files.iter().all(|f| !f.name.contains(['/', '\\', ':']) && f.name != ".."));
    }

    #[test]
    fn the_engine_folder_follows_the_downloaded_build() {
        let build = ENGINE_DIR.strip_prefix("engine-").unwrap();
        assert!(OFFICIAL.engine_archive.url.contains(&format!("/{build}/")));
    }
}
