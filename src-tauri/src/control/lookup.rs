//! Ritrovare com'e' adesso cio' che si e' mostrato all'utente: prima di agire si
//! rilegge, e se l'oggetto e' cambiato non si fa nulla.

use super::port::{AppControl, RemoteSession, WorkspaceBoard};
use crate::automation::QuestionRef;
use crate::board::{Proposal, TaskView};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// L'impronta di cio' che l'utente ha visto.
pub fn fingerprint(shown: &impl Serialize) -> String {
    let content = serde_json::to_vec(shown).unwrap_or_default();
    Sha256::digest(content).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn find_session<C: AppControl + ?Sized>(app: &C, tab_id: &str) -> Option<RemoteSession> {
    app.sessions().into_iter().find(|entry| entry.session.tab_id == tab_id)
}

/// La domanda ancora aperta, col suo task.
pub fn find_question<C: AppControl + ?Sized>(app: &C, question: &QuestionRef) -> Option<(WorkspaceBoard, TaskView)> {
    let board = app.board(&question.workspace_id)?;
    let task = board.view.tasks.iter().find(|t| t.task.id == question.task_id)?.clone();
    let open = task.question.as_ref().is_some_and(|q| q.id == question.question_id);
    open.then_some((board, task))
}

/// La proposta ancora da decidere.
pub fn find_proposal<C: AppControl + ?Sized>(
    app: &C,
    workspace_id: &str,
    id: &str,
) -> Option<(WorkspaceBoard, Proposal)> {
    let board = app.board(workspace_id)?;
    let found = board.view.proposals.iter().find(|p| p.id == id)?.clone();
    Some((board, found))
}
