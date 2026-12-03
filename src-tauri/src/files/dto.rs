//! DTO dei comandi della tab File (esplora risorse di sola lettura), verso e dal frontend.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Cosa si sfoglia: il checkout principale di un repository del workspace oppure il worktree di un task.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum FilesRoot {
    /// Cartella del repository relativa al workspace (`"."` = root del workspace).
    Repo { repo: String },
    /// Un task del workspace con il worktree presente su disco.
    Task { task_id: String },
}

/// Genere di una voce di cartella. Un link simbolico non si segue negli elenchi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FilesEntryKind {
    File,
    Dir,
    Symlink,
}

/// Una voce di una cartella.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FilesEntry {
    /// Solo il nome (nessun separatore).
    pub name: String,
    pub kind: FilesEntryKind,
    /// Byte; 0 per tutto cio' che non e' un file.
    pub size: u64,
    /// `true` solo se richiesto `show_ignored`: altrimenti le voci ignorate non sono nell'elenco.
    pub ignored: bool,
}

/// Contenuto di una cartella: cartelle prima, poi file, in ordine alfabetico senza distinguere le maiuscole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FilesListing {
    pub entries: Vec<FilesEntry>,
    /// Le voci oltre il tetto di `MAX_LIST_ENTRIES` non sono incluse.
    pub truncated: bool,
}

/// Contenuto di un file, gia' classificato per la visualizzazione.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FilesContent {
    /// Dimensione reale in byte.
    pub size: u64,
    /// `None` se il file e' binario o troppo grande.
    pub text: Option<String>,
    /// Contiene NUL nei primi byte.
    pub binary: bool,
    /// Oltre `MAX_READ_BYTES`: il contenuto non si legge.
    pub too_large: bool,
    /// Il tipo di file si puo' aprire con l'applicazione predefinita (`files_open`).
    pub openable: bool,
}

/// Come git vede un percorso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FilesGitState {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflict,
}

/// Un percorso cambiato rispetto a HEAD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FilesGitChange {
    /// Relativo alla radice, con `/`; una cartella non tracciata finisce con `/`.
    pub path: String,
    pub state: FilesGitState,
}

/// Cambiamenti git della radice sfogliata.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FilesGitStatus {
    /// `false` per una cartella che non e' un repository git: non e' un errore.
    pub is_repo: bool,
    pub changes: Vec<FilesGitChange>,
    /// L'output di git ha superato il tetto: i cambiamenti in coda mancano.
    pub truncated: bool,
}

/// Cosa fare di un percorso in Esplora risorse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FilesOpenAction {
    /// Apre il file con l'applicazione predefinita o la cartella.
    Open,
    /// Mostra il percorso selezionato nella sua cartella.
    Reveal,
}
