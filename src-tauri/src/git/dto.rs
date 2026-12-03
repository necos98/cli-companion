//! DTO dei comandi Git di sola lettura (verso il frontend).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Stato sintetico del checkout principale di un repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitStatusSummary {
    /// `false` per una cartella che non e' (dentro) un repository git: non e' un errore.
    pub is_repo: bool,
    /// Branch corrente; `None` con HEAD staccato.
    pub branch: Option<String>,
    pub detached: bool,
    /// Hash breve del commit di HEAD (`None` in un repository senza commit).
    pub head: Option<String>,
    pub upstream: Option<String>,
    /// Commit locali non ancora nell'upstream (0 senza upstream).
    pub ahead: u32,
    /// Commit dell'upstream non ancora in locale (0 senza upstream).
    pub behind: u32,
    /// File modificati, aggiunti, rimossi, in conflitto o non tracciati.
    pub changed: u32,
}

/// Riferimento che punta a un commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitRef {
    /// Nome corto: `main`, `origin/main`, `v1.0`.
    pub name: String,
    pub kind: GitRefKind,
    /// Il branch e' quello su cui e' HEAD (o HEAD staccato su questo commit).
    pub is_head: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GitRefKind {
    Branch,
    Remote,
    Tag,
    /// HEAD staccato: punta al commit senza essere un branch.
    Head,
}

/// Un commit della storia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitCommit {
    pub hash: String,
    pub short: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    /// Data dell'autore, millisecondi da epoch.
    pub date: i64,
    pub subject: String,
    pub refs: Vec<GitRef>,
}

/// Quali commit elencare.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum GitLogFilter {
    /// Branch locali e remoti, tag e HEAD (senza `refs/stash` ne' le note).
    All,
    /// La storia di un solo riferimento (branch locale o remoto, es. `main`, `origin/main`).
    Branch { name: String },
}

/// Un branch locale o remoto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitBranch {
    /// Nome corto (`feat/x`, `origin/main`).
    pub name: String,
    pub is_remote: bool,
    pub is_head: bool,
    pub upstream: Option<String>,
    /// Commit del branch non presenti nel branch base (`None` senza base o se non calcolabile).
    pub ahead: Option<u32>,
    /// Commit del branch base non presenti nel branch.
    pub behind: Option<u32>,
    /// Data dell'ultimo commit, millisecondi da epoch.
    pub last_commit_date: i64,
    /// Id del task se il branch e' `task/<id>`.
    pub task_id: Option<String>,
    /// Cartella del worktree collegato che ha il branch fuori (non il checkout principale).
    pub worktree_path: Option<String>,
}

/// Branch di un repository, con il branch base usato per `ahead`/`behind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitBranchList {
    pub base_branch: Option<String>,
    pub branches: Vec<GitBranch>,
}

/// Un file toccato da un commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitFileChange {
    pub path: String,
    /// Percorso precedente, solo per i rename.
    pub old_path: Option<String>,
    pub status: GitFileStatus,
    pub additions: u32,
    pub deletions: u32,
    pub binary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub enum GitFileStatus {
    A,
    M,
    D,
    R,
}

/// Dettaglio di un commit: messaggio completo e file toccati.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitCommitDetail {
    pub commit: GitCommit,
    /// Corpo del messaggio (senza l'oggetto), vuoto se manca.
    pub body: String,
    pub files: Vec<GitFileChange>,
    /// L'elenco dei file e' stato limitato.
    pub files_truncated: bool,
}

/// Diff unificato di un file in un commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitFileDiff {
    pub diff: String,
    /// Il diff e' stato accorciato (troppi byte o troppe righe).
    pub truncated: bool,
}
