//! Cio' che l'interfaccia vede della conversazione: gli elementi e i cambiamenti. Una voce
//! che ascolta la stessa conversazione usa gli stessi eventi.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Come e' arrivata una domanda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantOrigin {
    Typed,
    /// Detta a voce e trascritta: qualche parola puo' essere sbagliata.
    Spoken,
    /// Scritta al posto di quella appena detta, capita male.
    Corrected,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantPhase {
    /// Nessuna risposta in corso.
    #[default]
    Idle,
    /// La sessione sta partendo, senza una domanda in attesa.
    Starting,
    /// Risponde all'ultima domanda.
    Thinking,
    /// L'utente ha interrotto la risposta, che si sta fermando.
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantActionState {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantRequestState {
    /// Aspetta l'utente.
    Open,
    /// Confermata, in esecuzione.
    Running,
    Done,
    Failed,
    Cancelled,
    Expired,
    /// Il destinatario o la situazione sono cambiati: non e' stata eseguita.
    Outdated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantProblem {
    /// Nessun agente attivo sa fare l'assistente.
    Unsupported,
    NotInstalled,
    /// La versione installata non sa fare da assistente.
    Outdated,
    SignedOut,
    LimitReached,
    ServiceUnavailable,
    /// Gli strumenti non si sono collegati, o non sono solo quelli dell'assistente.
    Tools,
    /// Il processo e' finito, non e' partito o non risponde.
    Stopped,
}

/// Una richiesta da confermare, con destinatario e contenuto esatti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AssistantRequest {
    pub title: String,
    pub recipient: String,
    /// A cosa risponde (il testo di una domanda), se serve per decidere.
    pub context: Option<String>,
    /// Cio' che parte, parola per parola.
    pub content: Option<String>,
    /// Solo per la decisione su una proposta di task: cosa ne sente l'utente. Se c'e', a voce si
    /// conferma dopo i titoli e le sintesi, senza la lettura di `content`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub proposed_tasks: Option<Vec<AssistantProposedTask>>,
}

/// Un task di una proposta, come lo sente chi la decide a voce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AssistantProposedTask {
    pub title: String,
    /// Cosa fara', in una o due frasi; `None` se la specifica non lo dice, o se i task sono troppi.
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantItem {
    User {
        id: String,
        text: String,
    },
    Answer {
        id: String,
        text: String,
        streaming: bool,
    },
    /// Uno strumento usato dall'assistente.
    Action {
        id: String,
        label: String,
        state: AssistantActionState,
        detail: Option<String>,
    },
    Request {
        id: String,
        request: AssistantRequest,
        state: AssistantRequestState,
        outcome: Option<String>,
        /// Quando scade (ms).
        #[ts(type = "number")]
        expires_at: i64,
        /// L'ha aperta l'app per annunciare una proposta appena arrivata: la voce la legge da sola
        /// una volta.
        announced: bool,
    },
    /// L'utente ha interrotto la risposta.
    Interrupted {
        id: String,
    },
    Problem {
        id: String,
        problem: AssistantProblem,
        text: String,
    },
}

impl AssistantItem {
    pub fn id(&self) -> &str {
        match self {
            Self::User { id, .. }
            | Self::Answer { id, .. }
            | Self::Action { id, .. }
            | Self::Request { id, .. }
            | Self::Interrupted { id }
            | Self::Problem { id, .. } => id,
        }
    }
}

/// Tutto cio' che il pannello mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AssistantView {
    /// Ultimo cambiamento compreso: quelli con `seq` uguale o minore sono gia' qui.
    #[ts(type = "number")]
    pub seq: u64,
    /// L'utente ha acconsentito all'uso.
    pub enabled: bool,
    /// Il nome dell'agente che risponde; `None` se nessuno attivo lo sa fare.
    pub agent: Option<String>,
    pub phase: AssistantPhase,
    pub items: Vec<AssistantItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum AssistantChange {
    /// La conversazione e' ricominciata, o l'uso e' stato acceso o spento.
    Reset {
        enabled: bool,
    },
    Phase {
        phase: AssistantPhase,
    },
    /// Un elemento nuovo o cambiato.
    Item {
        item: AssistantItem,
    },
    /// Un pezzo di testo in fondo alla risposta `id`.
    Text {
        id: String,
        delta: String,
    },
    /// Un elemento uscito dalla conversazione: il piu' vecchio, o un problema a cui si riprova.
    Dropped {
        id: String,
    },
}

/// Payload di `assistant-event`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AssistantEvent {
    #[ts(type = "number")]
    pub seq: u64,
    pub change: AssistantChange,
}
