//! I workspace: cartelle di progetto (Windows o WSL) con le loro impostazioni.
//!
//! - `model`: il workspace e i suoi avvii; `worker_settings`: le impostazioni dei
//!   worker, per agente dove dipendono dall'agente;
//! - `delivery`, `repo_config`, `e2e`: configurazione di consegna e dei repository;
//! - `defaults`: predefiniti dell'app copiati nei workspace appena aggiunti;
//! - `validate`: validazione dei valori (errori tipizzati, vedi `crate::validate`);
//! - `store`, `migrations`: stato in memoria e persistenza su `workspaces.json`;
//! - `commands`, `launches`, `explorer`: comandi Tauri;
//! - `open_with`: "Apri in" VS Code e nel terminale (Windows, WSL, Linux);
//! - `groups`: gruppi di workspace (assegna, rinomina, sciogli, sposta);
//! - `imported`: workspace arrivati dall'export di un altro PC (validazione, aggiornamento);
//! - `location`: posizione del workspace (verifica, duplicati, cambio di cartella);
//! - `discovery`: cartelle di progetto non ancora collegate, per "Nuovo workspace";
//! - `settings_patch`: modifiche proposte dagli agenti;
//! - `target`: dove girano i comandi del workspace.

mod commands;
mod defaults;
mod delivery;
mod discovery;
mod e2e;
mod explorer;
mod groups;
mod imported;
mod launches;
mod location;
mod migrations;
mod model;
pub mod open_with;
mod repo_config;
mod settings_patch;
mod store;
mod target;
mod validate;
mod worker_settings;

pub use commands::*;
pub use defaults::*;
pub use delivery::{Delivery, DeliveryMode, MergeMethod};
pub use discovery::*;
pub use e2e::{E2eConfig, MAX_E2E_TIMEOUT_MIN, MIN_E2E_TIMEOUT_MIN};
pub use explorer::*;
pub use groups::*;
pub(crate) use imported::{checked_workspace, copy_settings};
pub use launches::*;
pub use location::*;
pub(crate) use migrations::take_legacy_worker_fields;
#[cfg(test)]
pub(crate) use model::Launch;
pub use model::Workspace;
pub use repo_config::RepoConfig;
pub(crate) use settings_patch::de_double_option;
pub use settings_patch::{apply_settings_patch, SettingsPatch, MAX_PATCH_AGENTS, MAX_PATCH_LAUNCHES, MAX_PATCH_REPOS};
pub use store::{load_from_disk, WorkspaceStore};
pub(crate) use store::{now_millis, WORKSPACES_FILE, WORKSPACE_ID_PREFIX, WORKSPACE_NOT_FOUND};
pub use validate::{
    MAX_COMMAND_LEN, MAX_LAUNCH_NAME_LEN, MAX_REPO_COMMANDS, MAX_REPO_COMMAND_LEN, MAX_REPO_PATH_LEN, MAX_RULES_LEN,
};
#[cfg(test)]
pub(crate) use worker_settings::AgentWorkerSettings;
