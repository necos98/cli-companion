//! Il formato del file esportato: un JSON con, per ogni file di configurazione, la sua busta
//! versionata di `store`. Cosi' un export vecchio passa dalle stesse migrazioni del file, e uno piu'
//! recente si rifiuta. Chi legge non si fida di nulla: ogni valore ripassa dai controlli
//! dell'interfaccia, e basta un valore rifiutato per rifiutare il file.

use super::config::Config;
use super::places::Place;
use crate::agents::registry;
use crate::bots::{checked_bots, BotsFile};
use crate::git::{checked_repositories, RepoSource, WorkspaceSources};
use crate::notify_sounds::{self, NotifySoundKind};
use crate::store::JsonFile;
use crate::telegram::TelegramAlerts;
use crate::user_skills::{self, SkillInput};
use crate::validate::clip;
use crate::workspaces::{self, checked_workspace};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

const FORMAT: &str = "cli-companion-config";
pub(super) const FORMAT_VERSION: u32 = 1;
/// Dimensione massima del file: una configurazione ampia, con suoni e skill, ne usa pochi.
pub(super) const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_WORKSPACES: usize = 1000;
const MAX_SKILLS: usize = 500;
const MAX_REPOSITORIES: usize = 30;
/// Motivi per cui un progetto va copiato a mano, e la loro lunghezza.
const MAX_MANUAL: usize = 50;
const MAX_MANUAL_CHARS: usize = 1000;
const MAX_VERSION_CHARS: usize = 40;

const DAMAGED: &str = "il file è danneggiato o non è un export di cli-companion";

/// Il sistema su cui e' stato fatto l'export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, rename = "TransferPlatform")]
pub enum Platform {
    Windows,
    Linux,
}

impl Platform {
    pub(super) const CURRENT: Self = if cfg!(windows) { Self::Windows } else { Self::Linux };
}

/// Da dove arriva un export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Origin {
    pub app_version: String,
    pub created_at: i64,
    pub platform: Platform,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sources {
    repositories: Vec<RepoSource>,
    manual: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    format: String,
    version: u32,
    app_version: String,
    created_at: i64,
    platform: Platform,
    /// Le buste dei file di configurazione, per nome.
    files: BTreeMap<String, Value>,
    /// Di `telegram.json` si esportano solo gli avvisi scelti.
    telegram_alerts: Option<TelegramAlerts>,
    /// I suoni personalizzati (WAV in base64).
    sounds: BTreeMap<NotifySoundKind, String>,
    skills: Vec<SkillInput>,
    /// Da dove riscaricare i repository, per id di workspace.
    repositories: BTreeMap<String, Sources>,
}

/// Cio' che si legge prima del resto: un formato piu' recente puo' avere campi che non conosciamo.
#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

/// I file di configurazione con il loro formato, uno per campo di `Config`: scrittura e lettura
/// passano entrambe da qui.
macro_rules! config_files {
    ($apply:ident) => {
        $apply!(
            workspace_defaults: workspaces::defaults_file(),
            launch_settings: crate::launch_settings::file(),
            bots: crate::bots::file(),
            integrations: crate::agents::integrations_json().file(),
            schedule: &crate::schedule::SCHEDULE_FILE,
            notify_sounds: notify_sounds::file(),
            dictation: crate::dictation::file(),
            voice: crate::voice::file(),
            headroom: crate::headroom::json_store().file(),
            search_folders: &workspaces::SEARCH_FOLDERS_FILE,
        )
    };
}

/// Il testo del file. La configurazione deve essere gia' valida: chi esporta la rilegge con `read`.
pub(super) fn write(origin: &Origin, config: &Config) -> Result<String, String> {
    let mut files = BTreeMap::new();
    put(&mut files, &workspaces::WORKSPACES_FILE, Some(&config.workspaces))?;
    macro_rules! put_all {
        ($($field:ident: $file:expr,)*) => { $(put(&mut files, $file, config.$field.as_ref())?;)* };
    }
    config_files!(put_all);
    let bundle = Bundle {
        format: FORMAT.to_string(),
        version: FORMAT_VERSION,
        app_version: origin.app_version.clone(),
        created_at: origin.created_at,
        platform: origin.platform,
        files,
        telegram_alerts: config.telegram_alerts,
        sounds: config.sounds.iter().map(|(kind, bytes)| (*kind, BASE64.encode(bytes))).collect(),
        skills: config.skills.clone(),
        repositories: config
            .sources
            .iter()
            .map(|(id, s)| (id.clone(), Sources { repositories: s.repositories.clone(), manual: s.manual.clone() }))
            .collect(),
    };
    let text = serde_json::to_string_pretty(&bundle).map_err(|e| format!("export non composto: {e}"))?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(format!("la configurazione supera il massimo di {} MB", MAX_FILE_BYTES / 1024 / 1024));
    }
    Ok(text)
}

