//! Gli esiti dei task della board registrati nel progetto, senza che nessuno
//! debba ricordarsene: alla conclusione di un task l'app (non l'agente) porta
//! qui l'esito. Un task `done` collegato a un obiettivo vi lascia un
//! completamento, che sopravvive all'archiviazione del task e conta nel
//! progresso (`links`); un task fallito o una revisione con verdetto `issues`
//! lasciano solo un evento della storia. I `follow_ups` del report, con o senza
//! obiettivo, diventano idee nell'inbox del backlog, senza doppioni.

use super::apply::apply_one;
use super::fields::TITLE_MAX;
use super::history::Events;
use super::links::TaskLinks;
use super::model::{
    BacklogKind, BacklogState, GoalCompletion, Project, ProjectAuthor, ProjectEntity, ProjectEventKind, ProjectGoal,
};
use super::ops::ProjectOp;
use crate::board::id_from_title;
use crate::validate::{clip_with_ellipsis, ErrorCode, ValidationError};

/// Completamenti conservati per obiettivo: oltre, i piu' vecchi escono (e non
/// contano piu' nel progresso). Tiene limitato il file.
pub const GOAL_COMPLETIONS_MAX: usize = 500;
/// Caratteri del riepilogo di un completamento.
pub const COMPLETION_SUMMARY_MAX: usize = 1_000;

/// Come si e' concluso un task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskResult {
    Done,
    Failed,
    /// Revisione completata con verdetto `issues`: il lavoro revisionato non e'
    /// a posto, quindi non e' un completamento dell'obiettivo.
    ReviewIssues,
}

/// Un task concluso, come lo riceve il progetto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOutcome {
    pub task_id: String,
    pub title: String,
    /// L'obiettivo del task, se ne ha uno.
    pub goal: Option<String>,
    pub result: TaskResult,
    /// Riepilogo del report (vuoto se il task e' fallito senza report).
    pub summary: String,
    /// I `follow_ups` del report.
    pub follow_ups: Vec<String>,
}

impl TaskOutcome {
    /// Niente da registrare: nessun obiettivo e nessun follow-up.
    pub fn is_empty(&self) -> bool {
        self.goal.is_none() && self.follow_ups.is_empty()
    }
}

impl Project {
    /// Registra l'esito del task. Non si ferma al primo problema: ritorna cio'
    /// che non ha potuto registrare (obiettivo rimosso nel frattempo, backlog
    /// pieno), che il chiamante annota nel log. Senza nulla da registrare il
    /// progetto resta identico.
    pub fn record_task_outcome(&mut self, outcome: &TaskOutcome, now: i64) -> Vec<ValidationError> {
        let author = ProjectAuthor::Task { id: outcome.task_id.clone() };
        let mut skipped = Vec::new();
        if let Some(goal) = &outcome.goal {
            let mut events = Events::new(&author, now);
            match self.record_on_goal(goal, outcome, &mut events) {
                Ok(()) => self.record(events.into_vec(), now),
                Err(e) => skipped.push(e),
            }
        }
        for follow_up in &outcome.follow_ups {
            if let Err(e) = self.add_follow_up(follow_up, &author, now) {
                skipped.push(e);
            }
        }
        skipped
    }

    fn record_on_goal(&mut self, id: &str, outcome: &TaskOutcome, events: &mut Events) -> Result<(), ValidationError> {
        let goal = self
            .goals
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or_else(|| ValidationError::new(ErrorCode::ProjectGoalNotFound).value(id))?;
        let kind = match outcome.result {
            TaskResult::Done => {
                goal.unsuccessful_tasks.retain(|id| id != &outcome.task_id);
                goal.add_completion(GoalCompletion {
                    task_id: outcome.task_id.clone(),
                    title: outcome.title.clone(),
                    summary: clip_with_ellipsis(outcome.summary.trim(), COMPLETION_SUMMARY_MAX),
                    at: events.at(),
                });
                ProjectEventKind::TaskCompleted
            }
            TaskResult::Failed | TaskResult::ReviewIssues => {
                if !goal.unsuccessful_tasks.contains(&outcome.task_id) {
                    goal.unsuccessful_tasks.push(outcome.task_id.clone());
                }
                match outcome.result {
                    TaskResult::Failed => ProjectEventKind::TaskFailed,
                    _ => ProjectEventKind::ReviewIssues,
                }
            }
        };
        events.on(kind, ProjectEntity::Goal, id, &outcome.title);
        Ok(())
    }

    /// Un follow-up diventa un'idea nell'inbox, portata dal task; niente se un
    /// elemento non chiuso ha gia' lo stesso titolo (normalizzato). Passa da
    /// `apply_one`, quindi dalle regole e dagli eventi di ogni altra aggiunta.
    fn add_follow_up(&mut self, text: &str, author: &ProjectAuthor, now: i64) -> Result<(), ValidationError> {
        let (title, body) = follow_up_fields(text);
        let key = normalized(&title);
        if self.backlog.iter().any(|b| b.state != BacklogState::Closed && normalized(&b.title) == key) {
            return Ok(());
        }
        let op = ProjectOp::CreateBacklogItem {
            id: id_from_title(&title, &|id| self.backlog.iter().any(|b| b.id == id)),
            kind: BacklogKind::Idea,
            title,
            body,
            goal: None,
            state: None,
        };
        let applied = apply_one(self, &op, author, &TaskLinks::default(), now)?;
        *self = applied.project;
        self.record(applied.events, now);
        Ok(())
    }
}

impl ProjectGoal {
    /// Il task `task_id` e' gia' registrato come completamento.
    pub(super) fn completed_by(&self, task_id: &str) -> bool {
        self.completions.iter().any(|c| c.task_id == task_id)
    }

    /// Aggiunge il completamento; uno dello stesso task (ripartito e concluso di
    /// nuovo) lo sostituisce, cosi' un task conta una volta sola.
    fn add_completion(&mut self, completion: GoalCompletion) {
        self.completions.retain(|c| c.task_id != completion.task_id);
        self.completions.push(completion);
        let excess = self.completions.len().saturating_sub(GOAL_COMPLETIONS_MAX);
        self.completions.drain(..excess);
    }
}

/// Titolo e corpo dell'elemento di backlog di un follow-up: il titolo e' il
/// testo su una riga, accorciato a `TITLE_MAX`; se si accorcia, il testo intero
/// va nel corpo.
fn follow_up_fields(text: &str) -> (String, String) {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= TITLE_MAX {
        (line, String::new())
    } else {
        (clip_with_ellipsis(&line, TITLE_MAX - 1), text.trim().to_string())
    }
}

/// Il titolo per il confronto dei doppioni: minuscolo, spazi compattati.
fn normalized(title: &str) -> String {
    title.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests;
