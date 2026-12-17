use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProposalKind {
    Task,
    Settings,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProposalDecision {
    Accepted,
    Discarded,
}

impl From<bool> for ProposalDecision {
    fn from(accept: bool) -> Self {
        if accept {
            Self::Accepted
        } else {
            Self::Discarded
        }
    }
}

/// Decisione mostrata nella chat anche dopo che la proposta esce dall'Inbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProposalHistory {
    pub id: String,
    pub kind: ProposalKind,
    pub source_tab: String,
    pub title: String,
    pub created_at: i64,
    pub decided_at: i64,
    pub decision: ProposalDecision,
    pub task_ids: Vec<String>,
    #[serde(default)]
    pub archived_task_ids: Vec<String>,
    #[serde(default)]
    pub archived_unsuccessful_task_ids: Vec<String>,
    pub proposed_task_count: usize,
    pub standby: bool,
}
