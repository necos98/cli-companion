//! Lato app, logica pura: i frame dell'estensione diventano `ChatEvent`.
//! Ogni elemento ha un id stabile ricavato da Pi (timestamp del messaggio e
//! indice del blocco, id della chiamata allo strumento), cosi' la storia
//! rimandata a ogni collegamento e gli eventi dal vivo parlano degli stessi
//! elementi e ogni evento e' un upsert idempotente.

use super::frame::{Block, BlockKind, Msg, PiFrame, Usage};
use super::tools::{diff_from_args, diff_from_patch, file_of, input_text, title};
use crate::chat::{ChatEvent, ChatItem, ChatOrigin, ChatUsage, FileDiff, NoticeLevel, ToolStatus, TurnOutcome};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};

/// Strumenti ricordati: oltre, si dimenticano i piu' vecchi.
const MAX_TOOLS: usize = 512;
/// Byte di testo tenuti per un blocco in streaming (l'hub ha comunque il suo tetto).
const MAX_STREAM_BYTES: usize = 256 * 1024;
/// Messaggi scritti dalla chat e non ancora tornati dall'estensione.
const MAX_SENT: usize = 8;
/// Byte di un id di Pi (lascia posto ai prefissi entro `MAX_ID_BYTES` della chat).
const ID_MAX_BYTES: usize = 100;
/// Output di uno strumento rimasto in corso quando il turno e' stato interrotto.
const INTERRUPTED: &str = "Interrotto";
/// Output di uno strumento chiamato ma mai eseguito.
const NOT_RUN: &str = "Non eseguito";
/// Nome della chiamata per un comando `!` dell'utente.
const USER_BASH: &str = "bash";

fn upsert(item: ChatItem) -> ChatEvent {
    ChatEvent::Upsert { item }
}

fn block_id(kind: BlockKind, ts: u64, index: usize) -> String {
    match kind {
        BlockKind::Text => format!("text:{ts}:{index}"),
        BlockKind::Thinking => format!("think:{ts}:{index}"),
    }
}

fn stream_item(id: String, kind: BlockKind, text: String, streaming: bool) -> ChatItem {
    match kind {
        BlockKind::Text => ChatItem::Assistant { id, text, streaming, truncated: false },
        BlockKind::Thinking => ChatItem::Reasoning { id, text, streaming, truncated: false },
    }
}

fn origin_of(origin: Option<&str>) -> ChatOrigin {
    match origin {
        Some("chat") => ChatOrigin::Chat,
        Some("automation") => ChatOrigin::Automation,
        _ => ChatOrigin::Terminal,
    }
}

fn is_tool_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= ID_MAX_BYTES
}

fn compaction_reason(reason: Option<&str>) -> &'static str {
    match reason {
        Some("manual") => " (richiesta)",
        Some("threshold") => " (soglia del contesto)",
        Some("overflow") => " (contesto pieno)",
        _ => "",
    }
}

/// Un blocco di testo che cresce a flusso.
struct Stream {
    ts: u64,
    kind: BlockKind,
    text: String,
}

/// Una chiamata a uno strumento.
struct Tool {
    name: String,
    title: Option<String>,
    input: String,
    /// Il file degli argomenti, per il diff dei dettagli del risultato.
    file: Option<String>,
    /// Il diff ricavato dagli argomenti (`edit`, `write`).
    planned: Vec<FileDiff>,
    status: ToolStatus,
    output: Option<String>,
    diffs: Vec<FileDiff>,
}

impl Tool {
    fn new(name: String) -> Self {
        Self {
            name,
            title: None,
            input: String::new(),
            file: None,
            planned: Vec::new(),
            status: ToolStatus::Pending,
            output: None,
            diffs: Vec::new(),
        }
    }

    fn set_args(&mut self, args: &Value) {
        if args.is_null() {
            return;
        }
        self.title = title(args);
        self.input = input_text(args);
        self.file = file_of(args);
        self.planned = diff_from_args(&self.name, args).into_iter().collect();
        if !self.is_finished() {
            self.diffs = self.planned.clone();
        }
    }

    fn is_finished(&self) -> bool {
        matches!(self.status, ToolStatus::Done | ToolStatus::Error)
    }

    fn item(&self, id: &str) -> ChatItem {
        ChatItem::Tool {
            id: format!("tool:{id}"),
            name: self.name.clone(),
            title: self.title.clone(),
            input: self.input.clone(),
            status: self.status,
            output: self.output.clone(),
            diffs: self.diffs.clone(),
            truncated: false,
        }
    }
}