fn put<T: Serialize + DeserializeOwned + Default>(
    files: &mut BTreeMap<String, Value>,
    file: &JsonFile<T>,
    value: Option<&T>,
) -> Result<(), String> {
    if let Some(value) = value {
        files.insert(file.name().to_string(), file.to_envelope(value)?);
    }
    Ok(())
}

/// Un export letto e validato.
#[derive(Debug)]
pub(super) struct Opened {
    pub origin: Origin,
    pub config: Config,
    /// Cio' che questa versione dell'app non conosce e non importa.
    pub notices: Vec<String>,
}

/// Legge il contenuto di un file non fidato. Non scrive nulla.
pub(super) fn read(bytes: &[u8]) -> Result<Opened, String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(format!("il file supera il massimo di {} MB", MAX_FILE_BYTES / 1024 / 1024));
    }
    let header: Header = serde_json::from_slice(bytes).map_err(|_| DAMAGED.to_string())?;
    if header.format != FORMAT {
        return Err(DAMAGED.to_string());
    }
    if header.version > FORMAT_VERSION {
        return Err("il file è stato creato da una versione più recente dell'app: aggiornala, poi riprova".to_string());
    }
    // La riga e la colonna bastano a chi indaga; il messaggio di serde puo' citare il contenuto.
    let bundle: Bundle =
        serde_json::from_slice(bytes).map_err(|e| format!("{DAMAGED} (riga {}, colonna {})", e.line(), e.column()))?;
    open(bundle)
}

fn open(mut bundle: Bundle) -> Result<Opened, String> {
    if bundle.app_version.chars().count() > MAX_VERSION_CHARS || bundle.app_version.chars().any(char::is_control) {
        return Err(DAMAGED.to_string());
    }
    let mut notices = Vec::new();
    let mut config = Config { telegram_alerts: bundle.telegram_alerts, ..Config::default() };
    let workspaces = take(&mut bundle.files, &workspaces::WORKSPACES_FILE)?.unwrap_or_default();
    macro_rules! take_all {
        ($($field:ident: $file:expr,)*) => { $(config.$field = take(&mut bundle.files, $file)?;)* };
    }
    config_files!(take_all);
    if let Some(name) = bundle.files.keys().next() {
        return Err(format!(
            "il file contiene impostazioni che questa versione non conosce ({}): aggiorna l'app",
            clip(name)
        ));
    }
    config.workspaces = checked_workspaces(workspaces, &mut notices)?;
    config.sources = checked_sources(bundle.repositories, &config)?;
    if let Some(bots) = config.bots.take() {
        let (agents, unknown) = checked_bots(bots.agents)?;
        config.bots = Some(BotsFile { agents });
        notices.extend(unknown);
    }
    check_settings(&mut config, &mut notices)?;
    config.sounds = checked_sounds(bundle.sounds)?;
    config.notify_sounds = match config.notify_sounds.take() {
        Some(sounds) => Some(notify_sounds::with_custom(sounds, &config.sounds)?),
        None => None,
    };
    config.skills = checked_skills(bundle.skills)?;
    let origin = Origin { app_version: bundle.app_version, created_at: bundle.created_at, platform: bundle.platform };
    Ok(Opened { origin, config, notices })
}

fn take<T: Serialize + DeserializeOwned + Default>(
    files: &mut BTreeMap<String, Value>,
    file: &JsonFile<T>,
) -> Result<Option<T>, String> {
    let Some(raw) = files.remove(file.name()) else { return Ok(None) };
    // Il motivo di `store` puo' citare il contenuto: si dice solo quale file.
    file.parse_envelope(raw)
        .map(Some)
        .map_err(|_| format!("{} contiene dati non validi o di una versione più recente dell'app", file.name()))
}

