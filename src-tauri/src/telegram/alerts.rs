//! Gli avvisi ricavati dalla board di un workspace (puro). Una vista della board e'
//! una fotografia: si confrontano i fatti che contiene con quelli della precedente e
//! si avvisa solo dei nuovi. All'avvio dell'app la prima fotografia di ogni board fa
//! da base, cosi' cio' che c'era gia' prima di un riavvio non si ripete.

use super::settings::TelegramAlerts;
use crate::board::{BoardView, FailReason, Proposal, SettingsProposalView, Task, TaskStatus, TaskView, WorkerStatus};
use std::collections::{HashMap, HashSet};

/// Stato del report di un task consegnato (`TaskReport::status`).
const REPORT_COMPLETED: &str = "completed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alert<'a> {
    TaskDone {
        title: &'a str,
        summary: &'a str,
    },
    TaskFailed {
        title: &'a str,
        reason: &'a str,
    },
    Question {
        title: &'a str,
        text: &'a str,
    },
    /// Il worker aspetta una risposta a una richiesta di permesso.
    Permission {
        title: &'a str,
    },
    /// Il worker ha finito il turno senza consegnare.
    Stopped {
        title: &'a str,
    },
    Proposal {
        titles: Vec<&'a str>,
    },
    /// Modifiche proposte alle impostazioni del workspace.
    SettingsProposal {
        reason: &'a str,
    },
    /// Modifiche proposte al Progetto.
    ProjectProposal {
        reason: &'a str,
    },
}

/// Cio' che un avviso riguarda, per offrire le scelte possibili.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About<'a> {
    /// Il task con la domanda in attesa.
    Question(&'a TaskView),
    Failure(&'a TaskView),
    Proposal(&'a Proposal),
    Settings(&'a SettingsProposalView),
    /// Non si decide nulla da qui.
    Nothing,
}

/// Una novita' della board: cosa dire e cosa riguarda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News<'a> {
    pub alert: Alert<'a>,
    pub about: About<'a>,
}

impl Alert<'_> {
    pub fn enabled_in(&self, choices: &TelegramAlerts) -> bool {
        match self {
            Self::TaskDone { .. } => choices.task_done,
            Self::TaskFailed { .. } => choices.task_failed,
            Self::Question { .. } => choices.question,
            Self::Permission { .. } | Self::Stopped { .. } => choices.waiting,
            Self::Proposal { .. } | Self::SettingsProposal { .. } | Self::ProjectProposal { .. } => choices.proposal,
        }
    }
}

/// L'identita' di un fatto: lo stesso fatto in due fotografie ha la stessa chiave.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Fact {
    Done { task: String, at: i64 },
    Failed { task: String, at: i64 },
    Question { task: String, question: String },
    Waiting { task: String, attempt: u32, permission: bool },
    Proposal(String),
    SettingsProposal(String),
}

/// I fatti dell'ultima vista di ogni board.
#[derive(Debug, Default)]
pub struct AlertTracker(HashMap<String, HashSet<Fact>>);

impl AlertTracker {
    /// Registra la vista e restituisce cio' che prima non c'era.
    pub fn observe<'a>(&mut self, view: &'a BoardView) -> Vec<News<'a>> {
        let known = self.0.remove(&view.workspace_id).unwrap_or_default();
        let facts = facts(view);
        let mut now = HashSet::with_capacity(facts.len());
        let mut news = Vec::new();
        for (fact, alert, about) in facts {
            if !known.contains(&fact) {
                news.push(News { alert, about });
            }
            now.insert(fact);
        }
        if !now.is_empty() {
            self.0.insert(view.workspace_id.clone(), now);
        }
        news
    }
}

fn facts(view: &BoardView) -> Vec<(Fact, Alert<'_>, About<'_>)> {
    let tasks = view.tasks.iter().filter_map(|task| {
        let (fact, alert) = task_fact(task)?;
        let about = match alert {
            Alert::Question { .. } => About::Question(task),
            Alert::TaskFailed { .. } => About::Failure(task),
            _ => About::Nothing,
        };
        Some((fact, alert, about))
    });
    let proposals = view.proposals.iter().map(|p| {
        let titles = p.tasks.iter().map(|t| t.title.as_str()).collect();
        (Fact::Proposal(p.id.clone()), Alert::Proposal { titles }, About::Proposal(p))
    });
    let settings = view.settings_proposals.iter().map(|p| {
        let alert = Alert::SettingsProposal { reason: &p.proposal.reason };
        (Fact::SettingsProposal(p.proposal.id.clone()), alert, About::Settings(p))
    });
    tasks.chain(proposals).chain(settings).collect()
}