/// La storia in costruzione: gli eventi si applicano a una lista, che alla
/// fine diventa un `Snapshot`.
#[derive(Default)]
struct History {
    items: Vec<ChatItem>,
    index: HashMap<String, usize>,
}

impl History {
    fn apply_all(&mut self, events: Vec<ChatEvent>) {
        events.into_iter().for_each(|event| self.apply(event));
    }

    fn apply(&mut self, event: ChatEvent) {
        match event {
            ChatEvent::Upsert { item } => match self.index.get(item.id()) {
                Some(&at) => self.items[at] = item,
                None => {
                    self.index.insert(item.id().to_string(), self.items.len());
                    self.items.push(item);
                }
            },
            ChatEvent::AppendText { id, delta } => {
                let Some(&at) = self.index.get(&id) else { return };
                if let ChatItem::Assistant { text, .. } | ChatItem::Reasoning { text, .. } = &mut self.items[at] {
                    text.push_str(&delta);
                }
            }
            ChatEvent::Remove { id } => {
                let Some(at) = self.index.remove(&id) else { return };
                self.items.remove(at);
                self.index = self.items.iter().enumerate().map(|(at, item)| (item.id().to_string(), at)).collect();
            }
            ChatEvent::Snapshot { .. }
            | ChatEvent::UsageUpdated { .. }
            | ChatEvent::DialogChanged { .. }
            | ChatEvent::Closed { .. } => {}
        }
    }
}

/// Da dove arriva un messaggio.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Dalla storia: e' definitivo e il turno non avra' un `Settled`.
    History,
    /// `message_start`: per l'assistente, il parziale alla ripresa.
    Start,
    /// `message_end`: definitivo.
    End,
}

/// Lo stato della chat ricostruita dagli eventi di Pi.
#[derive(Default)]
pub(super) struct Mirror {
    streams: HashMap<String, Stream>,
    tools: HashMap<String, Tool>,
    tool_order: VecDeque<String>,
    turns: u64,
    notices: u64,
    questions: u64,
    question: Option<String>,
    usage: Option<ChatUsage>,
    /// L'ultima risposta del turno e' finita con un errore.
    failed: bool,
    /// Messaggi scritti dalla chat e non ancora tornati dall'estensione
    /// (id provvisorio, testo): l'eco li sostituisce senza duplicarli.
    sent: VecDeque<(String, String)>,
    /// Per gli id provvisori dei messaggi della chat.
    seq: u64,
    history: Option<History>,
}

impl Mirror {
    /// Un messaggio scritto nella chat compare subito, con un id provvisorio
    /// che l'eco dell'estensione (stesso testo) sostituira'.
    pub fn sent_from_chat(&mut self, text: &str) -> (String, Vec<ChatEvent>) {
        self.seq += 1;
        let id = format!("user:local:{}", self.seq);
        self.sent.push_back((id.clone(), text.to_string()));
        if self.sent.len() > MAX_SENT {
            self.sent.pop_front();
        }
        let item =
            ChatItem::User { id: id.clone(), text: text.to_string(), origin: ChatOrigin::Chat, truncated: false };
        (id, vec![upsert(item)])
    }

    /// L'id provvisorio del messaggio della chat a cui l'eco corrisponde, se c'e'.
    fn matching_sent_id(&mut self, text: &str) -> Option<String> {
        let at = self.sent.iter().position(|(_, sent)| sent.trim() == text.trim())?;
        self.sent.remove(at).map(|(id, _)| id)
    }

    pub fn apply(&mut self, frame: PiFrame) -> Vec<ChatEvent> {
        match frame {
            PiFrame::HistBegin => {
                self.begin_history();
                Vec::new()
            }
            PiFrame::HistEnd { busy } => self.end_history(busy),
            other => {
                let events = self.event(other);
                match &mut self.history {
                    Some(history) => {
                        history.apply_all(events);
                        Vec::new()
                    }
                    None => events,
                }
            }
        }
    }

