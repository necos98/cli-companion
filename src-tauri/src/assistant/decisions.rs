//! Le azioni che l'utente deve confermare. `describe` dice com'e' adesso cio' su cui si
//! agisce, e serve due volte: quando il modello chiede e quando l'utente conferma. Se fra le
//! due letture qualcosa e' cambiato non si esegue nulla.

use super::events::{AssistantProposedTask, AssistantRequest};
use super::port::AssistantPort;
use super::restore;
use super::summary::summary;
use super::ui::{AssistantLaunch, AssistantLaunchPlan, AssistantUiAction, AssistantUiReply};
use crate::automation::QuestionRef;
use crate::board::{Proposal, TaskSpec, TaskStatus};
use crate::control::{
    deliver, find_proposal, find_question, find_session, fingerprint, readiness, NotSent, RemoteSession,
};
use crate::validate::clip_with_ellipsis;
use std::borrow::Cow;

/// Righe di un elenco dentro una richiesta.
const LINES_MAX: usize = 12;
/// Caratteri del testo di un task mostrati in una proposta.
const TASK_TEXT_MAX: usize = 400;
/// Task di una proposta letti con la sintesi: con di piu' la lettura supererebbe la scadenza della
/// richiesta, e si sentono solo i titoli.
const SUMMARIZED_MAX: usize = 6;

/// Per l'utente: la proposta non c'e' piu', accettata, scartata o ritirata altrove.
pub const PROPOSAL_DECIDED: &str = "La proposta è già stata decisa.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalChoice {
    Accept,
    AcceptStandby,
    Discard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    SendMessage { tab_id: String, text: String },
    Answer { question: QuestionRef, text: String },
    ResumeQueue { workspace_id: String },
    RestoreWorkspace { workspace_id: String },
    DecideProposal { workspace_id: String, id: String, choice: ProposalChoice },
    OpenSession { workspace_id: String, launch: AssistantLaunch, text: Option<String> },
}

impl Decision {
    /// Su una proposta vale una decisione sola: una nuova prende il posto di quella aperta, o la
    /// voce leggerebbe prima la vecchia e "conferma" farebbe il contrario di cio' che si e' chiesto.
    pub fn replaces(&self, open: &Self) -> bool {
        match (self, open) {
            (
                Self::DecideProposal { workspace_id, id, .. },
                Self::DecideProposal { workspace_id: open_workspace, id: open_id, .. },
            ) => workspace_id == open_workspace && id == open_id,
            _ => false,
        }
    }
}

/// Cosa legge l'utente, e l'impronta di cio' da cui dipende.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub request: AssistantRequest,
    pub seen: String,
}

/// Perche' adesso non si puo' fare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// Per l'utente.
    pub told: String,
    /// Per il modello: in inglese, o le parole dell'interfaccia.
    pub reason: Cow<'static, str>,
}

impl Refusal {
    pub(super) fn new(told: &str, reason: &'static str) -> Self {
        Self { told: told.to_string(), reason: reason.into() }
    }

    /// L'interfaccia ha detto no: il modello legge lo stesso motivo, cosi' non se lo inventa.
    pub(super) fn by_interface(told: String) -> Self {
        Self { reason: told.clone().into(), told }
    }

    pub(super) fn gone(told: &str) -> Self {
        Self::new(told, "it is no longer there")
    }
}

impl From<NotSent> for Refusal {
    fn from(why: NotSent) -> Self {
        match why {
            NotSent::Working => Self::new(
                "L'agente sta lavorando: aspetta che finisca o interrompilo.",
                "the agent is working: the user can wait or interrupt it",
            ),
            NotSent::Dialog => Self::new(
                "L'agente aspetta una risposta a un permesso o a una domanda: rispondi nella sua sessione.",
                "the agent has an open permission or question dialog: only the user can answer it, in the session",
            ),
            NotSent::WorkerQuestion => Self::new(
                "Il worker aspetta la risposta a una sua domanda.",
                "the worker waits for the answer to its question: use answer_question",
            ),
            NotSent::Refused => {
                Self::new("La sessione non accetta messaggi adesso.", "the session does not accept messages now")
            }
        }
    }
}

