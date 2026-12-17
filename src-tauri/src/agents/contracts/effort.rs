//! Contratto dell'effort: il livello di ragionamento che l'agente dedica a una
//! sessione e come si chiede nella sua riga di comando.

use crate::platform::Target;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Livello di ragionamento del modello. Il vocabolario e' del core: ogni agente
/// dichiara quali livelli sa applicare (`EffortLevels::levels`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Effort {
    Off,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
    Ultra,
    Persistent,
}

impl Effort {
    /// I livelli comuni, dal piu' basso.
    pub const ALL: [Effort; 5] = [Effort::Low, Effort::Medium, Effort::High, Effort::XHigh, Effort::Max];

    /// Testo sul filo e nelle righe di comando: lo stesso di serde.
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Off => "off",
            Effort::Minimal => "minimal",
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::XHigh => "xhigh",
            Effort::Max => "max",
            Effort::Ultra => "ultra",
            Effort::Persistent => "persistent",
        }
    }
}

/// Un livello di ragionamento che l'agente offre nel suo vocabolario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EffortOption {
    /// Nome come lo capisce l'agente (`low`, `xhigh`...).
    pub id: String,
    pub description: Option<String>,
}

impl EffortOption {
    pub fn plain(id: &str) -> Self {
        Self { id: id.to_string(), description: None }
    }
}

/// Effort di un agente.
pub trait EffortLevels: Sync {
    /// Livelli che l'agente sa applicare, dal piu' basso (mai vuoto).
    fn levels(&self) -> &'static [Effort];

    /// Livelli che l'agente offre adesso nel `target`, dal piu' basso, nel suo
    /// vocabolario (letti dall'agente stesso se lo sa dire). Vuoto = nessuno.
    /// Come `ModelCatalog::available`: puo' lanciare processi, il core li
    /// tiene un'ora. Per default sono `levels`.
    fn choices(&self, _target: &Target) -> Vec<EffortOption> {
        self.levels().iter().map(|level| EffortOption::plain(level.as_str())).collect()
    }

    /// Argomenti da aggiungere alla riga di comando per il livello `effort`.
    /// Chiamato solo con un livello di `levels`; `None` = non rappresentabile.
    fn command_args(&self, effort: Effort) -> Option<String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effort_text_matches_serde_for_every_level() {
        for effort in [Effort::Off, Effort::Minimal, Effort::Ultra, Effort::Persistent].into_iter().chain(Effort::ALL) {
            assert_eq!(serde_json::to_value(effort).unwrap(), effort.as_str());
            let parsed: Effort = serde_json::from_value(effort.as_str().into()).unwrap();
            assert_eq!(parsed, effort);
        }
    }

    #[test]
    fn effort_rejects_values_outside_the_enum() {
        for bad in ["", "LOW", "unknown", "high --x", "x-high"] {
            assert!(serde_json::from_value::<Effort>(bad.into()).is_err(), "{bad:?}");
        }
    }
}