    fn event(&mut self, frame: PiFrame) -> Vec<ChatEvent> {
        match frame {
            PiFrame::HistBegin | PiFrame::HistEnd { .. } => Vec::new(),
            PiFrame::Hist { m } => self.message(m, Phase::History),
            PiFrame::MsgStart { m } => self.message(m, Phase::Start),
            PiFrame::MsgEnd { m } => self.message(m, Phase::End),
            PiFrame::Delta { ts, i, k, d } => self.delta(ts, i as usize, k, d),
            PiFrame::ToolStart { id, name, args } => self.tool_start(&id, name, &args),
            PiFrame::ToolUpdate { id, name, output } => self.tool_update(&id, name, output),
            PiFrame::ToolEnd { id, name, output, error, patch } => self.tool_end(&id, name, output, error, patch),
            PiFrame::Settled { aborted } => self.settled(aborted),
            PiFrame::Compaction { ok, reason, error, aborted } => {
                let (level, text) = if ok {
                    (NoticeLevel::Info, format!("Contesto compattato{}", compaction_reason(reason.as_deref())))
                } else if aborted {
                    (NoticeLevel::Info, "Compattazione del contesto annullata".to_string())
                } else {
                    let error = error.filter(|e| !e.trim().is_empty()).unwrap_or_else(|| "errore sconosciuto".into());
                    (NoticeLevel::Warn, format!("Compattazione del contesto non riuscita: {error}"))
                };
                vec![self.notice(level, text)]
            }
            PiFrame::Prompt { title } => self.prompt(title),
            PiFrame::PromptEnd => self.prompt_closed(),
            PiFrame::Error { text } => vec![self.notice(NoticeLevel::Error, text)],
        }
    }

    /// Una nuova storia sostituisce tutto: lo stato del turno riparte da qui.
    fn begin_history(&mut self) {
        self.streams.clear();
        self.tools.clear();
        self.tool_order.clear();
        self.question = None;
        self.usage = None;
        self.failed = false;
        self.sent.clear();
        self.history = Some(History::default());
    }

    /// Se Pi e' fermo, quanto la storia lascia aperto non continuera'.
    fn end_history(&mut self, busy: bool) -> Vec<ChatEvent> {
        let Some(mut history) = self.history.take() else { return Vec::new() };
        if !busy {
            history.apply_all(self.close_open(INTERRUPTED));
        }
        vec![ChatEvent::Snapshot { items: history.items }]
    }

    fn notice(&mut self, level: NoticeLevel, text: String) -> ChatEvent {
        self.notices += 1;
        upsert(ChatItem::Notice { id: format!("notice:{}", self.notices), level, text })
    }

    fn message(&mut self, message: Msg, phase: Phase) -> Vec<ChatEvent> {
        match message {
            Msg::User { ts, text, origin } => {
                if text.trim().is_empty() {
                    return Vec::new();
                }
                let origin = origin_of(origin.as_deref());
                let id = self.matching_sent_id(&text).unwrap_or_else(|| format!("user:{ts}"));
                vec![upsert(ChatItem::User { id, text, origin, truncated: false })]
            }
            Msg::Assistant { ts, blocks, stop, error, usage } => match phase {
                Phase::Start => self.partial(ts, blocks),
                Phase::History | Phase::End => {
                    self.final_answer(ts, blocks, stop.as_deref(), error, usage, phase == Phase::History)
                }
            },
            Msg::ToolResult { id, name, output, error, patch } => self.tool_end(&id, name, output, error, patch),
            Msg::BashExecution { ts, command, output, exit, cancelled } => {
                let failed = cancelled || exit.is_some_and(|code| code != 0);
                vec![upsert(ChatItem::Tool {
                    id: format!("bash:{ts}"),
                    name: USER_BASH.to_string(),
                    title: title(&serde_json::json!({ "command": command })),
                    input: command,
                    status: if failed { ToolStatus::Error } else { ToolStatus::Done },
                    output,
                    diffs: Vec::new(),
                    truncated: false,
                })]
            }
            Msg::Custom { ts, text } if !text.trim().is_empty() => {
                vec![upsert(ChatItem::Notice { id: format!("custom:{ts}"), level: NoticeLevel::Info, text })]
            }
            Msg::Summary { ts, text } => {
                let text = format!("Contesto riassunto da Pi:\n{text}");
                vec![upsert(ChatItem::Notice { id: format!("summary:{ts}"), level: NoticeLevel::Info, text })]
            }
            Msg::Custom { .. } | Msg::Other => Vec::new(),
        }
    }

    /// Il messaggio dell'assistente in corso, alla ripresa: i suoi blocchi
    /// continuano a crescere con i `Delta`.
    fn partial(&mut self, ts: u64, blocks: Vec<Block>) -> Vec<ChatEvent> {
        let mut events = Vec::new();
        for (index, block) in blocks.into_iter().enumerate() {
            match block {
                Block::Text { text } => events.extend(self.open_stream(ts, index, BlockKind::Text, text)),
                Block::Thinking { text } => events.extend(self.open_stream(ts, index, BlockKind::Thinking, text)),
                Block::Tool { id, name, args } => events.extend(self.tool_seen(&id, name, &args)),
                Block::Other => {}
            }
        }
        events
    }

