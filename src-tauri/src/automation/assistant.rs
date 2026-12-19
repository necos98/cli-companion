//! Gli strumenti dell'assistente visti da `automation`: i nomi, e chi li esegue. Il modulo
//! `assistant` si registra all'avvio come l'osservatore delle code: `automation` non lo
//! conosce, controlla solo che a chiamare sia una sua sessione.

use serde_json::Value;
use std::sync::{Arc, OnceLock};

/// Uno strumento dell'assistente, col nome che usa sul filo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistantTool {
    // Leggere.
    Overview,
    ListWaiting,
    ListSessions,
    ReadSession,
    ReadQueue,
    ReadTask,
    // Spostarsi.
    GoTo,
    // Agire subito.
    InterruptSession,
    PauseQueue,
    // Agire dopo la conferma dell'utente.
    ResumeQueue,
    RestoreWorkspace,
    SendMessage,
    AnswerQuestion,
    DecideProposal,
    OpenSession,
    OpenIntake,
}

impl AssistantTool {
    pub const ALL: [AssistantTool; 16] = [
        AssistantTool::Overview,
        AssistantTool::ListWaiting,
        AssistantTool::ListSessions,
        AssistantTool::ReadSession,
        AssistantTool::ReadQueue,
        AssistantTool::ReadTask,
        AssistantTool::GoTo,
        AssistantTool::InterruptSession,
        AssistantTool::PauseQueue,
        AssistantTool::ResumeQueue,
        AssistantTool::RestoreWorkspace,
        AssistantTool::SendMessage,
        AssistantTool::AnswerQuestion,
        AssistantTool::DecideProposal,
        AssistantTool::OpenSession,
        AssistantTool::OpenIntake,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            AssistantTool::Overview => "overview",
            AssistantTool::ListWaiting => "list_waiting",
            AssistantTool::ListSessions => "list_sessions",
            AssistantTool::ReadSession => "read_session",
            AssistantTool::ReadQueue => "read_queue",
            AssistantTool::ReadTask => "read_task",
            AssistantTool::GoTo => "go_to",
            AssistantTool::InterruptSession => "interrupt_session",
            AssistantTool::PauseQueue => "pause_queue",
            AssistantTool::ResumeQueue => "resume_queue",
            AssistantTool::RestoreWorkspace => "restore_workspace",
            AssistantTool::SendMessage => "send_message",
            AssistantTool::AnswerQuestion => "answer_question",
            AssistantTool::DecideProposal => "decide_proposal",
            AssistantTool::OpenSession => "open_session",
            AssistantTool::OpenIntake => "open_intake",
        }
    }
}

/// Chi esegue gli strumenti. Le chiamate arrivano senza lock dell'automazione in mano.
pub trait AssistantDesk: Send + Sync {
    /// `session`: la sessione autenticata che chiama. L'errore lo legge il modello, in inglese.
    fn call(&self, session: &str, tool: AssistantTool, params: &Value) -> Result<Value, String>;
}

/// L'esecutore, se registrato.
#[derive(Default)]
pub struct DeskSlot(OnceLock<Arc<dyn AssistantDesk>>);

impl DeskSlot {
    /// Registra l'esecutore (una volta, all'avvio).
    pub fn set(&self, desk: Arc<dyn AssistantDesk>) {
        if self.0.set(desk).is_err() {
            log::warn!("automazione: assistente gia' registrato, tengo il primo");
        }
    }

    pub(super) fn call(&self, session: &str, tool: AssistantTool, params: &Value) -> Result<Value, String> {
        let desk = self.0.get().ok_or("the assistant is not available")?;
        desk.call(session, tool, params)
    }
}
