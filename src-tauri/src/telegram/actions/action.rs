//! Cosa puo' fare un pulsante. Un'azione dice a quale oggetto si riferisce e com'era
//! quando il messaggio e' partito: prima di eseguirla si confronta con com'e' adesso.

use crate::automation::QuestionRef;
use crate::board::TaskRef;
use crate::chat::RemoteDecision;

/// A chi un pulsante manda il prossimo testo dell'utente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redirect {
    /// Alla sessione scelta.
    Session,
    /// Al worker che ha fatto la domanda.
    Worker,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Decide il permesso trattenuto `id` del tab.
    Permission {
        tab_id: String,
        id: String,
        decision: RemoteDecision,
    },
    /// Risponde alla domanda di un worker.
    Answer {
        question: QuestionRef,
        text: String,
    },
    /// Il prossimo messaggio dell'utente sara' la risposta.
    WriteAnswer(QuestionRef),
    ShowProposal(ProposalRef),
    /// `seen`: l'impronta della proposta mostrata, che un agente puo' riscrivere.
    DecideProposal {
        proposal: ProposalRef,
        seen: String,
        choice: ProposalChoice,
    },
    ShowSettings(ProposalRef),
    DecideSettings {
        proposal: ProposalRef,
        seen: String,
        accept: bool,
    },
    /// `attempt`: il tentativo mostrato; un altro tentativo e' un'altra storia.
    Retry {
        task: TaskRef,
        attempt: u32,
    },
    AskStop {
        task: TaskRef,
        attempt: u32,
    },
    Stop {
        task: TaskRef,
        attempt: u32,
    },
    /// L'utente ci ha ripensato.
    KeepRunning(TaskRef),
    PauseQueue {
        workspace_id: String,
        paused: bool,
    },
    /// I prossimi testi dell'utente vanno alla sessione del tab.
    ChooseSession(String),
    WriteToSession {
        tab_id: String,
        text: String,
    },
    InterruptSession(String),
    /// L'utente non vuole mandare il testo a nessuno.
    DropText,
}

impl Action {
    /// Riguarda la chat con le sessioni, che ha un interruttore suo.
    pub fn is_session_chat(&self) -> bool {
        matches!(self, Self::ChooseSession(_) | Self::WriteToSession { .. } | Self::InterruptSession(_))
    }

    /// A chi va da qui in poi il prossimo testo dell'utente, se l'azione lo cambia. Queste
    /// azioni leggono soltanto lo stato dell'app.
    pub fn redirects_texts(&self) -> Option<Redirect> {
        match self {
            Self::ChooseSession(_) => Some(Redirect::Session),
            Self::WriteAnswer(_) => Some(Redirect::Worker),
            _ => None,
        }
    }

    /// Ripeterla non decide nulla: il suo pulsante vale fino alla scadenza.
    pub fn is_repeatable(&self) -> bool {
        matches!(self, Self::ChooseSession(_))
    }

    /// Il tab della sessione a cui consegna qualcosa.
    pub fn delivers_to(&self) -> Option<&str> {
        match self {
            Self::WriteToSession { tab_id, .. } | Self::InterruptSession(tab_id) => Some(tab_id),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalRef {
    pub workspace_id: String,
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalChoice {
    Accept,
    AcceptStandby,
    Discard,
}

/// Un pulsante ancora senza riferimento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub action: Action,
}

impl Choice {
    pub fn new(label: impl Into<String>, action: Action) -> Self {
        Self { label: label.into(), action }
    }
}