    fn open_stream(&mut self, ts: u64, index: usize, kind: BlockKind, text: String) -> Option<ChatEvent> {
        if text.is_empty() {
            return None;
        }
        let id = block_id(kind, ts, index);
        self.streams.insert(id.clone(), Stream { ts, kind, text: text.clone() });
        Some(upsert(stream_item(id, kind, text, true)))
    }

    fn delta(&mut self, ts: u64, index: usize, kind: BlockKind, delta: String) -> Vec<ChatEvent> {
        if delta.is_empty() {
            return Vec::new();
        }
        let id = block_id(kind, ts, index);
        match self.streams.get_mut(&id) {
            Some(stream) => {
                if stream.text.len() + delta.len() <= MAX_STREAM_BYTES {
                    stream.text.push_str(&delta);
                }
                vec![ChatEvent::AppendText { id, delta }]
            }
            None => self.open_stream(ts, index, kind, delta).into_iter().collect(),
        }
    }

    /// Il messaggio definitivo sostituisce il testo ricostruito dai delta.
    fn final_answer(
        &mut self,
        ts: u64,
        blocks: Vec<Block>,
        stop: Option<&str>,
        error: Option<String>,
        usage: Option<Usage>,
        from_history: bool,
    ) -> Vec<ChatEvent> {
        let mut events = Vec::new();
        for (index, block) in blocks.into_iter().enumerate() {
            let (kind, text) = match block {
                Block::Text { text } => (BlockKind::Text, text),
                Block::Thinking { text } => (BlockKind::Thinking, text),
                Block::Tool { id, name, args } => {
                    events.extend(self.tool_seen(&id, name, &args));
                    continue;
                }
                Block::Other => continue,
            };
            let id = block_id(kind, ts, index);
            let streamed = self.streams.remove(&id).is_some();
            if streamed || !text.trim().is_empty() {
                events.push(upsert(stream_item(id, kind, text, false)));
            }
        }
        events.extend(self.close_streams(Some(ts)));
        if let Some(usage) = usage {
            self.add_usage(usage);
        }
        self.failed = stop == Some("error");
        match stop {
            Some("error") => {
                let error = error.filter(|e| !e.trim().is_empty()).unwrap_or_else(|| "errore sconosciuto".into());
                events.push(self.notice(NoticeLevel::Error, format!("Errore del modello: {error}")));
                if from_history {
                    events.push(turn_end_at(ts, TurnOutcome::Failed));
                }
            }
            Some("aborted") if from_history => events.push(turn_end_at(ts, TurnOutcome::Interrupted)),
            Some("length") => events.push(self.notice(
                NoticeLevel::Warn,
                "Risposta interrotta: raggiunto il limite di token del modello".to_string(),
            )),
            _ => {}
        }
        events
    }

    /// Chiude i blocchi ancora in streaming (di un messaggio o tutti).
    fn close_streams(&mut self, ts: Option<u64>) -> Vec<ChatEvent> {
        let mut ids: Vec<String> =
            self.streams.iter().filter(|(_, s)| ts.is_none_or(|ts| s.ts == ts)).map(|(id, _)| id.clone()).collect();
        ids.sort();
        ids.into_iter()
            .filter_map(|id| {
                let stream = self.streams.remove(&id)?;
                Some(upsert(stream_item(id, stream.kind, stream.text, false)))
            })
            .collect()
    }

    /// Chiude tutto cio' che e' rimasto aperto: blocchi e strumenti non finiti.
    fn close_open(&mut self, reason: &str) -> Vec<ChatEvent> {
        let mut events = self.close_streams(None);
        for id in &self.tool_order {
            let Some(tool) = self.tools.get_mut(id) else { continue };
            if tool.is_finished() {
                continue;
            }
            let ran = tool.status == ToolStatus::Running;
            tool.status = ToolStatus::Error;
            tool.output = Some(if ran { reason } else { NOT_RUN }.to_string());
            events.push(upsert(tool.item(id)));
        }
        events
    }

    fn add_usage(&mut self, usage: Usage) {
        let total = self.usage.get_or_insert(ChatUsage { input_tokens: 0, output_tokens: 0 });
        total.input_tokens = total.input_tokens.saturating_add(usage.input);
        total.output_tokens = total.output_tokens.saturating_add(usage.output);
    }

