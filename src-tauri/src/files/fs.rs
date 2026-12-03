//! Il confine con il disco: tutto cio' che tocca il file system della radice
//! sfogliata passa da `FileSystem`. Windows usa `std::fs` (`local`), una distro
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

pub trait FileSystem {
    /// Percorsi reali (symlink risolti) di `root` e di `target`, in questo ordine.
    /// Errore se uno dei due non esiste.
    fn canonicalize(&self, root: &str, target: &str) -> Result<(String, String), String>;

    /// `path` (reale) e' una cartella?
    fn is_dir(&self, path: &str) -> Result<bool, String>;

    /// Voci dirette di una cartella (reale), senza `.` e `..`. Link simbolici
    /// riportati come tali, mai seguiti; i tipi speciali (socket, pipe) sono omessi.
    fn list_dir(&self, dir: &str) -> Result<RawListing, String>;

    /// Legge un file regolare (reale): nulla se supera `max_bytes`, altrimenti tutto il contenuto.
    fn read(&self, path: &str, max_bytes: u64) -> Result<RawFile, String>;
}

/// Il file system del workspace: locale per Windows, la distro per WSL.
pub fn for_workspace(ws: &Workspace) -> Result<Box<dyn FileSystem + '_>, String> {
    Ok(match ws.target()? {
        Target::Windows => Box::new(LocalFileSystem),
        Target::Wsl { .. } => Box::new(WslFileSystem::new(ws)),
    })
}