pub fn describe(app: &dyn AssistantPort, decision: &Decision) -> Result<Description, Refusal> {
    match decision {
        Decision::SendMessage { tab_id, text } => describe_message(app, tab_id, text),
        Decision::Answer { question, text } => describe_answer(app, question, text),
        Decision::ResumeQueue { workspace_id } => describe_resume(app, workspace_id),
        Decision::RestoreWorkspace { workspace_id } => restore::describe(app, workspace_id),
        Decision::DecideProposal { workspace_id, id, choice } => describe_proposal(app, workspace_id, id, *choice),
        Decision::OpenSession { workspace_id, launch, text } => {
            let (name, plan) = plan_launch(app, workspace_id, *launch, text.is_some())?;
            let title = match launch {
                AssistantLaunch::Default => "Aprire una sessione",
                AssistantLaunch::Intake => "Aprire il Task Intake",
            };
            let recipient = format!("{name} · {}", plan.label);
            let seen = fingerprint(&(&name, &plan));
            Ok(Description { request: request(title, recipient, None, text.clone()), seen })
        }
    }
}

/// Esegue una decisione confermata, appena riletta. Restituisce cosa dire all'utente.
pub fn perform(app: &dyn AssistantPort, decision: &Decision) -> Result<&'static str, Refusal> {
    match decision {
        Decision::SendMessage { tab_id, text } => {
            let session = open_session(app, tab_id)?;
            deliver(app, &session, text)?;
            Ok("Messaggio inviato.")
        }
        Decision::Answer { question, text } => match app.answer(question, text) {
            Ok(()) => Ok("Risposta inviata."),
            Err(error) => Err(Refusal::new(error.message(), "the answer was not delivered")),
        },
        Decision::ResumeQueue { workspace_id } => {
            app.set_paused(workspace_id, false).map_err(refused_by_app)?;
            Ok("Coda ripresa.")
        }
        Decision::RestoreWorkspace { workspace_id } => restore::perform(app, workspace_id),
        Decision::DecideProposal { workspace_id, id, choice } => {
            let (accept, standby, told) = match choice {
                ProposalChoice::Accept => (true, false, "Proposta accettata: i task sono in coda."),
                ProposalChoice::AcceptStandby => (true, true, "Proposta accettata: i task sono in stand-by."),
                ProposalChoice::Discard => (false, false, "Proposta scartata."),
            };
            app.decide_proposal(workspace_id, id, accept, standby).map_err(refused_by_app)?;
            Ok(told)
        }
        Decision::OpenSession { workspace_id, launch, text } => {
            let (_, plan) = plan_launch(app, workspace_id, *launch, text.is_some())?;
            let text = text.clone();
            // Una chat senza messaggio e' una bozza: l'agente parte quando ne riceve uno.
            let told = match (text.is_some(), plan.takes_message) {
                (true, _) => "Sessione aperta, messaggio inviato.",
                (false, true) => "Sessione aperta: l'agente parte con il primo messaggio.",
                (false, false) => "Sessione aperta.",
            };
            let open = AssistantUiAction::Open { workspace_id: workspace_id.clone(), launch: *launch, plan, text };
            app.ask_ui(open).map_err(Refusal::by_interface)?;
            Ok(told)
        }
    }
}

/// Il motivo puo' nominare file del PC: resta nel log, dove non ci sono contenuti.
fn refused_by_app(error: String) -> Refusal {
    log::warn!("assistente: azione rifiutata dall'app: {error}");
    Refusal::new("L'app ha rifiutato l'azione: guarda nella sua pagina.", "the app refused the action")
}

pub(super) fn request(
    title: &str,
    recipient: String,
    context: Option<String>,
    content: Option<String>,
) -> AssistantRequest {
    AssistantRequest { title: title.to_string(), recipient, context, content, proposed_tasks: None }
}

fn open_session(app: &dyn AssistantPort, tab_id: &str) -> Result<RemoteSession, Refusal> {
    find_session(app, tab_id).ok_or_else(|| Refusal::gone("La sessione è chiusa, o il suo agente è uscito."))
}

fn describe_message(app: &dyn AssistantPort, tab_id: &str, text: &str) -> Result<Description, Refusal> {
    let found = open_session(app, tab_id)?;
    readiness(app, &found)?;
    let reading = app.read_session(&found.session).map_err(|error| {
        log::warn!("assistente: sessione {tab_id} non letta: {error}");
        Refusal::from(NotSent::Refused)
    })?;
    let session = &found.session;
    let seen =
        fingerprint(&(&session.tab_id, &session.agent_id, &session.title, &found.workspace_id, &found.workspace));
    let recipient = format!("{} · {}", found.workspace, session.title);
    Ok(Description {
        request: request("Scrivere all'agente", recipient, None, Some(text.to_string())),
        seen: fingerprint(&(seen, reading.mark)),
    })
}

