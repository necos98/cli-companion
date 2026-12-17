//! Il Progetto visto dall'automazione: i tool MCP `get_project` e
//! `propose_project_changes` (sessioni normali, solo con il Progetto acceso nel
//! workspace), il collegamento dei task agli obiettivi e il flusso dei task che
//! aggiorna il progetto da solo. Il dominio sta in `crate::project`; qui il
//! cablaggio con la board e con l'host: i task con un `goal` visti dal progetto
//! (`task_links`), la verifica che l'obiettivo di un task nuovo o cambiato
//! esista e sia aperto (`check_task_goals`), l'esito di un task concluso o
//! segnato come fatto (`Registry::record_outcome` e
//! `Registry::record_marked_done`, poi `record_outcome` fuori dal lock) e il
//! contesto dell'obiettivo in `get_task` (`add_goal_brief`).
//!
//! Il progetto e' organizzativo: un suo errore va nel log e non ferma mai la
//! conclusione di un task, la consegna, la pulizia o `get_task`.

use super::boards::session_workspace;
use super::rpc::misrouted;
use super::*;
use crate::board::{TaskSpec, Verdict};
use crate::project::{
    self as domain, LinkedTask, ProjectAuthor, ProjectOp, ProposalRequest, TaskLinks, TaskOutcome, TaskResult, OPS_MAX,
};
use crate::validate::{ErrorCode, ValidationError};
use serde::Deserialize;
use serde_json::json;

/// Campi di `get_project`.
const GET_KEYS: [&str; 1] = ["id"];
/// Campi di `propose_project_changes`.
const PROPOSE_KEYS: [&str; 3] = ["reason", "ops", "replaces"];
/// Il blocco del contesto dell'obiettivo nella risposta di `get_task`.
const GOAL_KEY: &str = "goal";

/// L'errore dei tool del Progetto con il Progetto spento.
pub(super) fn project_off() -> String {
    ValidationError::new(ErrorCode::ProjectDisabled).message_en()
}

pub(super) fn rpc<H: Host>(
    st: &AutomationState,
    host: &H,
    session: &str,
    method: Method,
    params: &Value,
) -> Result<Value, String> {
    // L'interruttore lo ha gia' controllato `dispatch` (`Gate::Project`).
    let ws = session_workspace(host, session)?;
    let empty = json!({});
    let params = if params.is_null() { &empty } else { params };
    match method {
        Method::GetProject => get_project(st, host, &ws, params),
        Method::ProposeProjectChanges => propose_changes(st, host, &ws, session, params),
        other => Err(misrouted(other)),
    }
}

/// `get_project`: l'istantanea del progetto o, con `id`, il dettaglio degli
/// elementi con quell'id.
fn get_project<H: Host>(st: &AutomationState, host: &H, ws: &Workspace, params: &Value) -> Result<Value, String> {
    check_keys(params, &GET_KEYS)?;
    let id = opt_str(params, "id")?.map(str::trim);
    let project = host.project(&ws.id)?;
    let links = st.with_board_tasks(&ws.id, task_links);
    let view = match id {
        None => serde_json::to_value(domain::snapshot(&project, ws.project_enabled, &links)),
        Some(id) => serde_json::to_value(domain::detail(&project, id, &links).map_err(|e| e.message_en())?),
    };
    view.map_err(|e| format!("project not readable: {e}"))
}

/// `propose_project_changes`: una proposta che l'utente approva o scarta
/// nell'app. Le proposte di una sessione portano l'autore `pm`.
fn propose_changes<H: Host>(
    st: &AutomationState,
    host: &H,
    ws: &Workspace,
    session: &str,
    params: &Value,
) -> Result<Value, String> {
    check_keys(params, &PROPOSE_KEYS)?;
    let reason = req_str(params, "reason")?.to_string();
    let operations = parse_ops(params.get("ops"))?;
    let replaces = opt_str(params, "replaces")?.map(|r| r.trim().to_string());
    let links = st.with_board_tasks(&ws.id, task_links);
    let request = ProposalRequest {
        author: ProjectAuthor::Pm,
        source_tab: Some(session.to_string()),
        reason,
        operations,
        replaces,
        links,
    };
    let id = host.submit_project_proposal(&ws.id, request)?;
    Ok(json!({
        "proposal": id,
        "status": "pending",
        "message": "The user will approve or discard it in the app. Do not wait for the decision."
    }))
}

