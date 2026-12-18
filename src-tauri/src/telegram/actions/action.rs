//! Cosa puo' fare un pulsante. Un'azione dice a quale oggetto si riferisce e com'era
//! quando il messaggio e' partito: prima di eseguirla si confronta con com'e' adesso.

use crate::automation::QuestionRef;
use crate::board::TaskRef;
use crate::chat::RemoteDecision;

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
