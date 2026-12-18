//! Cio' che un agente chiede all'utente, in forma neutra: domande con opzioni, un
//! piano da approvare, un modulo. Ogni integrazione traduce nei suoi formati la
//! richiesta (`QuestionRequest`) e la risposta (`QuestionReply`); limiti e
//! validazione stanno in `question_rules`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Prefisso dell'id di una card, seguito dall'id della chiamata dell'agente.
const CARD_PREFIX: &str = "question:";

/// L'id della card della chiamata `call` dell'agente: lo stesso per chi la trattiene
/// e per la sorgente della chat, che cosi' aggiornano la stessa card.
pub fn question_card_id(call: &str) -> String {
    format!("{CARD_PREFIX}{call}")
}

/// Che genere di richiesta e': decide quali risposte ammette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum QuestionKind {
    /// Una o piu' domande: si risponde a tutte.
    Questions,
    /// Un piano (`body`): si approva o si rimanda indietro con una nota.
    Plan,
    /// Un modulo: si invia, si rifiuta o si annulla.
    Form,
}

/// Un'opzione di una scelta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QuestionOption {
    /// Cosa torna nella risposta.
    pub value: String,
    pub label: String,
    pub description: Option<String>,
    /// Anteprima da mostrare con caratteri a larghezza fissa.
    pub preview: Option<String>,
}

/// Formato richiesto a un testo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TextFormat {
    Email,
    Uri,
    Date,
}

/// Come si risponde a un campo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum QuestionInput {
    Choice {
        options: Vec<QuestionOption>,
        multiple: bool,
        /// Si puo' scrivere una risposta fuori dalle opzioni.
        free_text: bool,
    },
    Text {
        /// In caratteri, come `max_length`.
        min_length: Option<u32>,
        max_length: Option<u32>,
        format: Option<TextFormat>,
    },
    Number {
        integer: bool,
        min: Option<i64>,
        max: Option<i64>,
    },
}

/// Una domanda, o un campo di un modulo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QuestionField {
    /// Unica nella richiesta: lega la risposta al campo.
    pub key: String,
    /// Titolo breve.
    pub title: Option<String>,
    pub prompt: String,
    pub input: QuestionInput,
    pub required: bool,
    /// Sembra un segreto: la risposta va all'agente e non si conserva.
    pub secret: bool,
    /// Valore proposto (per una scelta, il `value` di un'opzione).
    pub initial: Option<String>,
}

/// Una richiesta dell'agente all'utente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QuestionRequest {
    pub ask: QuestionKind,
    /// Id della chiamata dell'agente, se ne ha una (vedi `question_card_id`).
    pub call: Option<String>,
    /// Chi chiede, se non e' l'agente stesso (es. un server MCP).
    pub source: Option<String>,
    /// Testo introduttivo, o il piano (markdown).
    pub body: Option<String>,
    pub fields: Vec<QuestionField>,
}

/// La risposta a un campo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QuestionAnswer {
    pub key: String,
    /// `value` delle opzioni scelte.
    pub selected: Vec<String>,
    /// Testo libero, testo o numero. Assente nella card per un campo segreto.
    pub text: Option<String>,
}

/// La risposta dell'utente a una richiesta. Arriva anche dal frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum QuestionReply {
    /// Le risposte ai campi; per un piano, vuote: approvato.
    Answer { answers: Vec<QuestionAnswer> },
    /// Piano rimandato indietro (con una nota facoltativa) o modulo rifiutato.
    Decline { note: Option<String> },
    /// Modulo chiuso senza rispondere.
    Cancel,
}

/// Stato di una richiesta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum QuestionState {
    /// Aspetta una risposta dalla chat.
    Open,
    /// Risposta, da qui o dal terminale.
    Answered { reply: QuestionReply },
    /// Si risponde nel terminale dell'agente.
    InTerminal,
    /// Non piu' rispondibile (turno finito, agente che non aspetta piu').
    Expired,
}

impl QuestionRequest {
    /// Una domanda letta da un agente che non sa ricevere la risposta dalla chat.
    pub fn plain(prompt: String, choices: Vec<String>) -> Self {
        let option = |(at, label): (usize, String)| QuestionOption {
            value: at.to_string(),
            label,
            description: None,
            preview: None,
        };
        Self {
            ask: QuestionKind::Questions,
            call: None,
            source: None,
            body: None,
            fields: vec![QuestionField {
                key: "0".to_string(),
                title: None,
                prompt,
                input: QuestionInput::Choice {
                    options: choices.into_iter().enumerate().map(option).collect(),
                    multiple: false,
                    free_text: true,
                },
                required: true,
                secret: false,
                initial: None,
            }],
        }
    }
}