/// Le operazioni di `ops`, lette una per una: l'errore dice quale.
fn parse_ops(ops: Option<&Value>) -> Result<Vec<ProjectOp>, String> {
    let list = match ops {
        Some(Value::Array(list)) => list,
        None | Some(Value::Null) => return Err("ops is missing (an array of operations)".to_string()),
        Some(_) => return Err("ops must be an array of operations".to_string()),
    };
    if list.len() > OPS_MAX {
        return Err(ValidationError::new(ErrorCode::ProjectOpsTooMany).max(OPS_MAX).message_en());
    }
    list.iter()
        .enumerate()
        .map(|(i, op)| ProjectOp::deserialize(op).map_err(|e| format!("operations[{i}]: {e}")))
        .collect()
}

/// Campi sconosciuti = errore (refusi del modello).
fn check_keys(params: &Value, allowed: &[&str]) -> Result<(), String> {
    let obj = params.as_object().ok_or_else(|| "params must be an object".to_string())?;
    match obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("unknown field '{k}' (allowed: {})", allowed.join(", "))),
        None => Ok(()),
    }
}

/// Campo stringa facoltativo (`null` = assente).
fn opt_str<'a>(params: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(format!("{key} must be a string")),
    }
}

/// I task della board collegati a un obiettivo, come li vede il progetto.
pub(super) fn task_links(tasks: &[Task]) -> TaskLinks {
    TaskLinks::new(tasks.iter().filter_map(|t| {
        Some(LinkedTask {
            goal: t.goal.clone()?,
            id: t.id.clone(),
            title: t.title.clone(),
            status: t.status(),
            summary: t.last_report().map(str::to_string),
        })
    }))
}

impl Registry {
    /// Il task `tid` si e' appena concluso: se il progetto ha qualcosa da
    /// registrare (un obiettivo o dei follow-up) accoda l'effetto. Il registro
    /// non legge i workspace: l'interruttore lo guarda `record_outcome`.
    pub(super) fn record_outcome(&mut self, ws_id: &str, tid: &str) {
        let outcome = self.task_outcome(ws_id, tid);
        self.queue_outcome(ws_id, outcome);
    }

    /// "Segna come fatto" sul task fallito `tid`: come ogni conclusione, salvo
    /// i `follow_ups`. Il report e' quello del tentativo fallito, e i suoi
    /// follow-up sono gia' arrivati al progetto con il fallimento: rimandarli
    /// riaprirebbe nell'inbox quelli che l'utente ha gia' chiuso.
    pub(super) fn record_marked_done(&mut self, ws_id: &str, tid: &str) {
        let outcome = self.task_outcome(ws_id, tid).map(|o| TaskOutcome { follow_ups: Vec::new(), ..o });
        self.queue_outcome(ws_id, outcome);
    }

    fn task_outcome(&self, ws_id: &str, tid: &str) -> Option<TaskOutcome> {
        self.boards.get(ws_id).and_then(|b| b.task(tid)).and_then(task_outcome)
    }

    fn queue_outcome(&mut self, ws_id: &str, outcome: Option<TaskOutcome>) {
        if let Some(outcome) = outcome.filter(|o| !o.is_empty()) {
            self.effects.push(Effect::ProjectOutcome { ws_id: ws_id.to_string(), outcome: Box::new(outcome) });
        }
    }
}

