//! L'esecuzione di un'azione scelta da un pulsante o scritta dall'utente. Prima si
//! rilegge lo stato: se l'oggetto e' gia' deciso o cambiato non si fa nulla e lo si
//! dice. Chi agisce e' l'app, con le funzioni della sua interfaccia.

use super::action::{Action, ProposalChoice, ProposalRef};
use super::log::{ActionKind, ActionOutcome};
use super::offers::{self, Draft};
use super::session_actions;
use super::sessions::SessionStep;
use super::texts;
use crate::automation::{AnswerError, QuestionRef};
use crate::board::{Proposal, SettingsProposalView, TaskAction, TaskRef, TaskView};
use crate::chat::RemoteDecision;
use crate::telegram::message::Message;
use crate::telegram::port::{AppPort, WorkspaceBoard};

/// Il prossimo testo dell'utente risponde a questa domanda.
pub struct AnswerNext {
    pub question: QuestionRef,
    /// Era gia' chiusa, e l'utente lo legge.
    pub closed: bool,
}

/// Cosa resta da fare dopo un'azione.
#[derive(Default)]
pub struct Performed {
    /// Cosa rispondere; `None` quando l'esito arriva da solo (permessi).
    pub reply: Option<Draft>,
    /// Cosa scrivere nel registro.
    pub record: Option<(ActionKind, ActionOutcome)>,
    pub answer_next: Option<AnswerNext>,
    /// Cosa cambia per la chat con le sessioni.
    pub session: Option<SessionStep>,
}

impl Performed {
    pub fn reply(draft: impl Into<Draft>) -> Self {
        Self { reply: Some(draft.into()), ..Self::default() }
    }

    pub fn recorded(kind: ActionKind, outcome: ActionOutcome, draft: impl Into<Draft>) -> Self {
        Self { record: Some((kind, outcome)), ..Self::reply(draft) }
    }

    /// L'app ha eseguito o rifiutato. Il motivo del rifiuto puo' nominare file del PC: resta nel log.
    fn attempted(kind: ActionKind, result: Result<(), String>, done: Message) -> Self {
        match result {
            Ok(()) => Self::recorded(kind, ActionOutcome::Done, done),
            Err(error) => {
                log::warn!("telegram: azione {kind:?} rifiutata dall'app: {error}");
                Self::recorded(kind, ActionOutcome::Refused, texts::refused())
            }
        }
    }
}

pub fn perform(app: &dyn AppPort, action: Action) -> Performed {
    match action {
        Action::Permission { tab_id, id, decision } => permission(app, &tab_id, &id, decision),
        Action::Answer { question, text } => answer(app, &question, &text),
        Action::WriteAnswer(question) => write_answer(app, question),
        Action::ShowProposal(proposal) => Performed::reply(match find_proposal(app, &proposal) {
            Some((board, found)) => offers::proposal_details(&board, &found),
            None => texts::already_decided().into(),
        }),
        Action::DecideProposal { proposal, seen, choice } => decide_proposal(app, &proposal, &seen, choice),
        Action::ShowSettings(proposal) => Performed::reply(match find_settings(app, &proposal) {
            Some((board, found)) => offers::settings_details(&board, &found),
            None => texts::already_decided().into(),
        }),
        Action::DecideSettings { proposal, seen, accept } => decide_settings(app, &proposal, &seen, accept),
        Action::Retry { task, attempt } => act_on_task(app, &task, attempt, TaskAction::Retry),
        Action::AskStop { task, attempt } => Performed::reply(match find_task(app, &task, attempt, TaskAction::Stop) {
            Ok((board, found)) => offers::confirm_stop(&board.name, &found, &task),
            Err(changed) => changed.into(),
        }),
        Action::Stop { task, attempt } => act_on_task(app, &task, attempt, TaskAction::Stop),
        Action::KeepRunning(_) => Performed::reply(texts::not_stopped()),
        Action::PauseQueue { workspace_id, paused } => pause_queue(app, &workspace_id, paused),
        Action::ChooseSession(tab_id) => session_actions::choose(app, &tab_id),
        Action::WriteToSession { tab_id, text } => session_actions::write(app, &tab_id, &text),
        Action::InterruptSession(tab_id) => session_actions::interrupt(app, &tab_id),
        Action::DropText => Performed::reply(texts::text_dropped()),
    }
}

