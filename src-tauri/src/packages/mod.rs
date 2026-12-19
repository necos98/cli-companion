//! File che l'app scarica su richiesta (motori e modelli di dettatura e voce): download
//! verificato, estrazione dagli archivi, impronte, lavori annullabili. Cosa scaricare e dove
//! metterlo lo decide chi lo usa (`dictation`, `voice`).
//!
//! Nessun file scaricato arriva nelle cartelle definitive senza che la sua SHA-256,
//! fissata nel codice, corrisponda.

mod archive;
mod download;
mod fingerprint;
mod folder;
mod jobs;

#[cfg(test)]
pub(crate) mod testing;

pub(crate) use archive::{extract_tar_bz2, extract_zip, Wanted};
pub(crate) use download::{Downloads, Fetch, InstallError, InstallProgress};
pub(crate) use fingerprint::Verified;
pub(crate) use folder::{dir_bytes, remove_dir_if_present, Staging};
pub(crate) use jobs::JobSlot;

/// Un file da scaricare.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asset<'a> {
    pub url: &'a str,
    pub bytes: u64,
    /// SHA-256 in esadecimale minuscolo.
    pub sha256: &'a str,
}

/// Un file dentro un archivio: un nome semplice, senza cartelle.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PackedFile<'a> {
    pub name: &'a str,
    pub sha256: &'a str,
}

/// SHA-256 scritta come nel codice: 64 cifre esadecimali minuscole.
#[cfg(test)]
pub(crate) fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
