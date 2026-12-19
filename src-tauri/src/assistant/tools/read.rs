//! Leggere: i dati escono corti, e cio' che ha scritto un agente sta sotto `untrusted_*`.

use super::lookup::{self, title, Care, Choice, Placed};
use super::{Outcome, Step};
use crate::assistant::port::AssistantPort;
use crate::assistant::ui::{AssistantUiAction, AssistantUiReply};
use crate::board::{BoardView, TaskStatus, TaskView};
use crate::validate::clip_with_ellipsis;
use serde_json::{json, Value};

/// Caratteri dell'ultima risposta di una sessione, o del report di un task.
const TEXT_MAX: usize = 4_000;
/// Caratteri di un testo in un elenco.
const DETAIL_MAX: usize = 300;
/// Righe di un elenco.
const ROWS_MAX: usize = 60;
/// Task conclusi elencati in una coda: i piu' recenti.
const FINISHED_MAX: usize = 8;

fn clip(text: &str, max: usize) -> String {
    clip_with_ellipsis(text.trim(), max)
}

fn counts(view: &BoardView) -> Value {
    let count = |status: TaskStatus| view.tasks.iter().filter(|t| t.task.status() == status).count();
    json!({
        "paused": view.paused,
        "running": count(TaskStatus::Running),
        "queued": count(TaskStatus::Queued),
        "standby": count(TaskStatus::Standby),
        "failed": count(TaskStatus::Failed),
        "pending_proposals": view.proposals.len() + view.settings_proposals.len(),
    })
}

pub fn overview(app: &dyn AssistantPort) -> Outcome {
    let (boards, sessions) = (app.boards(), app.sessions());
    let rows: Vec<Value> = boards
        .iter()
        .take(ROWS_MAX)
        .map(|board| {
            let open = sessions.iter().filter(|s| s.workspace_id == board.view.workspace_id).count();
            let mut row = board.row();
            row["open_sessions"] = json!(open);
            row["queue"] = counts(&board.view);
            row
        })
        .collect();
    let archived = app.archived_boards();
    let hidden: Vec<Value> = archived
        .iter()
        .take(ROWS_MAX)
        .map(|board| json!({ "id": board.view.workspace_id, "name": title(&board.name) }))
        .collect();
    let result = json!({ "workspaces": rows, "total": boards.len(), "archived": hidden,
        "archived_total": archived.len() });
    Outcome::Done { result, about: None }
}

pub fn waiting(app: &dyn AssistantPort) -> Step<Outcome> {
    let (items, total) = match app.ask_ui(AssistantUiAction::ListWaiting) {
        Ok(AssistantUiReply::Waiting { items, total }) => (items, total),
        Ok(_) => return Err(Outcome::failed("unexpected reply", "L'interfaccia non ha risposto come previsto.")),
        Err(told) => return Err(Outcome::failed_in_interface(told)),
    };
    let rows: Vec<Value> = items
        .iter()
        .take(ROWS_MAX)
        .map(|item| {
            json!({ "what": title(&item.label), "workspace": title(&item.workspace), "title": title(&item.title),
                "untrusted_detail": clip(&item.detail, DETAIL_MAX), "task_id": item.task_id,
                "session_id": item.session_id, "proposal_id": item.proposal_id })
        })
        .collect();
    Ok(Outcome::Done { result: json!({ "waiting": rows, "total": total }), about: None })
}

pub fn sessions(app: &dyn AssistantPort, workspace: Option<&str>) -> Step<Outcome> {
    let mut open = app.sessions();
    let mut about = None;
    if workspace.is_some() {
        let board = lookup::workspace(app, workspace, Care::Enough)?;
        open.retain(|session| session.workspace_id == board.view.workspace_id);
        about = Some(title(&board.name));
    }
    let rows: Vec<Value> = open.iter().take(ROWS_MAX).map(Choice::row).collect();
    Ok(Outcome::Done { result: json!({ "sessions": rows, "total": open.len() }), about })
}

