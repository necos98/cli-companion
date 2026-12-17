//! Le proposte di modifica: chi propone (un task, il PM) prepara una lista di
//! operazioni, l'utente la approva o la scarta. Parte pura: la proposta si
//! valida alla creazione e di nuovo all'approvazione, sullo stato di quel
//! momento, con la stessa `apply_ops` che poi la applica.

use super::apply::apply_ops;
use super::fields;
use super::history::Events;
use super::links::TaskLinks;
use super::model::{Project, ProjectAuthor, ProjectEntity, ProjectEventKind, ProjectProposal};
use super::ops::ProjectOp;
use crate::proposal_history::{ProposalDecision, ProposalHistory, ProposalKind};
use crate::validate::{clip_chars, ErrorCode, ValidationError};

/// Proposte in attesa per progetto.
pub const PROPOSALS_MAX: usize = 20;

/// Una proposta da registrare; l'id lo genera chi la registra.
#[derive(Debug, Clone)]
pub struct NewProposal {
    pub id: String,
    pub author: ProjectAuthor,
    pub source_tab: Option<String>,
    pub reason: String,
    pub operations: Vec<ProjectOp>,
}

/// Una proposta da registrare per conto di un task o del PM (tool MCP).
#[derive(Debug, Clone)]
pub struct ProposalRequest {
    pub author: ProjectAuthor,
    pub source_tab: Option<String>,
    pub reason: String,
    pub operations: Vec<ProjectOp>,
    /// Id della proposta in attesa da sostituire.
    pub replaces: Option<String>,
    /// I task della board collegati agli obiettivi, letti da chi la registra.
    pub links: TaskLinks,
}

impl ProposalRequest {
    /// Registra la richiesta in `project` con l'id `id`, generato da chi la registra.
    pub fn submit_to(self, project: &mut Project, id: String, now: i64) -> Result<(), ValidationError> {
        let ProposalRequest { author, source_tab, reason, operations, replaces, links } = self;
        project.submit_proposal(
            NewProposal { id, author, source_tab, reason, operations },
            replaces.as_deref(),
            &links,
            now,
        )
    }
}

impl Project {
    /// Registra una proposta valida sullo stato corrente. Con `replaces` prende
    /// il posto di quella proposta (stessa posizione), senza contare nel tetto.
    pub fn submit_proposal(
        &mut self,
        new: NewProposal,
        replaces: Option<&str>,
        links: &TaskLinks,
        now: i64,
    ) -> Result<(), ValidationError> {
        let replaced = replaces.map(|id| self.proposal_position(id)).transpose()?;
        if replaced.is_none() && self.proposals.len() >= PROPOSALS_MAX {
            return Err(ValidationError::new(ErrorCode::ProjectProposalsTooMany).max(PROPOSALS_MAX));
        }
        let taken = self.proposals.iter().enumerate().any(|(i, p)| p.id == new.id && Some(i) != replaced);
        if taken {
            return Err(ValidationError::new(ErrorCode::ProjectIdDuplicate).value(&new.id));
        }
        let reason = fields::reason("reason", &new.reason)?;
        apply_ops(self, &new.operations, &new.author, links, now)?;
        let proposal = ProjectProposal {
            id: new.id,
            author: new.author,
            source_tab: new.source_tab,
            reason,
            operations: new.operations,
            created_at: now,
        };
        match replaced {
            Some(index) => self.proposals[index] = proposal,
            None => self.proposals.push(proposal),
        }
        self.updated_at = now;
        Ok(())
    }

    /// Approva la proposta: le operazioni si rivalidano e si applicano sullo
    /// stato corrente (anche dei task collegati, `links`). Se non passano,
    /// nulla cambia e la proposta resta.
    pub fn approve_proposal(&mut self, id: &str, links: &TaskLinks, now: i64) -> Result<(), ValidationError> {
        let index = self.proposal_position(id)?;
        let proposal = &self.proposals[index];
        let applied = apply_ops(self, &proposal.operations, &proposal.author, links, now)?;
        let mut decision = Events::new(&ProjectAuthor::User, now);
        decision.on(ProjectEventKind::ProposalApproved, ProjectEntity::Proposal, id, &proposal.reason);
        let mut project = applied.project;
        let proposal = project.proposals.remove(index);
        project.record_proposal_decision(proposal, ProposalDecision::Accepted, now);
        let mut events = applied.events;
        events.extend(decision.into_vec());
        project.record(events, now);
        *self = project;
        Ok(())
    }

    /// Scarta la proposta: nulla cambia, salvo la storia.
    pub fn discard_proposal(&mut self, id: &str, now: i64) -> Result<(), ValidationError> {
        let index = self.proposal_position(id)?;
        let proposal = self.proposals.remove(index);
        let mut events = Events::new(&ProjectAuthor::User, now);
        events.on(ProjectEventKind::ProposalDiscarded, ProjectEntity::Proposal, id, &proposal.reason);
        self.record_proposal_decision(proposal, ProposalDecision::Discarded, now);
        self.record(events.into_vec(), now);
        Ok(())
    }

    fn record_proposal_decision(&mut self, proposal: ProjectProposal, decision: ProposalDecision, now: i64) {
        let Some(source_tab) = proposal.source_tab else { return };
        self.proposal_history.push(ProposalHistory {
            id: proposal.id,
            kind: ProposalKind::Project,
            source_tab,
            title: clip_chars(&proposal.reason, 140),
            created_at: proposal.created_at,
            decided_at: now,
            decision,
            task_ids: Vec::new(),
            archived_task_ids: Vec::new(),
            archived_unsuccessful_task_ids: Vec::new(),
            proposed_task_count: 0,
            standby: false,
        });
    }

    fn proposal_position(&self, id: &str) -> Result<usize, ValidationError> {
        self.proposals
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| ValidationError::new(ErrorCode::ProjectProposalNotFound).value(id))
    }
}

#[cfg(test)]
mod tests;
