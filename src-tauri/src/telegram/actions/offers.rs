//! I messaggi con pulsanti (puro): cosa si puo' decidere da qui e quali scelte si
//! offrono. Ogni scelta porta con se' com'era l'oggetto quando la si e' offerta.

use super::action::{Action, Choice, ProposalChoice, ProposalRef};
use super::texts;
use crate::automation::QuestionRef;
use crate::board::{Proposal, SettingsProposalView, TaskAction, TaskRef, TaskStatus, TaskView};
use crate::telegram::alerts::Alert;
use crate::telegram::message::Message;
use crate::telegram::port::WorkspaceBoard;
use crate::telegram::texts::alert as alert_text;
use crate::validate::clip_with_ellipsis;
use serde::Serialize;
use sha2::{Digest, Sha256};

const MINUTE_MS: i64 = 60 * 1000;
/// Una decisione puo' aspettare: prima di eseguirla si ricontrolla tutto.
const DECISION_TTL_MS: i64 = 24 * 60 * MINUTE_MS;
/// I pulsanti della coda invecchiano con l'elenco che li accompagna.
const QUEUE_TTL_MS: i64 = 60 * MINUTE_MS;
/// Una conferma vale solo per chi l'ha appena chiesta.
const CONFIRM_TTL_MS: i64 = 2 * MINUTE_MS;
/// Caratteri di un pulsante: oltre, il telefono taglia da se'.
const LABEL_MAX: usize = 60;
/// Pulsanti sotto la coda, al massimo.
const QUEUE_CHOICES_MAX: usize = 30;

/// Un messaggio con le sue scelte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub message: Message,
    pub rows: Vec<Vec<Choice>>,
    /// Le scelte sono alternative: usarne una le consuma tutte e l'esito prende il
    /// posto del messaggio.
    pub exclusive: bool,
    pub ttl_ms: i64,
}

impl From<Message> for Draft {
    fn from(message: Message) -> Self {
        Self { message, ..Self::default() }
    }
}

impl Draft {
    /// Scelte alternative, una per riga.
    pub fn decision(message: Message, choices: Vec<Choice>, ttl_ms: i64) -> Self {
        Self { message, rows: one_per_row(choices), exclusive: true, ttl_ms }
    }
}

pub(super) fn one_per_row(choices: Vec<Choice>) -> Vec<Vec<Choice>> {
    choices.into_iter().map(|choice| vec![choice]).collect()
}

pub(super) fn label(icon: &str, text: &str) -> String {
    format!("{icon} {}", clip_with_ellipsis(text.trim(), LABEL_MAX))
}

/// L'impronta di cio' che l'utente ha visto.
pub fn fingerprint(shown: &impl Serialize) -> String {
    let content = serde_json::to_vec(shown).unwrap_or_default();
    Sha256::digest(content).iter().map(|byte| format!("{byte:02x}")).collect()
}

// --- domande ---

/// La domanda in attesa del task.
pub fn question_ref(workspace_id: &str, task: &TaskView) -> Option<QuestionRef> {
    let question = task.question.as_ref()?;
    Some(QuestionRef {
        workspace_id: workspace_id.to_string(),
        task_id: task.task.id.clone(),
        question_id: question.id.clone(),
    })
}

/// L'ultima domanda elencata da `waiting`.
pub fn last_question(boards: &[WorkspaceBoard]) -> Option<QuestionRef> {
    boards.iter().rev().find_map(|board| {
        let tasks = board.view.tasks.iter().rev();
        tasks.filter_map(|task| question_ref(&board.view.workspace_id, task)).next()
    })
}

/// La domanda in attesa del task, con le risposte suggerite.
pub fn question(message: Message, workspace_id: &str, task: &TaskView) -> Draft {
    let (Some(question), Some(about)) = (&task.question, question_ref(workspace_id, task)) else {
        return message.into();
    };
    let suggested = question
        .options
        .iter()
        .map(|option| Choice::new(option.as_str(), Action::Answer { question: about.clone(), text: option.clone() }));
    let write = Choice::new("✍️ Scrivi la risposta", Action::WriteAnswer(about.clone()));
    Draft::decision(message, suggested.chain([write]).collect(), DECISION_TTL_MS)
}

// --- proposte ---

/// Porta al dettaglio: non decide nulla, quindi resta disponibile anche dopo una decisione.
fn details(message: Message, action: Action) -> Draft {
    Draft {
        message,
        rows: vec![vec![Choice::new("🔎 Vedi il dettaglio", action)]],
        exclusive: false,
        ttl_ms: DECISION_TTL_MS,
    }
}

pub fn proposal_notice(message: Message, workspace_id: &str, proposal: &Proposal) -> Draft {
    details(message, Action::ShowProposal(proposal_ref(workspace_id, &proposal.id)))
}

pub fn settings_notice(message: Message, workspace_id: &str, proposal: &SettingsProposalView) -> Draft {
    details(message, Action::ShowSettings(proposal_ref(workspace_id, &proposal.proposal.id)))
}

fn proposal_ref(workspace_id: &str, id: &str) -> ProposalRef {
    ProposalRef { workspace_id: workspace_id.to_string(), id: id.to_string() }
}

pub fn proposal_details(board: &WorkspaceBoard, proposal: &Proposal) -> Draft {
    let (about, seen) = (proposal_ref(&board.view.workspace_id, &proposal.id), fingerprint(proposal));
    let decide = |label: &str, choice| {
        Choice::new(label, Action::DecideProposal { proposal: about.clone(), seen: seen.clone(), choice })
    };
    let choices = vec![
        decide("✅ Accetta", ProposalChoice::Accept),
        decide("⏸ Accetta in stand-by", ProposalChoice::AcceptStandby),
        decide("🗑 Scarta", ProposalChoice::Discard),
    ];
    Draft::decision(texts::proposal_details(&board.name, proposal), choices, DECISION_TTL_MS)
}

