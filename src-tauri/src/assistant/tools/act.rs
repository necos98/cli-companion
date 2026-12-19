//! Agire. Interrompere e mettere in pausa sono immediati, quindi pretendono un nome certo;
//! tutto il resto diventa una richiesta che l'utente conferma.

use super::lookup::{self, Care, Choice, Placed};
use super::{Outcome, Step};
use crate::assistant::decisions::{Decision, ProposalChoice};
use crate::assistant::port::AssistantPort;
use crate::assistant::ui::AssistantLaunch;
use crate::automation::QuestionRef;
use crate::board::{Proposal, TaskStatus};
use crate::control::WorkspaceBoard;
use serde_json::{json, Value};

pub fn choice(word: Option<&str>) -> Result<ProposalChoice, String> {
    match word {
        Some("accept") => Ok(ProposalChoice::Accept),
        Some("accept_standby") => Ok(ProposalChoice::AcceptStandby),
        Some("discard") => Ok(ProposalChoice::Discard),
        _ => Err("decision must be accept, accept_standby or discard".to_string()),
    }
}

pub fn interrupt(app: &dyn AssistantPort, workspace: Option<&str>, asked: Option<&str>) -> Step<Outcome> {
    let found = lookup::session(app, workspace, asked, Care::Certain)?;
    if !found.is_working() && !found.session.awaits_terminal {
        return Err(Outcome::failed("the agent is not working", "L'agente non sta lavorando."));
    }
    match app.interrupt_session(&found.session) {
        Ok(true) => Ok(Outcome::done(lookup::place(&found.workspace, &found.session.title))),
        Ok(false) => Err(Outcome::failed(
            "this agent cannot be interrupted from here",
            "Questo agente si interrompe solo dalla sua sessione.",
        )),
        Err(error) => {
            log::warn!("assistente: sessione {} non interrotta: {error}", found.session.tab_id);
            Err(Outcome::failed("the interruption failed", "L'interruzione non è riuscita."))
        }
    }
}

pub fn pause(app: &dyn AssistantPort, workspace: Option<&str>) -> Step<Outcome> {
    let at_work = |board: &WorkspaceBoard| {
        let active = |status| matches!(status, TaskStatus::Queued | TaskStatus::Running);
        !board.view.paused && board.view.tasks.iter().any(|t| active(t.task.status()))
    };
    let board = queue(app, workspace, Care::Certain, at_work, "Nessuna coda è al lavoro.")?;
    if board.view.paused {
        return Err(Outcome::failed("the queue is already paused", "La coda è già in pausa."));
    }
    app.set_paused(&board.view.workspace_id, true).map_err(|error| {
        log::warn!("assistente: coda {} non messa in pausa: {error}", board.view.workspace_id);
        Outcome::failed("the app refused to pause the queue", "La pausa non è riuscita.")
    })?;
    Ok(Outcome::done(lookup::title(&board.name)))
}

pub fn resume(app: &dyn AssistantPort, workspace: Option<&str>) -> Step<Outcome> {
    let board = queue(app, workspace, Care::Enough, |board| board.view.paused, "Nessuna coda è in pausa.")?;
    Ok(Outcome::Ask(Decision::ResumeQueue { workspace_id: board.view.workspace_id }))
}

pub fn restore(app: &dyn AssistantPort, workspace: Option<&str>) -> Step<Outcome> {
    let board = lookup::archived(app, workspace)?;
    Ok(Outcome::Ask(Decision::RestoreWorkspace { workspace_id: board.view.workspace_id }))
}

/// La coda detta dall'utente o, se non ne ha detta una, l'unica a cui si applica.
fn queue(
    app: &dyn AssistantPort,
    workspace: Option<&str>,
    care: Care,
    applies: impl Fn(&WorkspaceBoard) -> bool,
    none: &str,
) -> Step<WorkspaceBoard> {
    if workspace.is_some() {
        return lookup::workspace(app, workspace, care);
    }
    let boards: Vec<WorkspaceBoard> = app.boards().into_iter().filter(applies).collect();
    lookup::only(&boards, none)
}

pub fn send(app: &dyn AssistantPort, workspace: Option<&str>, asked: Option<&str>, text: String) -> Step<Outcome> {
    let found = lookup::session(app, workspace, asked, Care::Enough)?;
    Ok(Outcome::Ask(Decision::SendMessage { tab_id: found.session.tab_id, text }))
}

pub fn answer(app: &dyn AssistantPort, workspace: Option<&str>, task: Option<&str>, text: String) -> Step<Outcome> {
    const NONE: &str = "Nessun worker aspetta una risposta.";
    let mut asking = lookup::tasks(&lookup::workspaces(app, workspace)?);
    asking.retain(|placed| placed.task.question.is_some());
    let found: Placed = match task {
        Some(asked) => lookup::pick(asked, &asking, Care::Enough, NONE)?,
        None => lookup::only(&asking, NONE)?,
    };
    let Some(question) = found.task.question else {
        return Err(Outcome::failed("no question is open", NONE));
    };
    let question =
        QuestionRef { workspace_id: found.workspace_id, task_id: found.task.task.id, question_id: question.id };
    Ok(Outcome::Ask(Decision::Answer { question, text }))
}

/// Una proposta con la sua coda.
#[derive(Clone)]
struct Proposed {
    workspace_id: String,
    workspace: String,
    proposal: Proposal,
}

impl Choice for Proposed {
    const WHAT: &'static str = "proposal";
    const UNCLEAR: &'static str = "Non so quale proposta.";

    fn row(&self) -> Value {
        let titles: Vec<String> = self.proposal.tasks.iter().map(|t| lookup::title(&t.title)).collect();
        json!({ "id": self.proposal.id, "workspace": lookup::title(&self.workspace), "tasks": titles })
    }
}

pub fn decide(
    app: &dyn AssistantPort,
    workspace: Option<&str>,
    id: Option<&str>,
    choice: ProposalChoice,
) -> Step<Outcome> {
    let of = |board: WorkspaceBoard| {
        let (workspace_id, workspace) = (board.view.workspace_id, board.name);
        let placed =
            move |proposal| Proposed { workspace_id: workspace_id.clone(), workspace: workspace.clone(), proposal };
        board.view.proposals.into_iter().map(placed)
    };
    let pending: Vec<Proposed> = lookup::workspaces(app, workspace)?.into_iter().flat_map(of).collect();
    let found = match id {
        // Un id inesatto non si completa: si torna all'elenco.
        Some(id) => pending
            .iter()
            .find(|p| p.proposal.id == id)
            .cloned()
            .ok_or_else(|| lookup::not_found("Non trovo quella proposta.", &pending))?,
        None => lookup::only(&pending, "Nessuna proposta di task da decidere.")?,
    };
    Ok(Outcome::Ask(Decision::DecideProposal { workspace_id: found.workspace_id, id: found.proposal.id, choice }))
}

pub fn open(app: &dyn AssistantPort, workspace: Option<&str>, text: Option<String>) -> Step<Outcome> {
    ask_to_open(app, workspace, AssistantLaunch::Default, text)
}

pub fn open_intake(app: &dyn AssistantPort, workspace: Option<&str>, text: String) -> Step<Outcome> {
    ask_to_open(app, workspace, AssistantLaunch::Intake, Some(text))
}

fn ask_to_open(
    app: &dyn AssistantPort,
    workspace: Option<&str>,
    launch: AssistantLaunch,
    text: Option<String>,
) -> Step<Outcome> {
    let board = lookup::workspace(app, workspace, Care::Enough)?;
    Ok(Outcome::Ask(Decision::OpenSession { workspace_id: board.view.workspace_id, launch, text }))
}
