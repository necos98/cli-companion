//! Archivio dei task conclusi: la board tiene gli ultimi `MAX_FINISHED_KEPT`
//! task `done` e `failed`, i piu' vecchi escono (li scrive su disco chi
//! possiede il file, vedi `persist::archive_line`). Qui solo la scelta, pura.

use super::{Board, Task, TaskStatus, Verdict};
use std::collections::HashSet;

/// Task conclusi (`done` e `failed`) che restano sulla board.
pub const MAX_FINISHED_KEPT: usize = 200;

impl Board {
    /// Toglie dalla board i task conclusi piu' vecchi (per `finished_at`)
    /// oltre i `MAX_FINISHED_KEPT` piu' recenti e li ritorna dal piu' vecchio.
    /// Restano al loro posto i task con un worktree da pulire e quelli da cui
    /// task tolti spariscono dai `depends_on` degli altri.
    /// dipende un task non concluso o una proposta pendente. I riferimenti ai
    pub fn take_archivable(&mut self) -> Vec<Task> {
        let gone = self.archivable();
        if gone.is_empty() {
            return Vec::new();
        }
        let mut slots: Vec<Option<Task>> = std::mem::take(&mut self.tasks).into_iter().map(Some).collect();
        let archived: Vec<Task> = gone.iter().filter_map(|&i| slots[i].take()).collect();
        self.tasks = slots.into_iter().flatten().collect();
        let ids: HashSet<&str> = archived.iter().map(|t| t.id.as_str()).collect();
        for task in &mut self.tasks {
            task.depends_on.retain(|d| !ids.contains(d.as_str()));
        }
        for task in &archived {
            if let Some(record) = self
                .proposal_history
                .iter_mut()
                .rev()
                .find(|p| p.decided_at == task.created_at && p.task_ids.contains(&task.id))
            {
                let success = task.status() == TaskStatus::Done
                    && !task.report().is_some_and(|r| r.verdict == Some(Verdict::Issues) || r.status == "failed");
                let ids =
                    if success { &mut record.archived_task_ids } else { &mut record.archived_unsuccessful_task_ids };
                if !ids.contains(&task.id) {
                    ids.push(task.id.clone());
                }
            }
        }
        archived
    }

    /// Rimette in fondo i task che l'archivio ha rifiutato, se la
    /// board non li ha gia': non si perdono e non si duplicano.
    pub fn restore_archived(&mut self, tasks: Vec<Task>) {
        for t in tasks {
            if self.task(&t.id).is_none() {
                for record in self.proposal_history.iter_mut().filter(|p| p.decided_at == t.created_at) {
                    record.archived_task_ids.retain(|id| id != &t.id);
                    record.archived_unsuccessful_task_ids.retain(|id| id != &t.id);
                }
                self.tasks.push(t);
            }
        }
    }

    /// Indici dei task da archiviare, dal piu' vecchio.
    fn archivable(&self) -> Vec<usize> {
        let mut finished: Vec<(i64, usize)> =
            self.tasks.iter().enumerate().filter_map(|(i, t)| Some((t.finished_at()?, i))).collect();
        let Some(surplus) = finished.len().checked_sub(MAX_FINISHED_KEPT).filter(|n| *n > 0) else {
            return Vec::new();
        };
        finished.sort_unstable();
        let needed = self.needed_ids();
        finished[..surplus]
            .iter()
            .map(|&(_, i)| i)
            .filter(|&i| self.tasks[i].worktree.is_none() && !needed.contains(self.tasks[i].id.as_str()))
            .collect()
    }

    /// Id da cui dipende ancora qualcosa: un task non `done` o una proposta pendente.
    fn needed_ids(&self) -> HashSet<&str> {
        let from_tasks = self.tasks.iter().filter(|t| t.status() != TaskStatus::Done).flat_map(|t| &t.depends_on);
        let from_proposals = self.proposals.iter().flat_map(|p| &p.tasks).flat_map(|s| &s.depends_on);
        from_tasks.chain(from_proposals).map(String::as_str).collect()
    }
}

#[cfg(test)]
mod tests;