fn checked_workspaces(
    list: Vec<workspaces::Workspace>,
    notices: &mut Vec<String>,
) -> Result<Vec<workspaces::Workspace>, String> {
    if list.len() > MAX_WORKSPACES {
        return Err(format!("il file contiene più di {MAX_WORKSPACES} workspace"));
    }
    let mut ids = HashSet::new();
    let mut checked = Vec::with_capacity(list.len());
    for ws in list {
        let mut found = checked_workspace(ws)?;
        let ws = &mut found.workspace;
        let place = Place::of(ws).checked().map_err(|e| format!("workspace “{}”: {e}", clip(&ws.name)))?;
        place.apply_to(ws);
        if !ids.insert(ws.id.clone()) {
            return Err(format!("workspace “{}”: id ripetuto", clip(&ws.name)));
        }
        notices.append(&mut found.notices);
        checked.push(found.workspace);
    }
    Ok(checked)
}

fn checked_sources(
    sources: BTreeMap<String, Sources>,
    config: &Config,
) -> Result<BTreeMap<String, WorkspaceSources>, String> {
    let names: HashMap<&str, &str> = config.workspaces.iter().map(|ws| (ws.id.as_str(), ws.name.as_str())).collect();
    let mut checked = BTreeMap::new();
    for (id, Sources { repositories, manual }) in sources {
        let too_long = manual.iter().any(|why| why.chars().count() > MAX_MANUAL_CHARS);
        let Some(name) = names.get(id.as_str()) else { return Err(DAMAGED.to_string()) };
        if repositories.len() > MAX_REPOSITORIES || manual.len() > MAX_MANUAL || too_long {
            return Err(DAMAGED.to_string());
        }
        let repositories =
            checked_repositories(repositories).map_err(|e| format!("workspace “{}”: {e}", clip(name)))?;
        checked.insert(id, WorkspaceSources { repositories, manual });
    }
    Ok(checked)
}

/// Le impostazioni che i loro file normalizzano solo quando le si cambia.
fn check_settings(config: &mut Config, notices: &mut Vec<String>) -> Result<(), String> {
    if let Some(defaults) = &mut config.workspace_defaults {
        defaults.delivery = defaults.delivery.normalized();
    }
    if let Some(headroom) = &mut config.headroom {
        // L'eseguibile e' un percorso di quel PC: non si accetta da un file.
        headroom.executable.clear();
        headroom.validate()?;
    }
    config.voice = config.voice.take().map(crate::voice::VoiceSettings::normalized);
    if let Some(integrations) = &mut config.integrations {
        for id in integrations.enabled.iter().filter(|id| registry::find(id).is_err()) {
            notices.push(format!("L'agente “{}” non c'è in questa versione dell'app", clip(id)));
        }
        *integrations = crate::agents::known_integrations(integrations);
    }
    if let Some(folders) = &mut config.search_folders {
        let checked: Result<Vec<String>, String> =
            folders.chosen().iter().map(|path| Ok(Place::local(path.clone()).well_formed()?.path)).collect();
        *folders = workspaces::SavedFolders::exported(checked?)?;
    }
    Ok(())
}

fn checked_sounds(sounds: BTreeMap<NotifySoundKind, String>) -> Result<super::config::CustomSounds, String> {
    let decode = |text: String| BASE64.decode(text).map_err(|_| "un suono del file non è leggibile".to_string());
    sounds.into_iter().map(|(kind, text)| Ok((kind, decode(text)?))).collect()
}

fn checked_skills(skills: Vec<SkillInput>) -> Result<Vec<SkillInput>, String> {
    if skills.len() > MAX_SKILLS {
        return Err(format!("il file contiene più di {MAX_SKILLS} skill"));
    }
    let mut names = HashSet::new();
    for skill in &skills {
        // `validate` risponde in inglese: il suo testo e' per il modello.
        if user_skills::validate(skill).is_err() || !names.insert(skill.name.as_str()) {
            return Err(format!("la skill “{}” non è valida o è ripetuta", clip(&skill.name)));
        }
    }
    Ok(skills)
}