    /// Lo strumento `id`, creato se nuovo (gli strumenti piu' vecchi si dimenticano).
    fn tool(&mut self, id: &str, name: String) -> &mut Tool {
        if !self.tools.contains_key(id) {
            if self.tool_order.len() >= MAX_TOOLS {
                if let Some(old) = self.tool_order.pop_front() {
                    self.tools.remove(&old);
                }
            }
            self.tool_order.push_back(id.to_string());
        }
        let tool = self.tools.entry(id.to_string()).or_insert_with(|| Tool::new(name.clone()));
        if tool.name.is_empty() {
            tool.name = name;
        }
        tool
    }

    /// Una chiamata vista nel messaggio dell'assistente: se e' nuova, in attesa.
    fn tool_seen(&mut self, id: &str, name: String, args: &Value) -> Vec<ChatEvent> {
        if !is_tool_id(id) || self.tools.contains_key(id) {
            return Vec::new();
        }
        let tool = self.tool(id, name);
        tool.set_args(args);
        vec![upsert(tool.item(id))]
    }

    fn tool_start(&mut self, id: &str, name: String, args: &Value) -> Vec<ChatEvent> {
        if !is_tool_id(id) || self.tools.get(id).is_some_and(Tool::is_finished) {
            return Vec::new();
        }
        let tool = self.tool(id, name);
        tool.set_args(args);
        tool.status = ToolStatus::Running;
        vec![upsert(tool.item(id))]
    }

    fn tool_update(&mut self, id: &str, name: String, output: Option<String>) -> Vec<ChatEvent> {
        if !is_tool_id(id) || self.tools.get(id).is_some_and(Tool::is_finished) {
            return Vec::new();
        }
        let tool = self.tool(id, name);
        tool.status = ToolStatus::Running;
        if output.is_some() {
            tool.output = output;
        }
        vec![upsert(tool.item(id))]
    }

    fn tool_end(
        &mut self,
        id: &str,
        name: String,
        output: Option<String>,
        error: bool,
        patch: Option<String>,
    ) -> Vec<ChatEvent> {
        if !is_tool_id(id) {
            return Vec::new();
        }
        let tool = self.tool(id, name);
        tool.status = if error { ToolStatus::Error } else { ToolStatus::Done };
        tool.output = output.filter(|text| !text.trim().is_empty());
        let applied = patch.as_deref().and_then(|patch| diff_from_patch(tool.file.as_deref(), patch));
        tool.diffs = match applied {
            Some(diff) => vec![diff],
            None if error => Vec::new(),
            None => tool.planned.clone(),
        };
        vec![upsert(tool.item(id))]
    }

    /// Pi ha finito: si chiude quanto rimasto aperto e il turno.
    fn settled(&mut self, aborted: bool) -> Vec<ChatEvent> {
        let mut events = self.close_open(INTERRUPTED);
        events.extend(self.prompt_closed());
        let outcome = if aborted {
            TurnOutcome::Interrupted
        } else if self.failed {
            TurnOutcome::Failed
        } else {
            TurnOutcome::Ok
        };
        self.turns += 1;
        self.failed = false;
        let id = format!("turn:{}", self.turns);
        events.push(upsert(ChatItem::TurnEnd { id, outcome, usage: self.usage.take() }));
        events
    }

    /// Il dialogo e' finito, o non si sa piu' se c'e' (il collegamento e' caduto: se e' ancora
    /// aperto torna con la prossima storia).
    pub fn prompt_closed(&mut self) -> Vec<ChatEvent> {
        self.question.take().map(|id| ChatEvent::Remove { id }).into_iter().collect()
    }

    /// Un dialogo di un'estensione. Pi avvisa le altre che c'e', ma non da' loro modo di
    /// rispondere: si risponde nel riquadro del terminale.
    fn prompt(&mut self, title: Option<String>) -> Vec<ChatEvent> {
        let mut events = self.prompt_closed();
        self.questions += 1;
        let id = format!("question:{}", self.questions);
        let prompt = title.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Pi aspetta una risposta".to_string());
        events.push(upsert(ChatItem::terminal_question(id.clone(), prompt, Vec::new())));
        self.question = Some(id);
        events
    }
}

fn turn_end_at(ts: u64, outcome: TurnOutcome) -> ChatEvent {
    upsert(ChatItem::TurnEnd { id: format!("turn:h:{ts}"), outcome, usage: None })
}
