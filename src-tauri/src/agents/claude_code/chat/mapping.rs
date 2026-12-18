//! Lato app, logica pura: i frame degli hook diventano `ChatEvent`. Gli hook
//! arrivano da thread diversi e possono invertirsi, quindi ogni elemento ha un
//! id stabile e ogni evento e' un upsert idempotente che non regredisce mai.

use super::frame::{HookFrame, ToolCall};
use super::messages::{Assembler, Message};
use super::todo::{TaskList, TodoChange};
use super::tools::ToolTracker;
use crate::chat::{
    question_card_id, ChatEvent, ChatItem, ChatOrigin, FileDiff, NoticeLevel, QuestionReply, QuestionRequest,
    QuestionState, ToolStatus, TurnOutcome,
};
use std::collections::VecDeque;

/// Messaggi spediti dalla chat in attesa di tornare come prompt.
const MAX_SENT: usize = 8;
/// Domande aperte ricordate: l'agente ne pone una alla volta.
const MAX_ASKED: usize = 8;
/// Output di uno strumento rimasto in corso quando il turno e' finito.
const INTERRUPTED: &str = "Interrotto";

/// Un messaggio spedito dalla chat: il prompt che lo riecheggia riusa il suo id provvisorio.
struct Sent {
    text: String,
    id: String,
}

/// Il turno in corso.
#[derive(Default)]
struct Turn {
    number: u64,
    /// Iniziato e non ancora finito (ne' `Stop` ne' interruzione).
    open: bool,
    /// L'ultimo messaggio di testo mostrato nel turno.
    last_message: Option<String>,
    /// Dopo di lui e' comparso uno strumento.
    tool_after_text: bool,
    /// Il testo dell'ultima risposta dell'assistente mostrata nel turno.
    shown: Option<String>,
}

/// Lo stato della chat ricostruita dagli hook di una sessione.
#[derive(Default)]
pub(super) struct ChatMirror {
    turn: Turn,
    notices: u64,
    /// Fini turno emessi: ogni `Stop` puo' ripetersi senza un nuovo prompt.
    ends: u64,
    sent: VecDeque<Sent>,
    /// Contatore degli id provvisori `user:local:<n>`.
    local: u64,
    tools: ToolTracker,
    todos: TaskList,
    messages: Assembler,
    /// Domande non ancora chiuse: se il turno si interrompe nessun hook lo dice.
    asked: VecDeque<QuestionRequest>,
}

fn upsert(item: ChatItem) -> ChatEvent {
    ChatEvent::Upsert { item }
}

fn tool_item(
    call: ToolCall,
    status: ToolStatus,
    output: Option<String>,
    diffs: Vec<FileDiff>,
    truncated: bool,
) -> ChatItem {
    ChatItem::Tool {
        id: format!("tool:{}", call.id),
        name: call.name,
        title: call.title,
        input: call.input,
        status,
        output,
        diffs,
        truncated,
    }
}

/// La card della domanda, con lo stesso id che le da' chi la trattiene.
fn question_item(request: QuestionRequest, reply: Option<QuestionReply>) -> ChatItem {
    let id = question_card_id(request.call.as_deref().unwrap_or_default());
    let state = reply.map_or(QuestionState::Expired, |reply| QuestionState::Answered { reply });
    ChatItem::Question { id, request, state }
}

fn assistant(id: String, text: String, streaming: bool) -> ChatItem {
    ChatItem::Assistant { id, text, streaming, truncated: false }
}

fn message_item(message: Message) -> ChatItem {
    assistant(format!("text:{}", message.id), message.text, message.streaming)
}

impl ChatMirror {
    /// Ricorda gli strumenti e le domande aperte della storia letta all'apertura, cosi' un hook non li duplica
    /// ne' li riporta in corso.
    pub fn seed(&mut self, history: &[ChatItem]) {
        self.tools.seed(history);
        for item in history {
            if let ChatItem::Question { request, state: QuestionState::InTerminal, .. } = item {
                self.asked(request.clone());
            }
        }
    }

