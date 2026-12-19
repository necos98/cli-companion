//! L'export: la configurazione di questo PC, e l'anteprima di cio' che il file conterra'.

use super::bundle::{self, Origin, Platform};
use super::config::{AppState, Config, CustomSounds};
use super::data_files::{Exclusion, EXCLUSIONS};
use super::suspects::{self, Suspect};
use crate::git::{RepoSource, WorkspaceSources};
use crate::headroom::HeadroomSettings;
use crate::telegram::TelegramAlerts;
use crate::user_skills::{self, SkillInput};
use crate::workspaces::Workspace;
use chrono::{DateTime, Local};
use serde::Serialize;
use std::path::Path;
use ts_rs::TS;

const SECRET_ADDRESS: &str = "l'indirizzo del repository contiene un segreto";

/// Un workspace dell'export e cosa servira' per ritrovarne la cartella.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferExportedWorkspace")]
pub struct ExportedWorkspace {
    pub id: String,
    pub name: String,
    pub archived: bool,
    pub repositories: Vec<RepoSource>,
    /// Perche' il progetto, o una sua parte, va copiato a mano.
    pub manual: Vec<String>,
}

/// Cosa contiene il file, prima di salvarlo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferExportPreview")]
pub struct ExportPreview {
    pub id: String,
    pub settings: Vec<&'static str>,
    pub workspaces: Vec<ExportedWorkspace>,
    pub roles: Vec<String>,
    pub skills: Vec<String>,
    pub exclusions: Vec<Exclusion>,
    pub suspects: Vec<Suspect>,
    pub notices: Vec<String>,
}

/// Un export pronto: si salva esattamente cio' che si e' mostrato.
#[derive(Debug)]
pub(super) struct Export {
    pub file_name: String,
    pub text: String,
}

/// Cio' che non sta negli store.
#[derive(Default)]
pub(super) struct Extras {
    pub telegram_alerts: TelegramAlerts,
    pub sounds: CustomSounds,
    pub skills: Vec<SkillInput>,
}

/// La configurazione da esportare. `sources` legge i repository di un elenco di workspace; quelli in
/// attesa di una cartella tengono gli indirizzi con cui sono arrivati.
pub(super) fn collect(
    state: AppState,
    extras: Extras,
    sources: impl FnOnce(&[Workspace]) -> Vec<WorkspaceSources>,
) -> Config {
    let found = sources(&state.workspaces);
    let mut config = Config {
        sources: state.workspaces.iter().map(|ws| ws.id.clone()).zip(found).collect(),
        workspaces: state.workspaces,
        workspace_defaults: Some(state.workspace_defaults),
        launch_settings: Some(state.launch_settings),
        bots: Some(state.bots),
        integrations: Some(state.integrations),
        schedule: Some(state.schedule),
        notify_sounds: Some(state.notify_sounds),
        sounds: extras.sounds,
        dictation: Some(state.dictation),
        voice: Some(state.voice),
        // L'eseguibile e' un percorso di questo PC.
        headroom: Some(HeadroomSettings { executable: String::new(), ..state.headroom }),
        search_folders: Some(state.search_folders),
        telegram_alerts: Some(extras.telegram_alerts),
        skills: extras.skills,
    };
    for pending in state.pending {
        let sources = WorkspaceSources { repositories: pending.repositories, manual: pending.manual };
        config.sources.insert(pending.workspace.id.clone(), sources);
        config.workspaces.push(pending.workspace);
    }
    config.sources.values_mut().for_each(drop_secret_addresses);
    config
}

/// Un token puo' stare anche fuori dalle credenziali dell'indirizzo, per esempio nel percorso.
fn drop_secret_addresses(sources: &mut WorkspaceSources) {
    let WorkspaceSources { repositories, manual } = sources;
    repositories.retain(|source| {
        let secret = suspects::looks_secret(&source.address).is_some();
        if secret {
            manual.push(format!("{}: {SECRET_ADDRESS}", source.repo));
        }
        !secret
    });
}

/// Le skill dell'archivio; una illeggibile si segnala e non ferma le altre. Bloccante.
pub(super) fn read_skills(dir: &Path, notices: &mut Vec<String>) -> Vec<SkillInput> {
    let store = user_skills::store_dir(dir);
    let listed = user_skills::list(&store).unwrap_or_else(|e| {
        log::warn!("skill non elencate per l'export: {e}");
        notices.push("Le skill non si leggono: non sono incluse".to_string());
        Vec::new()
    });
    let mut skills = Vec::with_capacity(listed.len());
    for skill in listed {
        match user_skills::read(&store, &skill.name) {
            Ok(skill) => skills.push(skill),
            Err(e) => {
                log::warn!("skill {} non inclusa nell'export: {e}", skill.name);
                notices.push(format!("La skill “{}” non si legge: non è inclusa", skill.name));
            }
        }
    }
    skills
}

/// Compone il file e la sua anteprima. Il file si rilegge come lo leggera' l'altro PC: se non fosse
/// importabile lo si scopre adesso.
pub(super) fn prepare(
    id: String,
    config: &Config,
    now: DateTime<Local>,
    mut notices: Vec<String>,
) -> Result<(ExportPreview, Export), String> {
    let origin = Origin {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        created_at: now.timestamp_millis(),
        platform: Platform::CURRENT,
    };
    let text = bundle::write(&origin, config)?;
    let opened = bundle::read(text.as_bytes()).map_err(|e| format!("la configurazione non si può esportare: {e}"))?;
    notices.extend(opened.notices);
    let config = &opened.config;
    let workspaces = config.workspaces.iter().map(|ws| {
        let WorkspaceSources { repositories, manual } = config.sources_of(&ws.id);
        ExportedWorkspace { id: ws.id.clone(), name: ws.name.clone(), archived: ws.archived, repositories, manual }
    });
    let preview = ExportPreview {
        id,
        settings: config.setting_names(),
        workspaces: workspaces.collect(),
        roles: config.role_names(),
        skills: config.skill_names(),
        exclusions: EXCLUSIONS.to_vec(),
        suspects: suspects::find(config),
        notices,
    };
    let file_name = format!("cli-companion-{}.json", now.format("%Y-%m-%d"));
    Ok((preview, Export { file_name, text }))
}