pub fn session(app: &dyn AssistantPort, workspace: Option<&str>, asked: Option<&str>) -> Step<Outcome> {
    let found = lookup::session(app, workspace, asked, Care::Enough)?;
    let reading = app.read_session(&found.session).map_err(|error| {
        log::warn!("assistente: sessione {} non letta: {error}", found.session.tab_id);
        Outcome::failed("the conversation of this session cannot be read now", "Non riesco a leggere la sessione.")
    })?;
    let mut result = found.row();
    result["untrusted_last_reply"] = json!(reading.last_reply.map(|text| clip(&text, TEXT_MAX)));
    Ok(Outcome::read(result, lookup::place(&found.workspace, &found.session.title)))
}

pub fn queue(app: &dyn AssistantPort, workspace: Option<&str>) -> Step<Outcome> {
    let board = lookup::workspace(app, workspace, Care::Enough)?;
    let view = &board.view;
    let is_finished = |t: &&TaskView| t.task.finished_at().is_some();
    let mut finished: Vec<&TaskView> = view.tasks.iter().filter(is_finished).collect();
    finished.sort_by_key(|t| std::cmp::Reverse(t.task.finished_at()));
    let active = view.tasks.iter().filter(|t| !is_finished(t));
    let rows: Vec<Value> = active.take(ROWS_MAX).chain(finished.into_iter().take(FINISHED_MAX)).map(task_row).collect();
    let proposals: Vec<Value> = view
        .proposals
        .iter()
        .take(ROWS_MAX)
        .map(|p| json!({ "id": p.id, "tasks": p.tasks.iter().map(|t| title(&t.title)).collect::<Vec<_>>() }))
        .collect();
    let result = json!({
        "workspace": title(&board.name),
        "queue": counts(view),
        "tasks": rows,
        "proposals": proposals,
    });
    Ok(Outcome::read(result, title(&board.name)))
}

fn task_row(view: &TaskView) -> Value {
    let task = &view.task;
    let mut row = json!({ "id": task.id, "title": title(&task.title), "status": task.status().as_str() });
    if view.attention {
        row["waits_for_the_user"] = json!(true);
    }
    if !view.waiting_on.is_empty() {
        row["waits_for_tasks"] = json!(view.waiting_on.len());
    }
    if let Some(question) = &view.question {
        row["untrusted_question"] = json!(clip(&question.text, DETAIL_MAX));
    }
    row
}

pub fn task(app: &dyn AssistantPort, workspace: Option<&str>, asked: Option<&str>) -> Step<Outcome> {
    let mut tasks = lookup::tasks(&lookup::workspaces(app, workspace)?);
    let found = match asked {
        Some(asked) => lookup::pick(asked, &tasks, Care::Enough, "Non trovo quel task.")?,
        None => {
            tasks.retain(|t| t.task.task.finished_at().is_some());
            let last = tasks.into_iter().max_by_key(|t| t.task.task.finished_at());
            last.ok_or_else(|| lookup::not_found::<Placed>("Nessun task concluso.", &[]))?
        }
    };
    let about = lookup::place(&found.workspace, &found.task.task.title);
    Ok(Outcome::read(task_details(&found, app.now()), about))
}

fn task_details(found: &Placed, now: i64) -> Value {
    const MINUTE_MS: i64 = 60 * 1000;
    let task = &found.task.task;
    let mut out = task_row(&found.task);
    out["workspace"] = json!(title(&found.workspace));
    if let Some(at) = task.finished_at() {
        out["finished_minutes_ago"] = json!((now - at).max(0) / MINUTE_MS);
    }
    if let Some(reason) = task.fail_reason() {
        out["fail_reason"] = json!(reason);
    }
    if let Some(report) = task.report() {
        out["outcome"] = json!(report.status);
        out["untrusted_report"] = json!(clip(&report.summary, TEXT_MAX));
    } else if let Some(note) = task.note() {
        out["untrusted_note"] = json!(clip(note, DETAIL_MAX));
    }
    out
}
