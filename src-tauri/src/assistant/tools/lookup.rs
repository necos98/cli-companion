//! Da un nome detto dall'utente a cio' che l'app conosce. Con piu' candidati si restituisce
//! l'elenco da chiedere, mai una scelta.

use super::{Outcome, Step};
use crate::assistant::names::{find, Found, Named};
use crate::assistant::port::AssistantPort;
use crate::assistant::restore::ALREADY_ACTIVE;
use crate::board::TaskView;
use crate::chat::SessionActivity;
use crate::control::{RemoteSession, WorkspaceBoard};
use crate::validate::clip_with_ellipsis;
use serde_json::{json, Value};

/// Candidati o nomi elencati al modello.
const LISTED_MAX: usize = 12;
/// Caratteri di un titolo.
const TITLE_MAX: usize = 120;
/// Per l'utente che vuole ripristinare.
const NONE_ARCHIVED: &str = "Non ci sono workspace archiviati.";

/// Quanto deve essere certo un nome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Care {
    /// Un solo nome che somiglia basta: si legge, ci si sposta, o l'utente conferma leggendolo.
    Enough,
    /// L'azione e' immediata: anche un solo nome che somiglia va chiesto.
    Certain,
}

impl Named for WorkspaceBoard {
    fn id(&self) -> &str {
        &self.view.workspace_id
    }

    fn name(&self) -> &str {
        &self.name
    }
}

impl Named for RemoteSession {
    fn id(&self) -> &str {
        &self.session.tab_id
    }

    fn name(&self) -> &str {
        &self.session.title
    }
}

/// Un task con la sua coda.
#[derive(Debug, Clone)]
pub struct Placed {
    pub workspace_id: String,
    pub workspace: String,
    pub task: TaskView,
}

impl Named for Placed {
    fn id(&self) -> &str {
        &self.task.task.id
    }

    fn name(&self) -> &str {
        &self.task.task.title
    }
}

pub fn title(text: &str) -> String {
    clip_with_ellipsis(text.trim(), TITLE_MAX)
}

/// Dove e cosa, per l'utente.
pub fn place(workspace: &str, what: &str) -> String {
    format!("{} · {}", title(workspace), title(what))
}

/// Lo stato di una sessione per il modello.
fn status(session: &RemoteSession) -> &'static str {
    if session.session.awaits_terminal {
        return "waits for the user's answer to a permission or question";
    }
    match session.activity() {
        SessionActivity::Run => "working",
        SessionActivity::Wait => "waits for the user",
        SessionActivity::Ok => "open, done with its last answer",
        SessionActivity::Err => "failed",
        SessionActivity::Idle => "idle",
    }
}

/// Cio' che si puo' chiedere di scegliere all'utente.
pub trait Choice {
    /// Come si chiama per il modello.
    const WHAT: &'static str;
    /// Cosa legge l'utente quando non e' chiaro quale.
    const UNCLEAR: &'static str;
    fn row(&self) -> Value;
}

impl Choice for WorkspaceBoard {
    const WHAT: &'static str = "workspace";
    const UNCLEAR: &'static str = "Non so quale workspace.";

    fn row(&self) -> Value {
        json!({ "id": self.view.workspace_id, "name": title(&self.name), "group": self.group })
    }
}

impl Choice for RemoteSession {
    const WHAT: &'static str = "session";
    const UNCLEAR: &'static str = "Non so quale sessione.";

    fn row(&self) -> Value {
        json!({
            "id": self.session.tab_id,
            "title": title(&self.session.title),
            "workspace": title(&self.workspace),
            "status": status(self),
            "runs_a_queue_task": self.session.worker,
        })
    }
}

impl Choice for Placed {
    const WHAT: &'static str = "task";
    const UNCLEAR: &'static str = "Non so quale task.";

    fn row(&self) -> Value {
        let task = &self.task.task;
        json!({ "id": task.id, "title": title(&task.title), "workspace": title(&self.workspace),
            "status": task.status().as_str() })
    }
}

/// Piu' candidati: il modello deve chiedere.
fn unclear<'a, T: Choice + 'a>(candidates: impl ExactSizeIterator<Item = &'a T>) -> Outcome {
    let total = candidates.len();
    let rows: Vec<Value> = candidates.take(LISTED_MAX).map(Choice::row).collect();
    let next = "Ask the user which one they mean, then call again with its id. Do not choose for them.";
    let result = json!({ "status": "unclear", "what": T::WHAT, "candidates": rows, "total": total, "next": next });
    Outcome::NotDone { result, told: T::UNCLEAR.to_string() }
}

/// Niente con quel nome: il modello puo' dire cosa c'e'.
pub fn not_found<T: Choice>(told: &str, existing: &[T]) -> Outcome {
    let rows: Vec<Value> = existing.iter().take(LISTED_MAX).map(Choice::row).collect();
    let result = json!({ "status": "not_found", "what": T::WHAT, "existing": rows });
    Outcome::NotDone { result, told: told.to_string() }
}

