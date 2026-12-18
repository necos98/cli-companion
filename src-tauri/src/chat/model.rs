//! Il modello della chat: gli elementi (`ChatItem`) e gli eventi (`ChatEvent`)
//! che l'adattatore di un agente invia all'hub e che l'hub inoltra al
//! frontend. Sono DTO: attraversano `Channel` e finiscono in `src/bindings/`.

use super::question::{QuestionReply, QuestionRequest, QuestionState};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Da dove viene un messaggio dell'utente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ChatOrigin {
    /// Scritto nel composer della chat.
    Chat,
    /// Digitato nel terminale.
    Terminal,
    /// Inviato da un'automazione (worker, coda).
    Automation,
}

/// Stato di avanzamento di una chiamata a uno strumento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ToolStatus {
    Pending,
    Running,
    Done,
    Error,
}

/// Risposta a una richiesta di permesso. Arriva anche dal frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PermissionDecision {
    /// Consenti questa volta.
    Once,
    /// Consenti sempre.
    Always,
    /// Nega.
    Reject,
}

/// Stato di una richiesta di permesso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum PermissionState {
    /// In attesa di una risposta.
    Open,
    /// Gia' risposta (da qui o dal terminale).
    Answered { decision: PermissionDecision },
    /// Rilasciata senza risposta (l'utente e' passato al terminale o il tempo
    /// e' scaduto): l'agente la chiede nel suo terminale.
    InTerminal,
    /// Non piu' rispondibile (turno terminato o sessione chiusa).
    Expired,
}

/// Gravita' di un avviso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum NoticeLevel {
    Info,
    Warn,
    Error,
}

/// Stato di una voce della lista di cose da fare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TodoStatus {
    Pending,
    InProgress,
    Done,
}

/// Come e' finito un turno dell'agente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TurnOutcome {
    Ok,
    Interrupted,
    Failed,
}

/// Modifica a un file proposta o fatta da uno strumento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FileDiff {
    pub path: String,
    /// Diff unificato come testo.
    pub patch: String,
    /// `true` se il diff e' stato tagliato al limite dell'hub.
    pub truncated: bool,
}

/// Una voce della lista di cose da fare.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TodoEntry {
    pub text: String,
    pub status: TodoStatus,
}

/// Token consumati da un turno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ChatUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Totali della sessione e dimensione del contesto, quando disponibili.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ChatSessionUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub context_tokens: Option<u64>,
    pub context_window: Option<u64>,
}

/// Un elemento della conversazione. Ogni elemento ha un `id` non vuoto: un
/// `Upsert` con lo stesso id lo sostituisce (idempotente).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum ChatItem {
    /// Messaggio dell'utente.
    User { id: String, text: String, origin: ChatOrigin, truncated: bool },
    /// Risposta dell'agente; `streaming` finche' il testo cresce.
    Assistant { id: String, text: String, streaming: bool, truncated: bool },
    /// Ragionamento dell'agente.
    Reasoning { id: String, text: String, streaming: bool, truncated: bool },
    /// Chiamata a uno strumento, con eventuali modifiche ai file.
    Tool {
        id: String,
        name: String,
        title: Option<String>,
        input: String,
        status: ToolStatus,
        output: Option<String>,
        diffs: Vec<FileDiff>,
        truncated: bool,
    },
    /// Richiesta di permesso.
    Permission {
        id: String,
        tool: String,
        summary: String,
        resources: Vec<String>,
        options: Vec<PermissionDecision>,
        state: PermissionState,
    },
    /// Domanda dell'agente, piano da approvare o modulo.
    Question { id: String, request: QuestionRequest, state: QuestionState },
    /// Lista di cose da fare.
    Todo { id: String, items: Vec<TodoEntry> },
    /// Avviso: errori, nuovi tentativi, compattazione del contesto.
    Notice { id: String, level: NoticeLevel, text: String },
    /// Fine di un turno, con i consumi se noti.
    TurnEnd { id: String, outcome: TurnOutcome, usage: Option<ChatUsage> },
}