fn task_fact(view: &TaskView) -> Option<(Fact, Alert<'_>)> {
    match view.task.status() {
        TaskStatus::Done => done_fact(&view.task),
        TaskStatus::Failed => failed_fact(&view.task),
        TaskStatus::Running => running_fact(view),
        TaskStatus::Queued | TaskStatus::Standby => None,
    }
}

/// Solo un task consegnato dal worker: "Segna come fatto" lo decide l'utente.
fn done_fact(task: &Task) -> Option<(Fact, Alert<'_>)> {
    let report = task.report().filter(|r| r.status == REPORT_COMPLETED)?;
    let fact = Fact::Done { task: task.id.clone(), at: task.finished_at()? };
    Some((fact, Alert::TaskDone { title: &task.title, summary: &report.summary }))
}

/// Non un task fermato dall'utente o interrotto da un riavvio dell'app.
fn failed_fact(task: &Task) -> Option<(Fact, Alert<'_>)> {
    if matches!(task.fail_reason(), Some(FailReason::Stopped | FailReason::Interrupted)) {
        return None;
    }
    let reason = task.report().map(|r| r.summary.as_str()).or(task.note()).unwrap_or_default();
    let fact = Fact::Failed { task: task.id.clone(), at: task.finished_at()? };
    Some((fact, Alert::TaskFailed { title: &task.title, reason }))
}