    /// Un messaggio spedito dalla chat compare subito con un id provvisorio che
    /// il prompt riecheggiato dagli hook sostituira' al posto di un duplicato.
    pub fn sent_from_chat(&mut self, clean: &str) -> Vec<ChatEvent> {
        self.local += 1;
        let id = format!("user:local:{}", self.local);
        let text = clean.trim().to_string();
        self.sent.push_back(Sent { text: text.clone(), id: id.clone() });
        if self.sent.len() > MAX_SENT {
            self.sent.pop_front();
        }
        vec![upsert(ChatItem::User { id, text, origin: ChatOrigin::Chat, truncated: false })]
    }

    /// C'e' un turno iniziato e non ancora concluso (l'agente lavora o attende un permesso).
    pub fn turn_open(&self) -> bool {
        self.turn.open
    }

    pub fn apply(&mut self, frame: HookFrame) -> Vec<ChatEvent> {
        match frame {
            HookFrame::Prompt { text } => self.prompt(text),
            HookFrame::ToolStart { call } => self.tool_start(call),
            HookFrame::Asked { request } => {
                self.asked(request);
                Vec::new()
            }
            HookFrame::Settled { request, reply } => {
                self.asked.retain(|asked| asked.call != request.call);
                self.turn.tool_after_text = true;
                vec![upsert(question_item(request, reply))]
            }
            HookFrame::ToolDone { call, output, diffs, truncated } => {
                let diffs = diffs.into_iter().map(|diff| diff.into_file_diff()).collect();
                self.tool_end(tool_item(call, ToolStatus::Done, output, diffs, truncated))
            }
            HookFrame::ToolFailed { call, error, interrupt } => {
                let output = if interrupt { format!("{INTERRUPTED}: {error}") } else { error };
                self.tool_end(tool_item(call, ToolStatus::Error, Some(output), Vec::new(), false))
            }
            HookFrame::Todo { change } => self.todo(change),
            HookFrame::Text { message_id, index, delta, last } => self.text(&message_id, index, &delta, last),
            HookFrame::Stop { text } => self.stop(text),
            HookFrame::StopFailed { error, details } => self.stop_failed(&error, details.as_deref()),
        }
    }

    /// L'utente ha interrotto dalla chat: gli strumenti in corso e il turno si chiudono.
    pub fn interrupted(&mut self) -> Vec<ChatEvent> {
        let mut events = self.settle();
        if self.turn.open {
            events.push(self.turn_end(TurnOutcome::Interrupted));
        }
        events
    }

    fn asked(&mut self, request: QuestionRequest) {
        self.turn.tool_after_text = true;
        self.asked.retain(|asked| asked.call != request.call);
        self.asked.push_back(request);
        if self.asked.len() > MAX_ASKED {
            self.asked.pop_front();
        }
    }

    /// Chiude gli strumenti in corso, le domande aperte e i messaggi ancora in streaming.
    fn settle(&mut self) -> Vec<ChatEvent> {
        let tools = self.tools.settle(INTERRUPTED).into_iter();
        let messages = self.messages.close_all().into_iter().map(message_item);
        let questions = self.asked.drain(..).map(|request| question_item(request, None));
        tools.chain(questions).chain(messages).map(upsert).collect()
    }

    fn turn_end(&mut self, outcome: TurnOutcome) -> ChatEvent {
        self.turn.open = false;
        self.ends += 1;
        upsert(ChatItem::TurnEnd { id: format!("turn:{}", self.ends), outcome, usage: None })
    }

    /// Il prompt scritto nella chat torna dagli hook: si riconosce una volta sola
    /// e restituisce l'id provvisorio da riusare, se c'era.
    fn origin(&mut self, text: &str) -> (Option<String>, ChatOrigin) {
        match self.sent.iter().position(|sent| sent.text == text.trim()) {
            Some(at) => {
                let sent = self.sent.remove(at).unwrap();
                (Some(sent.id), ChatOrigin::Chat)
            }
            None => (None, ChatOrigin::Terminal),
        }
    }