impl ChatItem {
    /// L'identificatore dell'elemento.
    pub fn id(&self) -> &str {
        match self {
            Self::User { id, .. }
            | Self::Assistant { id, .. }
            | Self::Reasoning { id, .. }
            | Self::Tool { id, .. }
            | Self::Permission { id, .. }
            | Self::Question { id, .. }
            | Self::Todo { id, .. }
            | Self::Notice { id, .. }
            | Self::TurnEnd { id, .. } => id,
        }
    }

    /// Una domanda a cui si risponde solo nel terminale dell'agente.
    pub fn terminal_question(id: String, prompt: String, choices: Vec<String>) -> Self {
        Self::Question { id, request: QuestionRequest::plain(prompt, choices), state: QuestionState::InTerminal }
    }

    /// Un permesso o una domanda ancora aperti non aspettano piu'. `true` se lo erano.
    pub fn expire(&mut self) -> bool {
        match self {
            Self::Permission { state, .. } if *state == PermissionState::Open => *state = PermissionState::Expired,
            Self::Question { state, .. } if *state == QuestionState::Open => *state = QuestionState::Expired,
            _ => return false,
        }
        true
    }

    /// Una domanda lasciata al terminale: quando non aspetta piu' non ha altro da dire.
    pub fn is_left_to_terminal(&self) -> bool {
        matches!(self, Self::Question { state: QuestionState::InTerminal, .. })
    }
}

/// Evento della chat: dall'adattatore all'hub e dall'hub al frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum ChatEvent {
    /// Sostituisce l'intera lista.
    Snapshot { items: Vec<ChatItem> },
    /// Inserisce in coda o sostituisce sul posto (stesso id).
    Upsert { item: ChatItem },
    /// Aggiunge testo a un messaggio o a un ragionamento in streaming.
    AppendText { id: String, delta: String },
    /// Toglie un elemento.
    Remove { id: String },
    /// Aggiorna i contatori della sessione.
    UsageUpdated { usage: ChatSessionUsage },
    /// L'agente e' fermo su un dialogo (`open`), o non lo e' piu': finche' lo e' non si puo'
    /// scrivergli. Lo dice l'hub, e solo se la chat scrive nel terminale.
    DialogChanged { open: bool },
    /// La sorgente e' finita: la lista resta leggibile.
    Closed { reason: Option<String> },
}

/// Cosa sa fare l'integrazione dalla chat (restituito da `chat_open`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ChatFeatures {
    /// Si puo' rispondere ai permessi dalla chat.
    pub permission_reply: bool,
    /// Si puo' rispondere alle domande dalla chat.
    pub question_reply: bool,
    /// Si puo' interrompere il turno dalla chat.
    pub interrupt: bool,
    /// Cio' che si scrive nella chat arriva all'agente dal suo terminale, come se l'utente lo
    /// digitasse: con un dialogo aperto l'Invio gli risponderebbe, quindi non si invia.
    pub types_in_terminal: bool,
}

