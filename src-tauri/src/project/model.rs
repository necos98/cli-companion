//! Il modello del Progetto di un workspace: roadmap di milestone, obiettivi,
//! backlog, decisioni, proposte in attesa e storia. Solo tipi (DTO salvati su
//! disco e inviati al frontend); le regole stanno in `apply`, `proposals` e
//! `history`. Ogni livello della gerarchia roadmap -> milestone -> obiettivo e'
//! facoltativo: un obiettivo puo' non avere milestone, un progetto nessuna roadmap.

use super::ops::ProjectOp;
use crate::proposal_history::ProposalHistory;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Tutto il Progetto di un workspace, com'e' salvato in
/// `<app_data>/projects/<workspace_id>.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Project {
    /// La roadmap: l'ordine dell'elenco e' la posizione di ogni milestone.
    pub milestones: Vec<Milestone>,
    pub goals: Vec<ProjectGoal>,
    pub backlog: Vec<BacklogItem>,
    /// Le decisioni non si rimuovono: al massimo si sostituiscono.
    pub decisions: Vec<ProjectDecision>,
    /// Proposte di modifica in attesa dell'utente, dalla piu' vecchia.
    pub proposals: Vec<ProjectProposal>,
    pub proposal_history: Vec<ProposalHistory>,
    /// Eventi in ordine di arrivo, solo in aggiunta; si tengono gli ultimi `HISTORY_MAX`.
    pub history: Vec<ProjectEvent>,
    /// Istante (ms) dell'ultima modifica; 0 = mai modificato.
    pub updated_at: i64,
}

/// Stato di una milestone. Congelata: perimetro (i suoi obiettivi) e data sono
/// un impegno, che cambia solo con una ripianificazione esplicita.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MilestoneState {
    #[default]
    Draft,
    Frozen,
    Done,
}

impl MilestoneState {
    pub fn as_str(self) -> &'static str {
        match self {
            MilestoneState::Draft => "draft",
            MilestoneState::Frozen => "frozen",
            MilestoneState::Done => "done",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Milestone {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Data obiettivo `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub target_date: Option<String>,
    #[serde(default)]
    pub state: MilestoneState,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GoalState {
    #[default]
    Open,
    Done,
    Dropped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectGoal {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// La milestone che lo contiene; `None` = fuori dalla roadmap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub milestone: Option<String>,
    #[serde(default)]
    pub state: GoalState,
    /// I task collegati conclusi `done`, dal piu' vecchio: restano anche dopo
    /// che il task esce dalla board, quindi il progresso non li perde.
    #[serde(default)]
    pub completions: Vec<GoalCompletion>,
    /// Esiti negativi da ricordare anche dopo l'archiviazione dalla board.
    #[serde(default)]
    pub unsuccessful_tasks: Vec<String>,
}

/// Un task collegato all'obiettivo e concluso `done`, registrato dall'app alla
/// conclusione (vedi `outcomes`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GoalCompletion {
    pub task_id: String,
    pub title: String,
    /// Riepilogo del report, accorciato.
    pub summary: String,
    /// Istante (ms) della registrazione.
    pub at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BacklogKind {
    Bug,
    Feature,
    Debt,
    Idea,
}

/// Stato di un elemento del backlog: `inbox` appena arrivato, `backlog` accolto,
/// `closed` chiuso (fatto, superato o rifiutato).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BacklogState {
    #[default]
    Inbox,
    Backlog,
    Closed,
}

/// Chi ha portato una modifica: l'utente, un task (il suo worker) o il Project Manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum ProjectAuthor {
    User,
    Task { id: String },
    Pm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BacklogItem {
    pub id: String,
    pub kind: BacklogKind,
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// L'obiettivo in cui e' stato promosso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub goal: Option<String>,
    #[serde(default)]
    pub state: BacklogState,
    pub source: ProjectAuthor,
    pub created_at: i64,
}

/// Decisione presa: immutabile, salvo `superseded_by`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectDecision {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub context: String,
    pub decision: String,
    #[serde(default)]
    pub alternatives: String,
    /// Obiettivi collegati.
    #[serde(default)]
    pub goals: Vec<String>,
    /// Istante (ms) in cui la decisione e' entrata nel progetto.
    pub decided_at: i64,
    /// La decisione che la sostituisce.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub superseded_by: Option<String>,
}

/// Proposta di modifiche in attesa dell'utente: si applica tutta o niente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectProposal {
    pub id: String,
    pub author: ProjectAuthor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_tab: Option<String>,
    pub reason: String,
    pub operations: Vec<ProjectOp>,
    pub created_at: i64,
}

/// Tipo di un elemento del progetto, nei riferimenti della storia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProjectEntity {
    Milestone,
    Goal,
    Backlog,
    Decision,
    Proposal,
}

impl ProjectEntity {
    pub fn as_str(self) -> &'static str {
        match self {
            ProjectEntity::Milestone => "milestone",
            ProjectEntity::Goal => "goal",
            ProjectEntity::Backlog => "backlog",
            ProjectEntity::Decision => "decision",
            ProjectEntity::Proposal => "proposal",
        }
    }
}

/// Riferimento a un elemento del progetto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectRef {
    pub entity: ProjectEntity,
    pub id: String,
}

impl ProjectRef {
    pub fn new(entity: ProjectEntity, id: &str) -> Self {
        Self { entity, id: id.to_string() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProjectEventKind {
    MilestoneCreated,
    MilestoneUpdated,
    MilestoneFrozen,
    MilestoneUnfrozen,
    MilestoneDone,
    MilestoneRemoved,
    RoadmapReordered,
    GoalCreated,
    GoalUpdated,
    GoalRemoved,
    BacklogCreated,
    BacklogUpdated,
    BacklogClosed,
    BacklogRemoved,
    DecisionAdded,
    DecisionSuperseded,
    /// Modifica di una milestone congelata: il testo e' il motivo.
    Replanned,
    ProposalApproved,
    ProposalDiscarded,
    /// Un task collegato all'obiettivo si e' concluso `done`.
    TaskCompleted,
    /// Un task collegato all'obiettivo e' fallito.
    TaskFailed,
    /// La revisione collegata all'obiettivo ha trovato problemi (verdetto `issues`).
    ReviewIssues,
}

/// Voce della storia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProjectEvent {
    pub at: i64,
    pub kind: ProjectEventKind,
    /// Testo breve (titolo dell'elemento, motivo).
    pub text: String,
    pub refs: Vec<ProjectRef>,
    pub author: ProjectAuthor,
}