fn running_fact(view: &TaskView) -> Option<(Fact, Alert<'_>)> {
    let task = &view.task;
    let waiting = |permission| Fact::Waiting { task: task.id.clone(), attempt: task.attempts(), permission };
    match (task.worker_status(), &view.question) {
        (Some(WorkerStatus::NeedsInput), _) => Some((waiting(true), Alert::Permission { title: &task.title })),
        (_, Some(question)) => {
            let fact = Fact::Question { task: task.id.clone(), question: question.id.clone() };
            Some((fact, Alert::Question { title: &task.title, text: &question.text }))
        }
        (Some(WorkerStatus::Idle), None) => Some((waiting(false), Alert::Stopped { title: &task.title })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, Proposal, SettingsProposal, TaskEvent, TaskReport, TaskSpec, TaskState, WorkerActivity};
    use crate::telegram::testing::{board_view, failed, finished, live, put_task};
    use crate::workspaces::SettingsPatch;

    fn report(status: &str, summary: &str) -> TaskReport {
        serde_json::from_value(serde_json::json!({ "status": status, "summary": summary })).unwrap()
    }

    /// Gli avvisi di ogni board della sequenza, come testo.
    fn news(tracker: &mut AlertTracker, board: &Board) -> Vec<String> {
        tracker.observe(&board_view(board)).iter().map(|news| format!("{:?}", news.alert)).collect()
    }

    #[test]
    fn a_task_is_announced_once_when_it_ends() {
        let (mut tracker, mut board) = (AlertTracker::default(), Board::new("ws-1"));
        put_task(&mut board, "a", live(WorkerActivity::Running));
        assert!(news(&mut tracker, &board).is_empty());
        put_task(&mut board, "a", TaskState::Done(finished(5, Some(report("completed", "fatto")))));
        assert_eq!(news(&mut tracker, &board), [r#"TaskDone { title: "Titolo a", summary: "fatto" }"#]);
        assert!(news(&mut tracker, &board).is_empty());
        // Un secondo tentativo finito dopo e' un fatto nuovo.
        put_task(&mut board, "a", failed(9, FailReason::WorkerExited));
        assert_eq!(news(&mut tracker, &board).len(), 1);
    }

    #[test]
    fn what_the_user_decided_is_not_announced() {
        let (mut tracker, mut board) = (AlertTracker::default(), Board::new("ws-1"));
        put_task(&mut board, "fermato", failed(1, FailReason::Stopped));
        put_task(&mut board, "interrotto", failed(1, FailReason::Interrupted));
        put_task(&mut board, "segnato-fatto", TaskState::Done(finished(1, Some(report("failed", "no")))));
        put_task(&mut board, "fatto-a-mano", TaskState::Done(finished(1, None)));
        put_task(&mut board, "in-coda", TaskState::default());
        assert!(news(&mut tracker, &board).is_empty());
    }

    #[test]
    fn the_reason_of_a_failure_is_the_report_or_the_note_of_the_app() {
        let (mut tracker, mut board) = (AlertTracker::default(), Board::new("ws-1"));
        put_task(&mut board, "a", failed(1, FailReason::StartFailed));
        board.tasks[0].set_note(Some("setup non riuscito"));
        assert!(news(&mut tracker, &board)[0].contains(r#"reason: "setup non riuscito""#));
        let mut with_report = failed(2, FailReason::WorkerFailed);
        if let TaskState::Failed { finished, .. } = &mut with_report {
            finished.report = Some(report("failed", "test rossi"));
        }
        put_task(&mut board, "a", with_report);
        assert!(news(&mut tracker, &board)[0].contains(r#"reason: "test rossi""#));
    }

    #[test]
    fn a_worker_that_waits_is_announced_at_every_new_wait() {
        let (mut tracker, mut board) = (AlertTracker::default(), Board::new("ws-1"));
        let mut step = |activity| {
            put_task(&mut board, "a", live(activity));
            news(&mut tracker, &board)
        };
        assert_eq!(step(WorkerActivity::NeedsInput), [r#"Permission { title: "Titolo a" }"#]);
        assert!(step(WorkerActivity::NeedsInput).is_empty());
        assert!(step(WorkerActivity::Running).is_empty());
        assert_eq!(step(WorkerActivity::NeedsInput).len(), 1, "un altro permesso");
        assert_eq!(step(WorkerActivity::Idle), [r#"Stopped { title: "Titolo a" }"#]);
    }

    #[test]
    fn a_question_is_announced_once_while_it_waits() {
        let (mut tracker, mut board) = (AlertTracker::default(), Board::new("ws-1"));
        put_task(&mut board, "a", live(WorkerActivity::Running));
        let asked = TaskEvent::QuestionAsked { session: "tab-1".into(), text: "Rosso o blu?".into(), options: vec![] };
        board.tasks[0].apply(asked, 3).unwrap();
        assert_eq!(news(&mut tracker, &board), [r#"Question { title: "Titolo a", text: "Rosso o blu?" }"#]);
        let question = board.tasks[0].questions()[0].clone();
        assert!(news(&mut tracker, &board).is_empty());
        let answered = TaskEvent::QuestionAnswered { session: "tab-1".into(), question_id: question.id };
        board.tasks[0].apply(answered, 4).unwrap();
        assert!(news(&mut tracker, &board).is_empty());
    }

    #[test]
    fn proposals_are_announced_and_boards_are_independent() {
        let (mut tracker, mut board) = (AlertTracker::default(), Board::new("ws-1"));
        let tasks = vec![TaskSpec { id: "x".into(), title: "Uno".into(), ..TaskSpec::default() }];
        let proposal = Proposal { id: "p-1".into(), source_tab: "tab".into(), source_task: None, created_at: 1, tasks };
        board.proposals.push(proposal);
        board.settings_proposals.push(SettingsProposal {
            id: "s-1".into(),
            source_tab: "tab".into(),
            created_at: 1,
            reason: "regole nuove".into(),
            patch: SettingsPatch::default(),
        });
        let expected = [r#"Proposal { titles: ["Uno"] }"#, r#"SettingsProposal { reason: "regole nuove" }"#];
        assert_eq!(news(&mut tracker, &board), expected);
        assert!(news(&mut tracker, &board).is_empty());
        board.workspace_id = "ws-2".into();
        assert_eq!(news(&mut tracker, &board).len(), 2);
    }

    #[test]
    fn every_alert_follows_its_choice() {
        let all_off =
            TelegramAlerts { task_done: false, task_failed: false, question: false, waiting: false, proposal: false };
        let cases = [
            (Alert::TaskDone { title: "", summary: "" }, TelegramAlerts { task_done: true, ..all_off }),
            (Alert::TaskFailed { title: "", reason: "" }, TelegramAlerts { task_failed: true, ..all_off }),
            (Alert::Question { title: "", text: "" }, TelegramAlerts { question: true, ..all_off }),
            (Alert::Permission { title: "" }, TelegramAlerts { waiting: true, ..all_off }),
            (Alert::Stopped { title: "" }, TelegramAlerts { waiting: true, ..all_off }),
            (Alert::Proposal { titles: vec![] }, TelegramAlerts { proposal: true, ..all_off }),
            (Alert::ProjectProposal { reason: "" }, TelegramAlerts { proposal: true, ..all_off }),
        ];
        for (alert, choice) in cases {
            assert!(alert.enabled_in(&choice) && !alert.enabled_in(&all_off), "{alert:?}");
        }
    }
}