fn describe_answer(app: &dyn AssistantPort, question: &QuestionRef, text: &str) -> Result<Description, Refusal> {
    let closed = || Refusal::gone("La domanda non è più aperta.");
    let (board, task) = find_question(app, question).ok_or_else(closed)?;
    let asked = task.question.as_ref().ok_or_else(closed)?;
    let seen = fingerprint(&(&board.name, &task.task.title, asked));
    let recipient = format!("{} · {}", board.name, task.task.title);
    let context = Some(asked.text.clone());
    Ok(Description { request: request("Rispondere alla domanda", recipient, context, Some(text.to_string())), seen })
}

fn describe_resume(app: &dyn AssistantPort, workspace_id: &str) -> Result<Description, Refusal> {
    let board = app.board(workspace_id).ok_or_else(|| Refusal::gone("Il workspace non c'è più."))?;
    if !board.view.paused {
        return Err(Refusal::new("La coda non è in pausa.", "the queue is not paused"));
    }
    let queued: Vec<(&str, &str)> = board
        .view
        .tasks
        .iter()
        .filter(|t| t.task.status() == TaskStatus::Queued)
        .map(|t| (t.task.id.as_str(), t.task.title.as_str()))
        .collect();
    let content = if queued.is_empty() {
        "Nessun task in coda.".to_string()
    } else {
        format!("Task in coda: {}", listed(queued.iter().map(|(_, title)| title.to_string())))
    };
    let seen = fingerprint(&(&board.name, &queued));
    Ok(Description { request: request("Riprendere la coda", board.name, None, Some(content)), seen })
}

fn describe_proposal(
    app: &dyn AssistantPort,
    workspace_id: &str,
    id: &str,
    choice: ProposalChoice,
) -> Result<Description, Refusal> {
    let decided = || Refusal::gone(PROPOSAL_DECIDED);
    let (board, proposal) = find_proposal(app, workspace_id, id).ok_or_else(decided)?;
    let title = match choice {
        ProposalChoice::Accept => "Accettare la proposta",
        ProposalChoice::AcceptStandby => "Accettare la proposta in stand-by",
        ProposalChoice::Discard => "Scartare la proposta",
    };
    let seen = fingerprint(&(&board.name, &proposal));
    let request = AssistantRequest {
        proposed_tasks: Some(proposed_tasks(&proposal)),
        ..request(title, board.name, None, Some(excerpts(&proposal)))
    };
    Ok(Description { request, seen })
}

/// Ogni task con l'inizio della sua specifica: i titoli ci sono tutti, perche' si decide su tutti.
fn excerpts(proposal: &Proposal) -> String {
    let excerpt = |task: &TaskSpec| {
        let text = clip_with_ellipsis(task.task.trim(), TASK_TEXT_MAX);
        bullet(format!("{}\n{text}", task.title))
    };
    proposal.tasks.iter().map(excerpt).collect::<Vec<_>>().join("\n")
}

fn proposed_tasks(proposal: &Proposal) -> Vec<AssistantProposedTask> {
    let summarized = proposal.tasks.len() <= SUMMARIZED_MAX;
    let told = |task: &TaskSpec| AssistantProposedTask {
        title: task.title.clone(),
        summary: summarized.then(|| summary(&task.task)).flatten(),
    };
    proposal.tasks.iter().map(told).collect()
}

fn bullet(entry: String) -> String {
    format!("• {entry}")
}

/// Un elemento per riga, coi primi `LINES_MAX`.
fn listed(entries: impl ExactSizeIterator<Item = String>) -> String {
    let more = entries.len().saturating_sub(LINES_MAX);
    let mut lines: Vec<String> = entries.take(LINES_MAX).map(bullet).collect();
    if more > 0 {
        lines.push(format!("… e altri {more}: guardali nell'app"));
    }
    format!("\n{}", lines.join("\n")).trim_start().to_string()
}

/// Il nome del workspace e cosa partirebbe adesso.
fn plan_launch(
    app: &dyn AssistantPort,
    workspace_id: &str,
    launch: AssistantLaunch,
    with_text: bool,
) -> Result<(String, AssistantLaunchPlan), Refusal> {
    let board = app.board(workspace_id).ok_or_else(|| Refusal::gone("Il workspace non c'è più."))?;
    let action = AssistantUiAction::PlanLaunch { workspace_id: workspace_id.to_string(), launch };
    let plan = match app.ask_ui(action) {
        Ok(AssistantUiReply::Plan { plan }) => plan,
        Ok(_) => return Err(Refusal::new("L'interfaccia non ha risposto come previsto.", "unexpected reply")),
        Err(told) => return Err(Refusal::by_interface(told)),
    };
    if with_text && !plan.takes_message {
        return Err(Refusal::new(
            "L'avvio predefinito del workspace non ha una chat: posso aprirlo, ma senza un messaggio.",
            "the default launch of this workspace has no chat: it can be opened only without text",
        ));
    }
    Ok((board.name, plan))
}