/// Comando dal core alla sessione (solo Rust, non e' un DTO).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatCommand {
    /// Un messaggio dell'utente.
    Send { text: String },
    /// Interrompe il turno in corso.
    Interrupt,
    /// Risponde a una richiesta di permesso.
    ReplyPermission { id: String, decision: PermissionDecision },
    /// Risponde a una domanda (gia' validata) di cui la sessione ha pubblicato la card aperta.
    ReplyQuestion { id: String, reply: QuestionReply },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn wire(value: &impl Serialize) -> Value {
        serde_json::to_value(value).unwrap()
    }

    #[test]
    fn plain_enums_serialize_in_kebab_case() {
        assert_eq!(
            [ChatOrigin::Chat, ChatOrigin::Terminal, ChatOrigin::Automation].map(|v| wire(&v)),
            ["chat", "terminal", "automation"]
        );
        assert_eq!(
            [ToolStatus::Pending, ToolStatus::Running, ToolStatus::Done, ToolStatus::Error].map(|v| wire(&v)),
            ["pending", "running", "done", "error"]
        );
        assert_eq!(
            [NoticeLevel::Info, NoticeLevel::Warn, NoticeLevel::Error].map(|v| wire(&v)),
            ["info", "warn", "error"]
        );
        assert_eq!(
            [TodoStatus::Pending, TodoStatus::InProgress, TodoStatus::Done].map(|v| wire(&v)),
            ["pending", "in-progress", "done"]
        );
        assert_eq!(
            [TurnOutcome::Ok, TurnOutcome::Interrupted, TurnOutcome::Failed].map(|v| wire(&v)),
            ["ok", "interrupted", "failed"]
        );
    }

    #[test]
    fn decisions_roundtrip_from_the_frontend() {
        let parsed: PermissionDecision = serde_json::from_value(json!("always")).unwrap();
        assert_eq!(parsed, PermissionDecision::Always);
        assert_eq!(wire(&PermissionDecision::Once), "once");
        assert_eq!(wire(&PermissionDecision::Reject), "reject");
    }

    #[test]
    fn tagged_enums_carry_their_kind() {
        let answered = PermissionState::Answered { decision: PermissionDecision::Once };
        assert_eq!(wire(&answered), json!({ "kind": "answered", "decision": "once" }));
        assert_eq!(wire(&PermissionState::Open), json!({ "kind": "open" }));
        assert_eq!(wire(&PermissionState::Expired), json!({ "kind": "expired" }));
        assert_eq!(wire(&PermissionState::InTerminal), json!({ "kind": "in-terminal" }));
        assert_eq!(wire(&ChatEvent::Closed { reason: None }), json!({ "kind": "closed", "reason": null }));
        assert_eq!(wire(&ChatEvent::Remove { id: "a".into() }), json!({ "kind": "remove", "id": "a" }));
    }

    #[test]
    fn only_an_open_request_expires() {
        let question = |state| ChatItem::Question {
            id: "q".into(),
            request: QuestionRequest::plain("Quale?".into(), Vec::new()),
            state,
        };
        let permission = |state| ChatItem::Permission {
            id: "p".into(),
            tool: "shell".into(),
            summary: String::new(),
            resources: Vec::new(),
            options: Vec::new(),
            state,
        };
        let mut open = [question(QuestionState::Open), permission(PermissionState::Open)];
        assert!(open.iter_mut().all(ChatItem::expire));
        assert_eq!(open, [question(QuestionState::Expired), permission(PermissionState::Expired)]);
        let answered = PermissionState::Answered { decision: PermissionDecision::Once };
        let mut closed = [question(QuestionState::InTerminal), question(QuestionState::Expired), permission(answered)];
        let before = closed.clone();
        assert!(!closed.iter_mut().any(ChatItem::expire));
        assert_eq!(closed, before);
        assert_eq!(closed.map(|item| item.is_left_to_terminal()), [true, false, false]);
    }

    #[test]
    fn items_carry_their_kind_and_id() {
        let turn_end = ChatItem::TurnEnd {
            id: "t".into(),
            outcome: TurnOutcome::Ok,
            usage: Some(ChatUsage { input_tokens: 1, output_tokens: 2 }),
        };
        assert_eq!(turn_end.id(), "t");
        assert_eq!(
            wire(&turn_end),
            json!({ "kind": "turn-end", "id": "t", "outcome": "ok", "usage": { "input_tokens": 1, "output_tokens": 2 } })
        );
        let kinds: Vec<_> = [
            ChatItem::User { id: "1".into(), text: String::new(), origin: ChatOrigin::Chat, truncated: false },
            ChatItem::Assistant { id: "2".into(), text: String::new(), streaming: false, truncated: false },
            ChatItem::Reasoning { id: "3".into(), text: String::new(), streaming: false, truncated: false },
            ChatItem::Question {
                id: "4".into(),
                request: QuestionRequest::plain(String::new(), Vec::new()),
                state: QuestionState::Expired,
            },
            ChatItem::Todo { id: "5".into(), items: vec![TodoEntry { text: String::new(), status: TodoStatus::Done }] },
            ChatItem::Notice { id: "6".into(), level: NoticeLevel::Info, text: String::new() },
        ]
        .iter()
        .map(|item| wire(item)["kind"].clone())
        .collect();
        assert_eq!(kinds, ["user", "assistant", "reasoning", "question", "todo", "notice"]);
    }
}
