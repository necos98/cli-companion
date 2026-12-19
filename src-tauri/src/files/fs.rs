//! Il confine con il disco: tutto cio' che tocca il file system della radice
//! sfogliata (lettura e, per l'editor, scrittura) passa da `FileSystem`. Windows usa `std::fs` (`local`), una distro
//! WSL script `sh` costanti con i percorsi come argomenti (`wsl`); i test
//! mettono un'implementazione finta.

use super::dto::FilesEntryKind;
use super::local::LocalFileSystem;
use super::wsl::WslFileSystem;
use crate::platform::Target;
use crate::workspaces::Workspace;

/// Una voce di cartella come la riporta il disco, prima dei filtri.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    pub name: String,
    pub kind: FilesEntryKind,
    /// Byte di un file; 0 per tutto il resto.
    pub size: u64,
}

/// Elenco fisico di una cartella.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct RawListing {
    pub entries: Vec<RawEntry>,
    /// Il disco ha dato piu' voci di quante il backend ne legga.
    pub truncated: bool,
}

/// Contenuto di un file letto fino a un tetto.
#[derive(Debug, PartialEq, Eq)]
pub enum RawBody {
    /// Il file supera il tetto: non si e' letto nulla.
    TooLarge,
    Bytes(Vec<u8>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct RawFile {
    /// Dimensione reale in byte.
    pub size: u64,
    pub body: RawBody,
}

/// Come scrivere un file (vedi `FileSystem::write`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode<'a> {
    /// Sostituisce il file solo se il suo contenuto ha ancora l'impronta data
    /// (`text::content_hash`): l'ultimo controllo, subito prima di scrivere.
    Replace { expected_hash: &'a str },
    /// Crea il file solo se al suo posto non c'e' nulla (nemmeno un link rotto).
    Create,
}

/// Esito di una scrittura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteDone {
    Written,
    /// Il file non era piu' quello atteso (cambiato, cancellato o creato da altri): nulla e' scritto.
    Changed,
}

pub trait FileSystem {
    /// Percorsi reali (symlink risolti) di `root` e di `target`, in questo ordine.
    /// Errore se uno dei due non esiste.
    fn canonicalize(&self, root: &str, target: &str) -> Result<(String, String), String>;

    /// `real`, risposto da `canonicalize`, passa ancora da un collegamento? Succede solo a Windows con quelli
    /// di una distro visti da `\\wsl.localhost`: li segue quando scrive, ma non sa dire dove portano.
    fn has_unresolved_link(&self, _real: &str) -> Result<bool, String> {
        Ok(false)
    }

    /// `path` (reale) e' una cartella?
    fn is_dir(&self, path: &str) -> Result<bool, String>;

    /// Voci dirette di una cartella (reale), senza `.` e `..`. Link simbolici
    /// riportati come tali, mai seguiti; i tipi speciali (socket, pipe) sono omessi.
    fn list_dir(&self, dir: &str) -> Result<RawListing, String>;

    /// Legge un file regolare (reale): nulla se supera `max_bytes`, altrimenti tutto il contenuto.
    fn read(&self, path: &str, max_bytes: u64) -> Result<RawFile, String>;

    /// Al percorso c'e' qualcosa (anche un link rotto)? Il link non si segue.
    fn exists(&self, path: &str) -> Result<bool, String>;

    /// Scrive `bytes` in `path` (reale, gia' verificato dentro la radice) in modo atomico:
    /// temporaneo nella stessa cartella e rename, con i permessi del file sostituito.
    fn write(&self, path: &str, bytes: &[u8], mode: WriteMode) -> Result<WriteDone, String>;
}

/// Il file system del workspace: locale per Windows, la distro per WSL.
pub fn for_workspace(ws: &Workspace) -> Result<Box<dyn FileSystem + '_>, String> {
    Ok(match ws.target()? {
        Target::Windows => Box::new(LocalFileSystem),
        Target::Wsl { .. } => Box::new(WslFileSystem::new(ws)),
    })
}
