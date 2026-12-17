//! Il collegamento tra obiettivi e task: un task della board puo' portare il
//! `goal` a cui contribuisce. La board resta l'unica fonte dei task in corso; il
//! progetto riceve dal chiamante quelli collegati (`TaskLinks`) e li usa per il
//! progresso, per il dettaglio di un obiettivo e per la regola di rimozione. I
//! task conclusi `done` li ricorda l'obiettivo stesso (`completions`, vedi
//! `outcomes`): la board li archivia e non li rilegge.
//! Qui anche la regola di chi puo' ricevere un task: un obiettivo aperto.

use super::model::{GoalState, Project, ProjectGoal};
use crate::board::TaskStatus;
use crate::validate::{ErrorCode, ValidationError};
use serde::Serialize;
use std::collections::HashMap;

/// Un task della board collegato a un obiettivo, come lo vede il progetto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkedTask {
    pub id: String,
    pub title: String,
    pub status: TaskStatus,
    /// Riassunto breve dell'ultimo report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub goal: String,
}

impl LinkedTask {
    /// In coda, in stand-by o in corso: non ancora concluso (`done` o `failed`).
    fn is_open(&self) -> bool {
        self.status.is_waiting() || self.status == TaskStatus::Running
    }
}

/// Task collegati fatti e totali.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// I task collegati, raggruppati per obiettivo nell'ordine in cui arrivano
/// (quello della coda). Vuoto = nessun task collegato.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskLinks {
    by_goal: HashMap<String, Vec<LinkedTask>>,
}

impl TaskLinks {
    pub fn new(tasks: impl IntoIterator<Item = LinkedTask>) -> Self {
        let mut by_goal: HashMap<String, Vec<LinkedTask>> = HashMap::new();
        for task in tasks {
            by_goal.entry(task.goal.clone()).or_default().push(task);
        }
        Self { by_goal }
    }

    /// I task collegati all'obiettivo `goal`.
    pub fn of_goal(&self, goal: &str) -> &[LinkedTask] {
        self.by_goal.get(goal).map_or(&[], Vec::as_slice)
    }

    pub fn has_tasks(&self, goal: &str) -> bool {
        !self.of_goal(goal).is_empty()
    }

    /// Progresso complessivo degli obiettivi `goals`: fatti sono i
    /// completamenti registrati, totali quelli piu' i task collegati della board
    /// non ancora conclusi. Un task fallito non conta finche' non riparte; uno
    /// gia' registrato e ripartito non conta due volte.
    pub fn progress<'a>(&self, goals: impl IntoIterator<Item = &'a ProjectGoal>) -> Progress {
        let mut progress = Progress::default();
        for goal in goals {
            let open = self.of_goal(&goal.id).iter().filter(|t| t.is_open() && !goal.completed_by(&t.id)).count();
            progress.done += goal.completions.len();
            progress.total += goal.completions.len() + open;
        }
        progress
    }
}

impl Project {
    /// Un task si collega solo a un obiettivo che esiste ed e' aperto: uno
    /// chiuso o abbandonato non riceve lavoro nuovo.
    pub fn check_task_goal(&self, id: &str) -> Result<(), ValidationError> {
        let goal = self
            .goals
            .iter()
            .find(|g| g.id == id)
            .ok_or_else(|| ValidationError::new(ErrorCode::ProjectGoalNotFound).value(id))?;
        if goal.state != GoalState::Open {
            return Err(ValidationError::new(ErrorCode::ProjectGoalNotOpen).value(id));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::project::model::GoalCompletion;

    /// Un task collegato di prova (anche per i test della vista per l'agente).
    pub(crate) fn linked(id: &str, goal: &str, status: TaskStatus) -> LinkedTask {
        LinkedTask { id: id.into(), title: format!("Task {id}"), status, summary: None, goal: goal.into() }
    }

    fn goal(id: &str, state: GoalState) -> ProjectGoal {
        ProjectGoal {
            id: id.into(),
            title: id.into(),
            description: String::new(),
            milestone: None,
            state,
            completions: Vec::new(),
            unsuccessful_tasks: Vec::new(),
        }
    }

    fn completion(task_id: &str) -> GoalCompletion {
        GoalCompletion { task_id: task_id.into(), title: task_id.into(), summary: String::new(), at: 1 }
    }

    #[test]
    fn tasks_are_grouped_by_goal_in_queue_order() {
        let links = TaskLinks::new([
            linked("t1", "g1", TaskStatus::Done),
            linked("t2", "g2", TaskStatus::Queued),
            linked("t3", "g1", TaskStatus::Failed),
        ]);
        let ids: Vec<&str> = links.of_goal("g1").iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["t1", "t3"]);
        assert!(links.has_tasks("g2") && !links.has_tasks("g9"));
    }

    #[test]
    fn progress_counts_recorded_completions_plus_open_board_tasks() {
        let mut g1 = goal("g1", GoalState::Open);
        // `t1` registrato e ancora nella board, `t0` registrato e gia' archiviato.
        g1.completions = vec![completion("t0"), completion("t1")];
        let mut g2 = goal("g2", GoalState::Open);
        // Registrato e poi ripartito: non conta due volte.
        g2.completions = vec![completion("t5")];
        let links = TaskLinks::new([
            linked("t1", "g1", TaskStatus::Done),
            linked("t2", "g1", TaskStatus::Queued),
            linked("t3", "g1", TaskStatus::Running),
            linked("t4", "g1", TaskStatus::Failed),
            linked("t5", "g2", TaskStatus::Running),
            linked("t6", "g2", TaskStatus::Done),
        ]);
        assert_eq!(links.progress([&g1]), Progress { done: 2, total: 4 });
        assert_eq!(links.progress([&g2]), Progress { done: 1, total: 1 }, "a done task never recorded is not counted");
        assert_eq!(links.progress([&g1, &g2]), Progress { done: 3, total: 5 });
        assert_eq!(TaskLinks::default().progress([&g1]), Progress { done: 2, total: 2 }, "survives archiving");
        assert_eq!(TaskLinks::default().progress([&goal("g9", GoalState::Open)]), Progress::default());
    }

    #[test]
    fn only_an_existing_open_goal_takes_tasks() {
        let project = Project {
            goals: vec![goal("g1", GoalState::Open), goal("g2", GoalState::Done), goal("g3", GoalState::Dropped)],
            ..Project::default()
        };
        assert_eq!(project.check_task_goal("g1"), Ok(()));
        for closed in ["g2", "g3"] {
            let e = project.check_task_goal(closed).unwrap_err();
            assert_eq!(e.message_en(), format!("goal {closed} is not open: link tasks only to open goals"));
        }
        assert_eq!(project.check_task_goal("g9").unwrap_err().message_en(), "goal not found: g9");
    }
}