    /// Un prompt apre un turno. Lo `Stop` non arriva se l'utente interrompe con Esc:
    /// quello che era rimasto in corso del turno prima si chiude qui.
    fn prompt(&mut self, text: String) -> Vec<ChatEvent> {
        let mut events = self.settle();
        let (local, origin) = self.origin(&text);
        self.turn = Turn { number: self.turn.number + 1, open: true, ..Turn::default() };
        let id = local.unwrap_or_else(|| format!("prompt:{}", self.turn.number));
        events.push(upsert(ChatItem::User { id, text, origin, truncated: false }));
        events
    }

    fn tool_start(&mut self, call: ToolCall) -> Vec<ChatEvent> {
        let item = tool_item(call, ToolStatus::Running, None, Vec::new(), false);
        // Fuori ordine: il Post e' gia' passato, il Pre non lo riporta in corso.
        if self.tools.is_finished(item.id()) {
            return Vec::new();
        }
        self.tools.start(item.clone());
        self.turn.tool_after_text = true;
        vec![upsert(item)]
    }

    fn tool_end(&mut self, item: ChatItem) -> Vec<ChatEvent> {
        self.tools.finish(item.id());
        self.turn.tool_after_text = true;
        vec![upsert(item)]
    }

    fn todo(&mut self, change: TodoChange) -> Vec<ChatEvent> {
        self.todos.apply(change);
        vec![upsert(ChatItem::Todo { id: format!("todo:{}", self.turn.number), items: self.todos.entries() })]
    }

    fn text(&mut self, message_id: &str, index: u32, delta: &str, last: bool) -> Vec<ChatEvent> {
        let Some(message) = self.messages.push(message_id, index, delta, last) else { return Vec::new() };
        if self.turn.last_message.as_deref() != Some(message_id) {
            self.turn.last_message = Some(message_id.to_string());
            self.turn.tool_after_text = false;
        }
        self.turn.shown = Some(message.text.clone());
        vec![upsert(message_item(message))]
    }

    /// Il testo di `Stop` che l'ultima risposta mostrata gia' contiene: nulla da aggiungere.
    fn already_shown(&self, text: &str) -> bool {
        !self.turn.tool_after_text && self.turn.shown.as_deref() == Some(text)
    }

    /// `Stop` ha il testo definitivo: sostituisce quello dell'ultimo messaggio
    /// se nessuno strumento e' venuto dopo, altrimenti e' una risposta nuova.
    /// Puo' ripetersi senza un nuovo prompt (l'agente continua): ogni fine ha il suo id.
    fn stop(&mut self, text: Option<String>) -> Vec<ChatEvent> {
        let text = text.filter(|text| !self.already_shown(text));
        let replaced = match (&self.turn.last_message, self.turn.tool_after_text) {
            (Some(message_id), false) => Some(format!("text:{message_id}")),
            _ => None,
        };
        let closed = self.messages.close_all().into_iter().map(message_item);
        // Il messaggio che il testo di Stop sostituisce non serve chiuderlo prima.
        let mut events: Vec<ChatEvent> =
            closed.filter(|item| text.is_none() || replaced.as_deref() != Some(item.id())).map(upsert).collect();
        if let Some(text) = text {
            let id = replaced.unwrap_or_else(|| format!("final:{}", self.ends + 1));
            self.turn.shown = Some(text.clone());
            self.turn.tool_after_text = false;
            events.push(upsert(assistant(id, text, false)));
        }
        // Quanto e' stato mostrato e' definitivo: un altro `Stop` non lo sostituisce.
        self.turn.last_message = None;
        events.push(self.turn_end(TurnOutcome::Ok));
        events
    }

    fn stop_failed(&mut self, error: &str, details: Option<&str>) -> Vec<ChatEvent> {
        self.notices += 1;
        let text = match details {
            Some(details) => format!("Errore dell'API: {error} \u{2014} {details}"),
            None => format!("Errore dell'API: {error}"),
        };
        let notice = ChatItem::Notice { id: format!("notice:{}", self.notices), level: NoticeLevel::Error, text };
        let mut events = self.settle();
        events.extend([upsert(notice), self.turn_end(TurnOutcome::Failed)]);
        events
    }
}
