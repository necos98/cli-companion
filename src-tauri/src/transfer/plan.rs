//! L'esito di ogni workspace di un export su questo PC. Non scrive nulla.

use super::config::Config;
use super::parallel;
use super::places::{remap, Host, Place, RootMapping};
use crate::git::{FolderState, RepoSource};
use crate::workspaces::Workspace;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use ts_rs::TS;

/// Massimo di radici cambiate in una richiesta.
const MAX_MAPPINGS: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, rename = "TransferOutcome")]
pub enum Outcome {
    /// La cartella c'e'.
    Found,
    /// La cartella manca o e' vuota, e i repository si possono clonare.
    Clone,
    /// La cartella va scelta o copiata a mano.
    Choose,
    /// Questo PC ha gia' il workspace.
    Existing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, rename = "TransferAction")]
pub enum Action {
    Import,
    Skip,
    /// Un workspace che c'e' gia': resta com'e'.
    Keep,
    /// Un workspace che c'e' gia': prende le impostazioni del file.
    Update,
}

/// Cosa fare di un workspace, se diverso da quanto proposto.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[ts(export, rename = "TransferWorkspaceChoice")]
pub struct WorkspaceChoice {
    pub id: String,
    /// Una cartella scelta a mano, al posto di quella ricavata dalle radici.
    pub place: Option<Place>,
    pub action: Option<Action>,
}

/// Le scelte dell'utente su un import.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[ts(export, rename = "TransferImportRequest")]
pub struct ImportRequest {
    /// Le impostazioni generali del file sostituiscono quelle di questo PC; altrimenti si aggiungono.
    pub replace: bool,
    pub mappings: Vec<RootMapping>,
    pub workspaces: Vec<WorkspaceChoice>,
}

/// Un workspace dell'export come arriverebbe qui.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferPlannedWorkspace")]
pub struct PlannedWorkspace {
    /// L'id nell'export.
    pub id: String,
    pub name: String,
    pub group: Option<String>,
    pub archived: bool,
    pub place: Place,
    pub outcome: Outcome,
    /// Perche' la cartella va scelta.
    pub reason: Option<String>,
    /// Il workspace di questo PC che gli corrisponde: id e nome.
    pub existing_id: Option<String>,
    pub existing_name: Option<String>,
    pub action: Action,
    pub repositories: Vec<RepoSource>,
    pub manual: Vec<String>,
}

/// Chi sa dire se una cartella c'e' (nell'app, il disco e WSL).
pub(super) type Probe<'a> = &'a (dyn Fn(&Workspace) -> Result<FolderState, String> + Sync);

/// Bloccante: legge lo stato delle cartelle con `probe`.
pub(super) fn plan(
    config: &Config,
    request: &ImportRequest,
    local: &[Workspace],
    host: &Host,
    probe: Probe,
) -> Result<Vec<PlannedWorkspace>, String> {
    let choices = checked_choices(config, request)?;
    let mappings = checked_mappings(&request.mappings)?;
    let mut matched = HashSet::new();
    let mut taken: HashMap<_, String> = HashMap::new();
    let mut planned = Vec::with_capacity(config.workspaces.len());
    for ws in &config.workspaces {
        let choice = choices.get(ws.id.as_str());
        // Anche quella ricavata dalle radici: da Linux a Windows un `\` nel nome diventa un separatore.
        let place = choice.and_then(|c| c.place.clone()).unwrap_or_else(|| remap(&Place::of(ws), &mappings));
        let place = place.checked().map_err(|e| format!("{}: {e}", ws.name))?;
        let existing = find_existing(ws, &place, local).filter(|here| matched.insert(here.id.clone()));
        let action = action(existing.is_some(), choice.and_then(|c| c.action));
        let twin = if action == Action::Skip { None } else { taken.insert(place.key(), ws.name.clone()) };
        let reason = twin.map(|name| format!("è la stessa cartella di “{name}”")).or_else(|| host.refusal(&place));
        let sources = config.sources_of(&ws.id);
        planned.push(PlannedWorkspace {
            id: ws.id.clone(),
            name: ws.name.clone(),
            group: ws.group.clone(),
            archived: ws.archived,
            place,
            outcome: if existing.is_some() { Outcome::Existing } else { Outcome::Choose },
            reason: if existing.is_some() { None } else { reason },
            existing_id: existing.map(|here| here.id.clone()),
            existing_name: existing.map(|here| here.name.clone()),
            action,
            repositories: sources.repositories,
            manual: sources.manual,
        });
    }
    look_for_folders(config, &mut planned, probe);
    Ok(planned)
}

