//! DTO del collegamento a un repository remoto.

use crate::git::dto::GitIdentity;
use crate::platform::TargetKind;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Una cartella da leggere, che sia gia' un workspace o no.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct GitFolder {
    pub kind: TargetKind,
    pub path: String,
    #[ts(optional)]
    pub distro: Option<String>,
}

/// A che cosa e' collegata una cartella: il suo repository o, se non lo e', quelli che contiene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitFolderLinks {
    /// Mai vuoto: una cartella senza Git e' una voce con `git: false`.
    pub repos: Vec<GitRepoLink>,
    /// Repository trovati oltre il tetto di quelli letti.
    pub unread: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitRepoLink {
    /// Cartella del repository (`"."` = la cartella stessa).
    pub repo: String,
    /// La cartella e' un repository git.
    pub git: bool,
    /// Indirizzo di `origin`, senza credenziali.
    pub origin: Option<String>,
    pub user: Option<GitIdentity>,
    /// Perche' l'app non puo' cambiare il collegamento; `None` se puo'.
    pub locked: Option<String>,
}

/// Gli account di github.com noti a GitHub CLI. Le condizioni che l'utente puo' risolvere sono
/// risposte, non errori.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum GhAccountList {
    Ok { accounts: Vec<GhAccount> },
    GhMissing,
    GhOutdated,
    GhNotAuthenticated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GhAccount {
    pub login: String,
    pub active: bool,
}

/// I repository a cui un account puo' accedere, dal piu' recente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitHubRepositories {
    pub repositories: Vec<GitHubRepository>,
    /// Ce ne sono altri: l'elenco e' limitato.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitHubRepository {
    pub full_name: String,
    pub address: String,
    pub private: bool,
    /// L'account puo' fare push.
    pub can_push: bool,
}

/// Un indirizzo scritto dall'utente, riconosciuto valido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitAddressCheck {
    /// L'account proposto: quello del proprietario o il primo che riesce ad accedere.
    pub account: Option<String>,
    /// Perche' non c'e' un account da proporre, se `gh` ne ha.
    pub account_problem: Option<String>,
}

/// Il repository a cui collegare una cartella.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum GitLinkTarget {
    Existing { address: String, account: Option<String> },
    Create { account: String, owner: String, name: String, private: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
pub struct GitLinkRequest {
    pub target: GitLinkTarget,
    /// L'`origin` che l'utente ha visto e accetta di sostituire.
    pub replace: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GitLinkOutcome {
    pub origin: String,
    pub notices: Vec<GitLinkNotice>,
}

/// Cio' che l'utente deve sapere di un collegamento riuscito.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GitLinkNotice {
    /// La cartella ha preso la storia del repository: le differenze sono modifiche da consegnare.
    HistoryAdopted,
    /// Il repository ha una storia che non c'entra con quella locale: non e' stata unita.
    SeparateHistory,
    /// Il collegamento c'e', ma la storia remota non e' stata scaricata.
    FetchFailed,
    /// L'account puo' leggere il repository ma non fare push.
    ReadOnlyAccount,
    /// Il repository da creare esisteva gia', vuoto: e' stato collegato quello.
    AlreadyCreated,
}
