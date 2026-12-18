//! Bot: i Bot-agente (`agents`, "Ruoli" nell'interfaccia), agenti
//! specializzati e globali, ciascuno con agente, modello, effort e skill.
//! Persistenza in `bots.json` tramite `store` (busta versionata, backup datati
//! se il file e' corrotto).
//!
//! I nomi delle sessioni (Bolt, Pixel...) vengono da un elenco fisso
//! (`DEFAULT_NAMES`), non piu' configurabile: il nome di un tab e' anche la sua
//! identita' salvata in `session.json` dal frontend, che lo riceve da
//! `get_bot_settings`. Pool modificata dall'utente e immagini sono state tolte
//! nella 0.32 (passo 8 -> 9 di `migrations`). Un file per responsabilita':
//! - `agent`: i tipi del Bot-agente;
//! - `presets`: i Bot predefiniti, `migrations`: i passi che li portano nei file esistenti;
//! - `validate`: la validazione dei campi, `catalog`: gli agenti che si possono usare;
//! - `agent_bots`: le operazioni pure sull'elenco, `commands`: i comandi Tauri;
//! - `resolve`: da un Bot ad agente, modello, effort e skill di un lancio;
//! - `launches`: le voci del menu di avvio e il lancio di un Bot in un tab;
//! - `engineering_standard`: lo standard di ingegneria dei Bot `work` avviati in un tab;
//! - `skills`: le skill selezionabili per l'interfaccia;
//! - `derived`: i Bot derivati da un predefinito con un agente fissato;
//! - `imported`: i Bot arrivati dall'export di un altro PC;
//! - `launch_refs`: gli avvii predefiniti da azzerare quando un Bot viene eliminato.

mod agent;
mod agent_bots;
mod catalog;
pub mod commands;
mod derived;
mod engineering_standard;
mod imported;
mod launch_refs;
mod launches;
mod migrations;
mod presets;
pub mod resolve;
mod skills;
mod validate;

pub use agent::{AgentBot, SkillRef};
pub use catalog::AgentCatalog;
pub(crate) use derived::derived_bot;
pub(crate) use imported::{checked_bots, merge_bots};
pub use launches::{bot_launch_id, BOT_LAUNCH_PREFIX};
#[cfg(test)]
pub(crate) use presets::default_bots as default_agent_bots;

use crate::store::{adopt_envelope, data_dir, Decoded, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, State};
use ts_rs::TS;

/// I nomi delle sessioni, in ordine: fissi, non si modificano.
const DEFAULT_NAMES: [&str; 40] = [
    "Bolt", "Pixel", "Gizmo", "Sprocket", "Widget", "Byte", "Nova", "Cog", "Rusty", "Chip", "Echo", "Flux", "Glitch",
    "Hex", "Ion", "Jolt", "Kilo", "Loop", "Mochi", "Nano", "Orbit", "Patch", "Quark", "Ratchet", "Servo", "Tesla",
    "Unit", "Volt", "Watt", "Zippy", "Blip", "Cosmo", "Dynamo", "Fizz", "Gadget", "Rivet", "Spark", "Tinker", "Turbo",
    "Zed",
];

/// Il contenuto di `bots.json`: i Bot-agente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotsFile {
    /// I Bot-agente: i predefiniti arrivano con le migrazioni; `general` c'e'
    /// sempre (lo rimette `decode_settings`).
    #[serde(default = "presets::default_bots")]
    pub agents: Vec<AgentBot>,
}

impl Default for BotsFile {
    fn default() -> Self {
        Self { agents: presets::default_bots() }
    }
}

/// Cio' che il frontend riceve: i nomi delle sessioni e i Bot-agente salvati.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BotSettings {
    /// I nomi delle sessioni (`DEFAULT_NAMES`), sempre gli stessi.
    pub names: Vec<String>,
    pub agents: Vec<AgentBot>,
}

impl BotSettings {
    fn of(file: BotsFile) -> Self {
        Self { names: default_names(), agents: file.agents }
    }
}

fn default_names() -> Vec<String> {
    DEFAULT_NAMES.iter().map(|n| n.to_string()).collect()
}

/// v1: la busta; v2: i Bot-agente predefiniti; v3: i tipi di task dei Bot, Reviewer e Planner;
/// v4: Quick Answer e Bug Fixer; v5: i `task` esclusivi di General e Planner;
/// v6: Researcher, Test Writer, Docs Writer e Refactorer; v7: Git Operator e Release, spenti;
/// v8: Project Manager; v9: via pool dei nomi, immagini e interruttore dell'Ufficio.
const MIGRATIONS: [crate::store::Migration; 9] = [
    adopt_envelope,
    migrations::add_agent_bots,
    migrations::add_task_kinds,
    migrations::add_answer_and_fix_bots,
    migrations::exclusive_general_and_planner_tasks,
    migrations::add_research_and_work_bots,
    migrations::add_git_and_release_bots,
    migrations::add_project_manager_bot,
    migrations::drop_name_pool_and_images,
];

static SETTINGS_FILE: JsonFile<BotsFile> = JsonFile::new("bots.json", &MIGRATIONS).decoded_with(decode_settings);

/// Lettura intera, poi il Bot `general` rimesso se un file scritto a mano lo ha tolto.
fn decode_settings(data: Value) -> Result<Decoded<BotsFile>, String> {
    let mut value: BotsFile = serde_json::from_value(data).map_err(|e| format!("dati non validi: {e}"))?;
    presets::ensure_general(&mut value.agents);
    Ok(Decoded { value, dropped: Vec::new() })
}

/// Il formato su disco, per `transfer`.
pub(crate) fn file() -> &'static JsonFile<BotsFile> {
    &SETTINGS_FILE
}

pub type BotSettingsStore = JsonStore<BotsFile>;

pub fn new_store() -> BotSettingsStore {
    JsonStore::new(&SETTINGS_FILE)
}

pub fn load_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<BotSettingsStore>().load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, impostazioni dei bot non caricate: {e}"),
    }
}

/// Le voci di lancio dei Bot abilitati salvati (vedi `launches::enabled_launch_ids`).
pub fn enabled_launch_ids(app: &AppHandle) -> Vec<String> {
    app.state::<BotSettingsStore>().read(|s| launches::enabled_launch_ids(&s.agents))
}

/// I Bot-agente salvati, anche i disabilitati: chi li usa sceglie e verifica.
pub fn agent_bots(app: &AppHandle) -> Vec<AgentBot> {
    app.state::<BotSettingsStore>().read(|s| s.agents.clone())
}

#[tauri::command]
pub fn get_bot_settings(state: State<BotSettingsStore>) -> BotSettings {
    BotSettings::of(state.get())
}

/// Applica `f`, salva e solo poi aggiorna la memoria (se il salvataggio fallisce
/// lo stato resta invariato). Se `f` fallisce non salva nulla.
fn update(app: &AppHandle, f: impl FnOnce(&mut BotsFile) -> Result<(), String>) -> Result<BotSettings, String> {
    let dir = data_dir(app)?;
    app.state::<BotSettingsStore>().update(&dir, f).map(BotSettings::of)
}

#[cfg(test)]
mod tests;
