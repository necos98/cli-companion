//! `assistant.json`: con quali agenti l'utente ha acconsentito all'uso.

use crate::store::{adopt_envelope, data_dir, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use tauri::Manager;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantSettings {
    /// Le domande e i contenuti letti vanno al servizio dell'agente: senza un si' non parte nulla.
    #[serde(default)]
    pub enabled: bool,
    /// Gli agenti a cui ha detto si': cambiando agente cambia il servizio, e si chiede di nuovo.
    /// Vuoto con `enabled`: il si' e' di quando a saperlo fare era solo il primo agente registrato.
    #[serde(default)]
    pub agents: Vec<String>,
}

impl AssistantSettings {
    /// L'utente ha acconsentito a usare `agent`. `first`: il primo agente registrato.
    pub fn allows(&self, agent: &str, first: &str) -> bool {
        self.enabled && if self.agents.is_empty() { agent == first } else { self.agents.iter().any(|id| id == agent) }
    }

    pub fn allow(&mut self, agent: &str, first: &str) {
        if self.allows(agent, first) {
            return;
        }
        if self.enabled && self.agents.is_empty() {
            self.agents.push(first.to_string());
        }
        self.enabled = true;
        self.agents.push(agent.to_string());
    }
}

static SETTINGS_FILE: JsonFile<AssistantSettings> = JsonFile::new("assistant.json", &[adopt_envelope]);

pub type AssistantStore = JsonStore<AssistantSettings>;

pub fn new_store() -> AssistantStore {
    JsonStore::new(&SETTINGS_FILE)
}

pub fn load_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<AssistantStore>().load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, impostazioni dell'assistente non caricate: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_consent_is_for_one_agent_at_a_time() {
        let mut settings = AssistantSettings::default();
        assert!(!settings.allows("a", "a"));
        settings.allow("b", "a");
        assert!(settings.allows("b", "a") && !settings.allows("a", "a"));
        settings.allow("a", "a");
        settings.allow("a", "a");
        assert_eq!(settings.agents, ["b", "a"]);
    }

    #[test]
    fn a_consent_without_agents_is_for_the_first_one() {
        let mut settings: AssistantSettings = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert!(settings.allows("first", "first") && !settings.allows("other", "first"));
        settings.allow("other", "first");
        assert!(settings.allows("first", "first") && settings.allows("other", "first"));
    }
}