/// L'unico possibile, o la domanda da fare.
pub fn only<T: Choice + Clone>(candidates: &[T], none: &str) -> Step<T> {
    match candidates {
        [] => Err(not_found::<T>(none, &[])),
        [one] => Ok(one.clone()),
        many => Err(unclear(many.iter())),
    }
}

pub fn pick<T: Choice + Named + Clone>(asked: &str, items: &[T], care: Care, none: &str) -> Step<T> {
    match find(asked, items) {
        Found::Sure(item) => Ok(item.clone()),
        Found::Unsure(close) => match close.as_slice() {
            [one] if care == Care::Enough => Ok((*one).clone()),
            _ => Err(unclear(close.into_iter())),
        },
        Found::Nothing => Err(not_found(none, items)),
    }
}

/// Il workspace detto o, se non ne e' stato detto uno, l'unico che c'e'.
pub fn workspace(app: &dyn AssistantPort, asked: Option<&str>, care: Care) -> Step<WorkspaceBoard> {
    let boards = app.boards();
    match asked {
        Some(asked) => pick(asked, &boards, care, "Non trovo quel workspace."),
        None => only(&boards, "Non ci sono workspace."),
    }
}

/// L'archiviato da ripristinare: quello detto o, se non ne e' stato detto uno, l'unico che c'e'. Si cerca anche fra gli
/// attivi: il nome di uno di loro non deve finire su un archiviato che gli somiglia.
pub fn archived(app: &dyn AssistantPort, asked: Option<&str>) -> Step<WorkspaceBoard> {
    let mut known = app.archived_boards();
    let count = known.len();
    let Some(asked) = asked else { return only(&known, NONE_ARCHIVED) };
    known.extend(app.boards());
    let archived = &known[..count];
    let matching = match find(asked, &known) {
        Found::Sure(one) => vec![one],
        Found::Unsure(close) => close,
        Found::Nothing if archived.is_empty() => return Err(not_found(NONE_ARCHIVED, archived)),
        Found::Nothing => return Err(not_found("Non trovo quel workspace fra gli archiviati.", archived)),
    };
    let is_archived = |board: &&WorkspaceBoard| archived.iter().any(|other| other.id() == board.id());
    let (restorable, active): (Vec<_>, Vec<_>) = matching.into_iter().partition(is_archived);
    match restorable.as_slice() {
        [] => Err(already_active(&active, archived)),
        [one] => Ok((*one).clone()),
        _ => Err(unclear(restorable.into_iter())),
    }
}

/// Il nome detto e' di workspace attivi; il modello puo' dire quali sono invece archiviati.
fn already_active(active: &[&WorkspaceBoard], archived: &[WorkspaceBoard]) -> Outcome {
    let active: Vec<Value> = active.iter().take(LISTED_MAX).map(|board| board.row()).collect();
    let archived: Vec<Value> = archived.iter().take(LISTED_MAX).map(Choice::row).collect();
    let result = json!({ "status": "failed", "reason": "already active, not archived", "active": active,
        "archived": archived });
    Outcome::NotDone { result, told: ALREADY_ACTIVE.to_string() }
}

/// I workspace indicati: quello detto o, se non ne e' stato detto uno, tutti.
pub fn workspaces(app: &dyn AssistantPort, asked: Option<&str>) -> Step<Vec<WorkspaceBoard>> {
    match asked {
        Some(_) => workspace(app, asked, Care::Enough).map(|board| vec![board]),
        None => Ok(app.boards()),
    }
}

/// La sessione detta col titolo, col workspace o con entrambi.
pub fn session(
    app: &dyn AssistantPort,
    in_workspace: Option<&str>,
    asked: Option<&str>,
    care: Care,
) -> Step<RemoteSession> {
    let mut sessions = app.sessions();
    if in_workspace.is_some() {
        let board = workspace(app, in_workspace, care)?;
        sessions.retain(|session| session.workspace_id == board.view.workspace_id);
        if sessions.is_empty() {
            return Err(not_found::<RemoteSession>("In quel workspace non ci sono sessioni aperte.", &[]));
        }
    }
    match asked {
        Some(asked) => pick(asked, &sessions, care, "Non trovo quella sessione."),
        None => only(&sessions, "Non ci sono sessioni aperte."),
    }
}

/// I task delle code indicate.
pub fn tasks(boards: &[WorkspaceBoard]) -> Vec<Placed> {
    let of = |board: &WorkspaceBoard| -> Vec<Placed> {
        let place = |task: &TaskView| Placed {
            workspace_id: board.view.workspace_id.clone(),
            workspace: board.name.clone(),
            task: task.clone(),
        };
        board.view.tasks.iter().map(place).collect()
    };
    boards.iter().flat_map(of).collect()
}
