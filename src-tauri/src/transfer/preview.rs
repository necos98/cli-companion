//! Cio' che si mostra di un file prima di importarlo e, alla fine, il riepilogo.

use super::bundle::{Origin, Platform};
use super::config::{AppState, Config};
use super::merge::Merged;
use super::places::{roots, Place};
use crate::agents::{registry, PermissionMode};
use crate::workspaces::Workspace;
use serde::Serialize;
use ts_rs::TS;

/// Un comando che l'app potra' eseguire nel workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferCommand")]
pub struct ListedCommand {
    /// Quando: un avvio, la preparazione di un worktree, i test.
    pub place: String,
    pub command: String,
}

/// Comandi e permessi di un workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferWorkspaceCommands")]
pub struct WorkspaceCommands {
    pub id: String,
    pub workspace: String,
    /// Cosa possono fare i worker senza chiedere.
    #[ts(as = "PermissionMode")]
    pub permission: &'static str,
    /// Regole di permesso concesse, per agente.
    pub allow: Vec<String>,
    pub commands: Vec<ListedCommand>,
}

/// Un file aperto, non ancora applicato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferImportPreview")]
pub struct ImportPreview {
    pub id: String,
    pub file_name: String,
    pub app_version: String,
    #[ts(type = "number")]
    pub created_at: i64,
    pub platform: Platform,
    /// Proposta: sostituire su un PC senza workspace, unire sugli altri.
    pub replace: bool,
    pub settings: Vec<&'static str>,
    pub roles: Vec<String>,
    pub skills: Vec<String>,
    /// Cartelle che contengono i progetti, da cambiare in blocco.
    pub roots: Vec<Place>,
    /// Permesso dei worker dei nuovi workspace.
    #[ts(as = "Option<PermissionMode>")]
    pub default_permission: Option<&'static str>,
    pub commands: Vec<WorkspaceCommands>,
    pub notices: Vec<String>,
}

impl Config {
    /// Le impostazioni generali presenti.
    pub(super) fn setting_names(&self) -> Vec<&'static str> {
        [
            (self.workspace_defaults.is_some(), "Predefiniti dei nuovi workspace"),
            (self.launch_settings.is_some(), "Avvio predefinito e consumi"),
            (self.integrations.is_some(), "Agenti attivi"),
            (self.schedule.is_some(), "Orari e coda"),
            (self.notify_sounds.is_some(), "Suoni di notifica"),
            (self.dictation.is_some(), "Lingua e modello scelti per la dettatura"),
            (self.voice.is_some(), "Conversazione a voce con l'assistente"),
            (self.headroom.is_some(), "Headroom"),
            (self.search_folders.is_some(), "Cartelle in cui cercare i progetti"),
            (self.telegram_alerts.is_some(), "Avvisi di Telegram scelti"),
        ]
        .into_iter()
        .filter_map(|(present, name)| present.then_some(name))
        .collect()
    }

    pub(super) fn role_names(&self) -> Vec<String> {
        self.bots.iter().flat_map(|bots| &bots.agents).map(|bot| bot.name.clone()).collect()
    }

    pub(super) fn skill_names(&self) -> Vec<String> {
        self.skills.iter().map(|skill| skill.name.clone()).collect()
    }
}

pub(super) fn import_preview(
    id: String,
    file_name: String,
    origin: &Origin,
    config: &Config,
    local: &[Workspace],
    notices: Vec<String>,
) -> ImportPreview {
    let places: Vec<Place> = config.workspaces.iter().map(Place::of).collect();
    ImportPreview {
        id,
        file_name,
        app_version: origin.app_version.clone(),
        created_at: origin.created_at,
        platform: origin.platform,
        replace: local.is_empty(),
        settings: config.setting_names(),
        roles: config.role_names(),
        skills: config.skill_names(),
        roots: roots(places.iter()),
        default_permission: config.workspace_defaults.as_ref().map(|d| d.worker_permission.as_str()),
        commands: config.workspaces.iter().map(commands_of).collect(),
        notices,
    }
}