/// Da Telegram si approvano solo impostazioni che non toccano permessi, regole o
/// comandi. Le regole dei worker non sono fra i campi sensibili dell'app, ma qui non
/// c'e' il confronto completo da rileggere.
pub fn can_accept_settings(proposal: &SettingsProposalView) -> bool {
    proposal.sensitive.is_empty() && proposal.proposal.patch.worker_rules.is_none()
}

pub fn settings_details(board: &WorkspaceBoard, proposal: &SettingsProposalView) -> Draft {
    let changes = texts::settings_changes(proposal);
    let acceptable = can_accept_settings(proposal) && changes.complete;
    let message = texts::settings_details(&board.name, proposal, &changes, acceptable);
    let (about, seen) = (proposal_ref(&board.view.workspace_id, &proposal.proposal.id), settings_fingerprint(proposal));
    let decide = |label: &str, accept| {
        Choice::new(label, Action::DecideSettings { proposal: about.clone(), seen: seen.clone(), accept })
    };
    let mut choices = Vec::new();
    if acceptable {
        choices.push(decide("✅ Approva", true));
    }
    choices.push(decide("🗑 Scarta", false));
    Draft::decision(message, choices, DECISION_TTL_MS)
}

/// Comprende i valori attuali: se cambiano, il confronto mostrato non vale piu'.
pub fn settings_fingerprint(proposal: &SettingsProposalView) -> String {
    fingerprint(&(&proposal.proposal, &proposal.current))
}

// --- task e code ---

fn task_ref(workspace_id: &str, task: &TaskView) -> TaskRef {
    TaskRef::new(workspace_id, &task.task.id)
}

pub fn failed_task(message: Message, workspace_id: &str, task: &TaskView) -> Draft {
    match retry(workspace_id, task, "🔁 Riprova".to_string()) {
        Some(choice) => Draft::decision(message, vec![choice], DECISION_TTL_MS),
        None => message.into(),
    }
}

fn retry(workspace_id: &str, task: &TaskView, label: String) -> Option<Choice> {
    let action = Action::Retry { task: task_ref(workspace_id, task), attempt: task.task.attempts() };
    task.allowed_actions.contains(&TaskAction::Retry).then(|| Choice::new(label, action))
}

pub fn confirm_stop(workspace: &str, task: &TaskView, about: &TaskRef) -> Draft {
    let choices = vec![
        Choice::new("⏹ Sì, ferma", Action::Stop { task: about.clone(), attempt: task.task.attempts() }),
        Choice::new("Annulla", Action::KeepRunning(about.clone())),
    ];
    Draft::decision(texts::confirm_stop(workspace, &task.task.title), choices, CONFIRM_TTL_MS)
}

/// La coda (`message`) con cio' che si puo' fare: pausa o ripresa, stop, nuovo tentativo.
pub fn queue(message: Message, boards: &[WorkspaceBoard]) -> Draft {
    let mut choices: Vec<Choice> = boards.iter().flat_map(queue_choices).collect();
    choices.truncate(QUEUE_CHOICES_MAX);
    Draft { message, rows: one_per_row(choices), exclusive: false, ttl_ms: QUEUE_TTL_MS }
}

fn queue_choices(board: &WorkspaceBoard) -> Vec<Choice> {
    let view = &board.view;
    let mut choices = Vec::new();
    if view.paused || view.tasks.iter().any(has_work) {
        let action = Action::PauseQueue { workspace_id: view.workspace_id.clone(), paused: !view.paused };
        let text = if view.paused { "▶️ Riprendi la coda:" } else { "⏸ Metti in pausa:" };
        choices.push(Choice::new(label(text, &board.name), action));
    }
    for task in &view.tasks {
        if task.allowed_actions.contains(&TaskAction::Stop) {
            let action = Action::AskStop { task: task_ref(&view.workspace_id, task), attempt: task.task.attempts() };
            choices.push(Choice::new(label("⏹ Ferma:", &task.task.title), action));
        }
        choices.extend(retry(&view.workspace_id, task, label("🔁 Riprova:", &task.task.title)));
    }
    choices
}

/// Il task e' in corso o puo' ancora partire.
fn has_work(task: &TaskView) -> bool {
    let status = task.task.status();
    status == TaskStatus::Running || status.is_waiting()
}

/// Cio' che aspetta una decisione: un messaggio per ogni domanda e proposta.
pub fn waiting(boards: &[WorkspaceBoard]) -> Vec<Draft> {
    boards.iter().flat_map(waiting_in).collect()
}

fn waiting_in(board: &WorkspaceBoard) -> Vec<Draft> {
    let (name, view) = (&board.name, &board.view);
    let id = &view.workspace_id;
    let questions = view.tasks.iter().filter_map(|task| {
        let asked = task.question.as_ref()?;
        let alert = Alert::Question { title: &task.task.title, text: &asked.text };
        Some(question(alert_text(name, &alert), id, task))
    });
    let proposals = view.proposals.iter().map(|p| {
        let titles = p.tasks.iter().map(|task| task.title.as_str()).collect();
        proposal_notice(alert_text(name, &Alert::Proposal { titles }), id, p)
    });
    let settings = view.settings_proposals.iter().map(|p| {
        let alert = Alert::SettingsProposal { reason: &p.proposal.reason };
        settings_notice(alert_text(name, &alert), id, p)
    });
    questions.chain(proposals).chain(settings).collect()
}