/// L'esito di un task concluso, come lo riceve il progetto (`None` se non e'
/// concluso). Una revisione con verdetto `issues` e' `done` sulla board ma non
/// completa l'obiettivo.
fn task_outcome(task: &Task) -> Option<TaskOutcome> {
    let report = task.report();
    let result = match task.status() {
        TaskStatus::Done if report.and_then(|r| r.verdict) == Some(Verdict::Issues) => TaskResult::ReviewIssues,
        TaskStatus::Done => TaskResult::Done,
        TaskStatus::Failed => TaskResult::Failed,
        TaskStatus::Queued | TaskStatus::Standby | TaskStatus::Running => return None,
    };
    Some(TaskOutcome {
        task_id: task.id.clone(),
        title: task.title.clone(),
        goal: task.goal.clone(),
        result,
        summary: report.map(|r| r.summary.clone()).unwrap_or_default(),
        follow_ups: report.map(|r| r.follow_ups.clone()).unwrap_or_default(),
    })
}

/// Registra nel Progetto l'esito di un task concluso, solo con il Progetto
/// acceso (spento non cambia nulla). Un errore va nel log e basta: il task e'
/// gia' concluso. Bloccante (disco): gira su un thread dell'host.
pub(super) fn record_outcome<H: Host>(host: &H, ws_id: &str, outcome: &TaskOutcome) {
    if !host.workspace(ws_id).is_some_and(|w| w.project_enabled) {
        return;
    }
    if let Err(e) = host.record_task_outcome(ws_id, outcome) {
        log::error!("progetto {ws_id}: esito del task {} non registrato: {e}", outcome.task_id);
    }
}

/// Aggiunge a `out` (la risposta di `get_task`) il blocco `goal`: il contesto
/// dell'obiettivo del task, solo con il Progetto acceso e un obiettivo che
/// esiste. Un progetto illeggibile non ferma il worker: il blocco manca e
/// l'errore va nel log. Legge il Progetto: fuori dal lock del registro.
pub(super) fn add_goal_brief<H: Host>(st: &AutomationState, host: &H, ws: &Workspace, task_id: &str, out: &mut Value) {
    if !ws.project_enabled {
        return;
    }
    let goal = st.with_board_tasks(&ws.id, |tasks| tasks.iter().find(|t| t.id == task_id).and_then(|t| t.goal.clone()));
    let Some(goal) = goal else {
        return;
    };
    let project = match host.project(&ws.id) {
        Ok(project) => project,
        Err(e) => {
            log::error!("progetto {}: contesto dell'obiettivo {goal} non letto per il task {task_id}: {e}", ws.id);
            return;
        }
    };
    let Some(brief) = project.goal_brief(&goal) else {
        return;
    };
    match (serde_json::to_value(brief), out.as_object_mut()) {
        (Ok(brief), Some(obj)) => {
            obj.insert(GOAL_KEY.to_string(), brief);
        }
        (Err(e), _) => log::error!("progetto {}: contesto dell'obiettivo {goal} non serializzato: {e}", ws.id),
        (Ok(_), None) => log::error!("get_task del task {task_id}: risposta senza oggetto, contesto omesso"),
    }
}

/// L'obiettivo di ogni task di `specs` che ne ha uno esiste ed e' aperto, e il
/// Progetto del workspace e' acceso. Senza obiettivi non legge nulla: chi non
/// usa il Progetto non paga niente. Gira fuori dal lock del registro.
pub(super) fn check_task_goals<'a, H: Host>(
    host: &H,
    ws: &Workspace,
    specs: impl IntoIterator<Item = &'a TaskSpec>,
) -> Result<(), String> {
    let linked: Vec<(&TaskSpec, &str)> = specs.into_iter().filter_map(|s| Some((s, s.goal.as_deref()?))).collect();
    let Some((first, goal)) = linked.first() else {
        return Ok(());
    };
    if !ws.project_enabled {
        return Err(format!("task '{}': cannot link goal {goal}: {}", label(first), project_off()));
    }
    let project = host.project(&ws.id)?;
    for (spec, goal) in linked {
        project.check_task_goal(goal).map_err(|e| format!("task '{}': {}", label(spec), e.message_en()))?;
    }
    Ok(())
}

/// Il task nei messaggi: l'id o, prima che lo generi la board, il titolo.
fn label(spec: &TaskSpec) -> &str {
    if spec.id.is_empty() {
        &spec.title
    } else {
        &spec.id
    }
}