/// L'esito lo scrive chi segue la richiesta (`permissions`), da qualunque parte arrivi la decisione.
fn permission(app: &dyn AppPort, tab_id: &str, id: &str, decision: RemoteDecision) -> Performed {
    let kind = match decision {
        RemoteDecision::AllowOnce => ActionKind::AllowPermission,
        RemoteDecision::Deny => ActionKind::DenyPermission,
    };
    let applied = app.decide_permission(tab_id, id, decision);
    let outcome = if applied { ActionOutcome::Done } else { ActionOutcome::Outdated };
    Performed { record: Some((kind, outcome)), ..Performed::default() }
}

// --- domande ---

/// La domanda ancora aperta, col suo task.
pub fn find_question(app: &dyn AppPort, question: &QuestionRef) -> Option<(WorkspaceBoard, TaskView)> {
    let board = app.board(&question.workspace_id)?;
    let task = board.view.tasks.iter().find(|t| t.task.id == question.task_id)?.clone();
    let open = task.question.as_ref().is_some_and(|q| q.id == question.question_id);
    open.then_some((board, task))
}

fn write_answer(app: &dyn AppPort, question: QuestionRef) -> Performed {
    let found = find_question(app, &question);
    let closed = found.is_none();
    let reply = match found {
        Some((_, task)) => texts::write_the_answer(&task.task.title),
        None => texts::question_closed(),
    };
    // Anche se la domanda e' chiusa: chi ha gia' scritto la risposta non lo sapeva, e quel
    // testo non e' per la sessione.
    Performed { answer_next: Some(AnswerNext { question, closed }), ..Performed::reply(reply) }
}

fn answer(app: &dyn AppPort, question: &QuestionRef, text: &str) -> Performed {
    let kind = ActionKind::AnswerQuestion;
    let Some((board, task)) = find_question(app, question) else {
        return Performed::recorded(kind, ActionOutcome::Outdated, texts::question_closed());
    };
    let title = &task.task.title;
    let error = match app.answer(question, text) {
        Ok(()) => return Performed::recorded(kind, ActionOutcome::Done, texts::answered(&board.name, title, text)),
        Err(error) => error,
    };
    if let AnswerError::Terminal(reason) = &error {
        log::warn!("telegram: risposta non scritta nel terminale: {reason}");
    }
    match error {
        AnswerError::Closed => Performed::recorded(kind, ActionOutcome::Outdated, texts::question_closed()),
        // Il testo e' gia' nel terminale: riproporre i pulsanti lo scriverebbe due volte.
        AnswerError::NotSubmitted => Performed::recorded(kind, ActionOutcome::Refused, texts::answer_not_submitted()),
        error => {
            let asked = task.question.as_ref().map(|q| q.text.as_str()).unwrap_or_default();
            let message = texts::answer_refused(&error, &board.name, title, asked);
            let again = offers::question(message, &question.workspace_id, &task);
            Performed::recorded(kind, ActionOutcome::Refused, again)
        }
    }
}

// --- proposte ---

fn find_proposal(app: &dyn AppPort, about: &ProposalRef) -> Option<(WorkspaceBoard, Proposal)> {
    let board = app.board(&about.workspace_id)?;
    let found = board.view.proposals.iter().find(|p| p.id == about.id)?.clone();
    Some((board, found))
}

fn find_settings(app: &dyn AppPort, about: &ProposalRef) -> Option<(WorkspaceBoard, SettingsProposalView)> {
    let board = app.board(&about.workspace_id)?;
    let found = board.view.settings_proposals.iter().find(|p| p.proposal.id == about.id)?.clone();
    Some((board, found))
}