fn checked_choices<'a>(
    config: &Config,
    request: &'a ImportRequest,
) -> Result<HashMap<&'a str, &'a WorkspaceChoice>, String> {
    let known: HashSet<&str> = config.workspaces.iter().map(|ws| ws.id.as_str()).collect();
    if request.workspaces.iter().any(|choice| !known.contains(choice.id.as_str())) {
        return Err("la scelta riguarda un workspace che non è nel file".to_string());
    }
    Ok(request.workspaces.iter().map(|choice| (choice.id.as_str(), choice)).collect())
}

pub(super) fn checked_mappings(mappings: &[RootMapping]) -> Result<Vec<RootMapping>, String> {
    if mappings.len() > MAX_MAPPINGS {
        return Err(format!("al massimo {MAX_MAPPINGS} cartelle da cambiare"));
    }
    let checked = |m: &RootMapping| {
        let to = m.to.clone().checked().map_err(|e| format!("{e}: {}", m.to.path))?;
        Ok(RootMapping { from: m.from.clone().checked()?, to })
    };
    mappings.iter().map(checked).collect()
}

/// Lo stesso workspace: stessa cartella o, se qui la si e' spostata, stessa origine (id e data).
fn find_existing<'a>(ws: &Workspace, place: &Place, local: &'a [Workspace]) -> Option<&'a Workspace> {
    let key = place.key();
    local
        .iter()
        .find(|here| Place::of(here).key() == key)
        .or_else(|| local.iter().find(|here| is_same_origin(here, ws)))
}

pub(super) fn is_same_origin(a: &Workspace, b: &Workspace) -> bool {
    a.id == b.id && a.created_at == b.created_at
}

fn action(exists: bool, chosen: Option<Action>) -> Action {
    match (exists, chosen) {
        (true, Some(Action::Update)) => Action::Update,
        (true, _) => Action::Keep,
        (false, Some(Action::Skip)) => Action::Skip,
        (false, _) => Action::Import,
    }
}

/// L'esito di chi non ha gia' un motivo per cui la cartella va scelta.
fn look_for_folders(config: &Config, planned: &mut [PlannedWorkspace], probe: Probe) {
    let is_open = |p: &PlannedWorkspace| p.outcome == Outcome::Choose && p.reason.is_none();
    let mut wanted: Vec<(usize, Workspace)> = Vec::new();
    for (index, (planned, ws)) in planned.iter().zip(&config.workspaces).enumerate() {
        if is_open(planned) {
            let mut ws = ws.clone();
            planned.place.clone().apply_to(&mut ws);
            wanted.push((index, ws));
        }
    }
    let states = parallel::map(&wanted, |(_, ws)| probe(ws));
    for ((index, _), state) in wanted.iter().zip(states) {
        let workspace = &mut planned[*index];
        (workspace.outcome, workspace.reason) = match state {
            Ok(FolderState::Full) => (Outcome::Found, None),
            Ok(_) if !workspace.repositories.is_empty() => (Outcome::Clone, None),
            Ok(FolderState::Empty) => (Outcome::Found, None),
            Ok(FolderState::Missing) => (Outcome::Choose, Some("la cartella non c'è".to_string())),
            Err(e) => (Outcome::Choose, Some(e)),
        };
    }
}
