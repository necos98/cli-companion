//! La coda di un workspace ridotta a cio' che si manda su Telegram: titoli e conteggi.

use crate::board::{BoardView, TaskStatus, TaskView};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceOverview {
    pub name: String,
    pub paused: bool,
    /// Fuori dalle fasce orarie: la coda non avvia task.
    pub off_hours: bool,
    /// Titoli dei task in corso che non aspettano l'utente.
    pub running: Vec<String>,
    /// Titoli dei task in corso fermi su una domanda o un permesso.
    pub waiting: Vec<String>,
    pub queued: Vec<String>,
    pub standby: Vec<String>,
    pub failed: usize,
    /// Proposte che aspettano una decisione.
    pub proposals: usize,
}

impl WorkspaceOverview {
    /// `project_proposals`: quelle del Progetto, che la board non conosce.
    pub fn new(name: String, view: &BoardView, project_proposals: usize) -> Self {
        let titles = |keep: &dyn Fn(&TaskView) -> bool| -> Vec<String> {
            view.tasks.iter().filter(|t| keep(t)).map(|t| t.task.title.clone()).collect()
        };
        let in_status = |status: TaskStatus| titles(&|t| t.task.status() == status);
        let is_running = |t: &TaskView| t.task.status() == TaskStatus::Running;
        Self {
            name,
            paused: view.paused,
            off_hours: view.schedule_blocked,
            running: titles(&|t| is_running(t) && !needs_user(t)),
            waiting: titles(&|t| is_running(t) && needs_user(t)),
            queued: in_status(TaskStatus::Queued),
            standby: in_status(TaskStatus::Standby),
            failed: view.tasks.iter().filter(|t| t.task.status() == TaskStatus::Failed).count(),
            proposals: view.proposals.len() + view.settings_proposals.len() + project_proposals,
        }
    }

    /// Nulla in corso, in attesa o da decidere.
    pub fn is_idle(&self) -> bool {
        self.running.is_empty()
            && self.waiting.is_empty()
            && self.queued.is_empty()
            && self.failed == 0
            && self.proposals == 0
    }
}

fn needs_user(task: &TaskView) -> bool {
    task.attention || task.question.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, FailReason, TaskState, WorkerActivity};
    use crate::telegram::testing::{board_view, failed, live, put_task};

    #[test]
    fn tasks_are_grouped_by_what_they_wait_for() {
        let mut board = Board::new("ws-1");
        put_task(&mut board, "a", live(WorkerActivity::Running));
        put_task(&mut board, "b", live(WorkerActivity::NeedsInput));
        put_task(&mut board, "c", TaskState::default());
        put_task(&mut board, "d", TaskState::of(TaskStatus::Standby));
        put_task(&mut board, "e", failed(1, FailReason::WorkerFailed));
        put_task(&mut board, "f", TaskState::of(TaskStatus::Done));
        let overview = WorkspaceOverview::new("Alfa".into(), &board_view(&board), 2);
        let expected = WorkspaceOverview {
            name: "Alfa".into(),
            running: vec!["Titolo a".into()],
            waiting: vec!["Titolo b".into()],
            queued: vec!["Titolo c".into()],
            standby: vec!["Titolo d".into()],
            failed: 1,
            proposals: 2,
            ..WorkspaceOverview::default()
        };
        assert_eq!(overview, expected);
        assert!(!overview.is_idle());
        assert!(WorkspaceOverview::new("Beta".into(), &board_view(&Board::new("ws-2")), 0).is_idle());
    }
}