fn decide_proposal(app: &dyn AppPort, about: &ProposalRef, seen: &str, choice: ProposalChoice) -> Performed {
    let (kind, accept, standby) = match choice {
        ProposalChoice::Accept => (ActionKind::AcceptProposal, true, false),
        ProposalChoice::AcceptStandby => (ActionKind::AcceptProposalStandby, true, true),
        ProposalChoice::Discard => (ActionKind::DiscardProposal, false, false),
    };
    let Some((board, proposal)) = find_proposal(app, about) else {
        return Performed::recorded(kind, ActionOutcome::Outdated, texts::already_decided());
    };
    if offers::fingerprint(&proposal) != seen {
        // Un agente l'ha riscritta: si decide su cio' che si legge, non su cio' che era.
        let mut draft = offers::proposal_details(&board, &proposal);
        draft.message = texts::changed_meanwhile().append(draft.message);
        return Performed::recorded(kind, ActionOutcome::Outdated, draft);
    }
    let result = app.decide_proposal(&about.workspace_id, &about.id, accept, standby);
    Performed::attempted(kind, result, texts::proposal_decided(&board.name, &proposal, choice))
}

fn decide_settings(app: &dyn AppPort, about: &ProposalRef, seen: &str, accept: bool) -> Performed {
    let kind = if accept { ActionKind::AcceptSettings } else { ActionKind::DiscardSettings };
    let Some((board, proposal)) = find_settings(app, about) else {
        return Performed::recorded(kind, ActionOutcome::Outdated, texts::already_decided());
    };
    // I campi sensibili si ricontrollano qui: un pulsante non basta ad approvarli.
    let forbidden = accept && !offers::can_accept_settings(&proposal);
    if forbidden || offers::settings_fingerprint(&proposal) != seen {
        let mut draft = offers::settings_details(&board, &proposal);
        draft.message = texts::changed_meanwhile().append(draft.message);
        return Performed::recorded(kind, ActionOutcome::Outdated, draft);
    }
    let result = app.decide_settings(&about.workspace_id, &about.id, accept);
    Performed::attempted(kind, result, texts::settings_decided(&board.name, accept))
}

// --- task e code ---

/// Il task, se e' ancora al tentativo `attempt` e l'azione gli si puo' applicare;
/// altrimenti il messaggio che dice com'e' adesso.
fn find_task(
    app: &dyn AppPort,
    about: &TaskRef,
    attempt: u32,
    action: TaskAction,
) -> Result<(WorkspaceBoard, TaskView), Message> {
    let board = app.board(&about.workspace_id).ok_or_else(texts::task_gone)?;
    let task = board.view.tasks.iter().find(|t| t.task.id == about.task_id).cloned().ok_or_else(texts::task_gone)?;
    if task.task.attempts() == attempt && task.allowed_actions.contains(&action) {
        Ok((board, task))
    } else {
        Err(texts::task_changed(&board.name, &task.task.title, task.task.status()))
    }
}

fn act_on_task(app: &dyn AppPort, about: &TaskRef, attempt: u32, action: TaskAction) -> Performed {
    let stopping = action == TaskAction::Stop;
    let kind = if stopping { ActionKind::StopTask } else { ActionKind::RetryTask };
    match find_task(app, about, attempt, action) {
        Ok((board, task)) => {
            let done = texts::task_acted(&board.name, &task.task.title, stopping);
            Performed::attempted(kind, app.act_on_task(about, action), done)
        }
        Err(changed) => Performed::recorded(kind, ActionOutcome::Outdated, changed),
    }
}

fn pause_queue(app: &dyn AppPort, workspace_id: &str, paused: bool) -> Performed {
    let kind = if paused { ActionKind::PauseQueue } else { ActionKind::ResumeQueue };
    match app.board(workspace_id) {
        None => Performed::recorded(kind, ActionOutcome::Outdated, texts::workspace_gone()),
        Some(board) if board.view.paused == paused => {
            Performed::recorded(kind, ActionOutcome::Outdated, texts::queue_already(&board.name, paused))
        }
        Some(board) => {
            let result = app.set_paused(workspace_id, paused);
            Performed::attempted(kind, result, texts::queue_paused(&board.name, paused))
        }
    }
}
