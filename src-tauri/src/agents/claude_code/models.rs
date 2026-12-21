//! Contratto `ModelCatalog` di Claude Code: gli alias dei modelli che consiglia.
//! Nessun comando elenca i modelli: gli alias puntano sempre all'ultima versione
//! della famiglia, quindi non c'e' nessun numero di versione da tenere aggiornato.

use super::ClaudeCode;
use crate::agents::{ModelCatalog, ModelOption, ModelTier, SuggestedModel};
use crate::platform::Target;

const SONNET: &str = "sonnet";
const OPUS: &str = "opus";
const FABLE: &str = "fable";
pub(super) const HAIKU: &str = "haiku";

/// Gli alias offerti nel composer, con l'etichetta che dice che seguono l'ultima versione.
const ALIASES: [(&str, &str); 4] =
    [(FABLE, "Fable (ultima)"), (OPUS, "Opus (ultima)"), (SONNET, "Sonnet (ultima)"), (HAIKU, "Haiku (ultima)")];

/// In ordine di preferenza dentro ogni fascia: per i lavori difficili il
/// predefinito resta Opus, Fable (piu' costoso) si sceglie a mano.
const SUGGESTED: &[SuggestedModel] = &[
    SuggestedModel { id: SONNET, label: "Sonnet", tier: ModelTier::Standard },
    SuggestedModel { id: OPUS, label: "Opus", tier: ModelTier::Strong },
    SuggestedModel { id: FABLE, label: "Fable", tier: ModelTier::Strong },
    SuggestedModel { id: HAIKU, label: "Haiku", tier: ModelTier::Standard },
];

impl ModelCatalog for ClaudeCode {
    fn suggested(&self) -> &'static [SuggestedModel] {
        SUGGESTED
    }

    fn available(&self, _target: &Target) -> Vec<ModelOption> {
        ALIASES.iter().map(|(id, label)| ModelOption::plain(id, label)).collect()
    }

    /// Senza modello esplicito sceglie Claude Code: l'app non passa `--model`.
    fn default_model(&self) -> Option<&'static str> {
        None
    }

    /// Claude Code accetta i suoi alias (`sonnet`, `opus`) e gli id completi
    /// (`claude-opus-4.1`): la regola e' la forma sicura come argomento, non
    /// un elenco chiuso che invecchierebbe a ogni nuovo modello.
    fn is_valid(&self, model: &str) -> bool {
        crate::validate::valid_model(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_opus_before_fable_for_strong_work() {
        let ids: Vec<_> = ClaudeCode.suggested().iter().map(|m| m.id).collect();
        assert_eq!(ids, [SONNET, OPUS, FABLE, HAIKU]);
        let strong = ClaudeCode.suggested().iter().filter(|m| m.tier == ModelTier::Strong).map(|m| m.id);
        assert_eq!(strong.collect::<Vec<_>>(), [OPUS, FABLE]);
    }

    #[test]
    fn offers_the_aliases_that_follow_the_latest_version() {
        let offered = ClaudeCode.available(&Target::Windows);
        let labels: Vec<_> = offered.iter().map(|m| (m.id.as_str(), m.label.as_str())).collect();
        assert_eq!(
            labels,
            [
                (FABLE, "Fable (ultima)"),
                (OPUS, "Opus (ultima)"),
                (SONNET, "Sonnet (ultima)"),
                (HAIKU, "Haiku (ultima)")
            ]
        );
        assert!(offered.iter().all(|m| ClaudeCode.is_valid(&m.id) && m.efforts.is_empty()));
    }

    #[test]
    fn leaves_the_default_to_claude_code() {
        assert_eq!(ClaudeCode.default_model(), None);
    }

    #[test]
    fn accepts_aliases_and_full_ids_but_not_unsafe_names() {
        for ok in [SONNET, "claude-opus-4.1", "claude-sonnet-4-5_x"] {
            assert!(ClaudeCode.is_valid(ok), "{ok}");
        }
        for bad in ["", "a b", "a;b", "a$b"] {
            assert!(!ClaudeCode.is_valid(bad), "{bad:?}");
        }
    }
}