fn commands_of(ws: &Workspace) -> WorkspaceCommands {
    let listed = |place: String, command: &String| ListedCommand { place, command: command.clone() };
    let mut commands: Vec<ListedCommand> =
        ws.launches.iter().map(|launch| listed(format!("Avvio “{}”", launch.name), &launch.command)).collect();
    commands.extend(ws.shell.iter().map(|shell| listed("Shell dei terminali".to_string(), shell)));
    for (repo, config) in &ws.repos {
        let place = |what: &str| if repo == "." { what.to_string() } else { format!("{what} ({repo})") };
        commands.extend(config.setup.iter().map(|c| listed(place("Preparazione del worktree"), c)));
        commands.extend(config.cleanup.iter().map(|c| listed(place("Pulizia del worktree"), c)));
        commands.extend(config.e2e.iter().map(|e2e| listed(place("Test E2E"), &e2e.command)));
    }
    let allow = ws.worker.agents.iter().flat_map(|(agent, settings)| {
        let name = registry::find(agent).map_or(agent.as_str(), |i| i.display_name());
        settings.allow.iter().map(move |rule| format!("{name}: {rule}"))
    });
    WorkspaceCommands {
        id: ws.id.clone(),
        workspace: ws.name.clone(),
        permission: ws.worker.permission.as_str(),
        allow: allow.collect(),
        commands,
    }
}

/// Un workspace finito fra quelli da completare.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferImportedPending")]
pub struct ImportedPending {
    /// L'id che ha qui.
    pub id: String,
    /// L'id nell'export, quello del piano.
    pub exported_id: String,
}

/// Com'e' andato un import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferImportSummary")]
pub struct ImportSummary {
    pub added: usize,
    pub updated: usize,
    pub kept: usize,
    pub skipped: usize,
    pub pending: Vec<ImportedPending>,
    pub skills: usize,
    /// Progetti con task pronti, messi in pausa: i comandi e i permessi sono cambiati.
    pub paused: Vec<String>,
    pub notices: Vec<String>,
    /// Cio' che resta da fare a mano.
    pub todo: Vec<String>,
    /// La cartella con la configurazione di prima.
    pub backup: String,
}

pub(super) fn import_summary(merged: &Merged, config: &Config, paused: Vec<String>, backup: String) -> ImportSummary {
    let counts = &merged.counts;
    let pending = merged.pending.iter().cloned().map(|(id, exported_id)| ImportedPending { id, exported_id });
    ImportSummary {
        added: counts.added,
        updated: counts.updated,
        kept: counts.kept,
        skipped: counts.skipped,
        pending: pending.collect(),
        skills: merged.skills.len(),
        paused,
        notices: merged.notices.clone(),
        todo: todo(&merged.next, merged, config),
        backup,
    }
}

fn todo(next: &AppState, merged: &Merged, config: &Config) -> Vec<String> {
    let enabled = next.integrations.enabled.iter();
    let agents: Vec<&str> = enabled.filter_map(|id| registry::find(id).ok()).map(|i| i.display_name()).collect();
    let mut todo = vec![format!("Installa gli agenti ({}) e collegali da Impostazioni › Agenti", agents.join(", "))];
    if config.sources.values().any(|s| !s.repositories.is_empty()) {
        todo.push("Accedi a GitHub nel terminale con «gh auth login», anche nelle distro WSL che usi".to_string());
    }
    let waiting = |id: &str| merged.pending.iter().any(|(_, exported)| exported == id);
    let by_hand: Vec<&str> = config
        .workspaces
        .iter()
        .filter(|ws| waiting(&ws.id) && config.sources_of(&ws.id).repositories.is_empty())
        .map(|ws| ws.name.as_str())
        .collect();
    if !by_hand.is_empty() {
        todo.push(format!("Copia a mano i progetti senza repository: {}", by_hand.join(", ")));
    }
    todo.push("Collega di nuovo Telegram, se lo usi, da Impostazioni › Telegram".to_string());
    todo.push("Scarica il modello della dettatura, se la usi".to_string());
    if next.headroom.enabled {
        todo.push("Installa Headroom e riavvia l'app: le impostazioni importate lo attivano".to_string());
    }
    todo
}
