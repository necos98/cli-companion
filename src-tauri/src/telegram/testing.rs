//! Finti per i test: token di fantasia, trasporto in memoria, orologio fermo.
//! Nessun test di questo modulo usa la rete o il portachiavi vero.

mod workers;

use super::overview::WorkspaceOverview;
use super::port::{AppPort, Origin, RemoteSession, WorkspaceBoard};
use super::status::TelegramStatus;
use super::token::BotToken;
use super::transport::{NoReply, Reply, Transport};
use crate::agents::testing::FakeIntegration;
use crate::agents::{ChatContext, TerminalInput};
use crate::automation::{AnswerError, QuestionRef};
use crate::board::{
    AgentGate, Board, BoardView, FailCause, FailReason, Finished, Run, RunPhase, Task, TaskAction, TaskRef, TaskReport,
    TaskSpec, TaskState, WorkerActivity,
};
use crate::chat::{AfarError, ChatHub, OpenSession, RemoteDecision, TurnWatch};
use crate::platform::Target;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use workers::Workers;

pub const FAKE_TOKEN: &str = "123456:FINTO-token_di-fantasia-per-i-test";
pub const USER_ID: i64 = 1001;
pub const STRANGER_ID: i64 = 2002;
pub const NOW_MS: i64 = 1_800_000_000_000;

/// Limite di un'attesa su un altro thread: scatta solo se il codice e' rotto.
pub const PATIENCE: Duration = Duration::from_secs(20);

pub fn fake_token() -> BotToken {
    BotToken::parse(FAKE_TOKEN).unwrap()
}

#[derive(Default)]
struct Script {
    replies: HashMap<String, VecDeque<Result<Reply, NoReply>>>,
    calls: Vec<(String, Value)>,
    cancelled: bool,
}

/// Una Bot API finta: le risposte si preparano per metodo. Senza una risposta
/// pronta `getUpdates` aspetta (come il long polling) finche' non viene annullata,
/// gli altri metodi riescono.
#[derive(Default)]
pub struct FakeTransport {
    script: Mutex<Script>,
    changed: Condvar,
}

impl FakeTransport {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn push(&self, method: &str, reply: Result<Reply, NoReply>) {
        self.script.lock().unwrap().replies.entry(method.to_string()).or_default().push_back(reply);
        self.changed.notify_all();
    }

    pub fn reply_ok(&self, method: &str, result: Value) {
        let body = json!({ "ok": true, "result": result }).to_string().into_bytes();
        self.push(method, Ok(Reply { status: 200, body }));
    }

    pub fn refuse(&self, method: &str, code: u16, extra: Value) {
        let mut body = json!({ "ok": false, "error_code": code, "description": "rifiutato" });
        for (key, value) in extra.as_object().into_iter().flatten() {
            body[key] = value.clone();
        }
        self.push(method, Ok(Reply { status: code, body: body.to_string().into_bytes() }));
    }

    pub fn offline(&self, method: &str) {
        self.push(method, Err(NoReply::Network));
    }

    /// I parametri delle chiamate a `method`, in ordine.
    pub fn calls(&self, method: &str) -> Vec<Value> {
        let script = self.script.lock().unwrap();
        script.calls.iter().filter(|(name, _)| name == method).map(|(_, params)| params.clone()).collect()
    }

    pub fn sent_texts(&self) -> Vec<String> {
        self.calls("sendMessage").iter().map(|p| p["text"].as_str().unwrap().to_string()).collect()
    }

    /// Aspetta che le chiamate a `method` siano almeno `count`.
    pub fn wait_for(&self, method: &str, count: usize) {
        let script = self.script.lock().unwrap();
        let missing = |s: &mut Script| s.calls.iter().filter(|(name, _)| name == method).count() < count;
        let (_script, timeout) = self.changed.wait_timeout_while(script, PATIENCE, missing).unwrap();
        assert!(!timeout.timed_out(), "{method}: meno di {count} chiamate");
    }

    /// Aspetta che il trasporto venga annullato.
    pub fn wait_cancelled(&self) {
        let script = self.script.lock().unwrap();
        let (_script, timeout) = self.changed.wait_timeout_while(script, PATIENCE, |script| !script.cancelled).unwrap();
        assert!(!timeout.timed_out(), "trasporto non annullato");
    }
}

impl Transport for FakeTransport {
    fn post(&self, token: &BotToken, method: &str, params: &Value, _timeout: Duration) -> Result<Reply, NoReply> {
        assert_eq!(token.expose(), FAKE_TOKEN);
        let mut script = self.script.lock().unwrap();
        if script.cancelled {
            return Err(NoReply::Cancelled);
        }
        script.calls.push((method.to_string(), params.clone()));
        self.changed.notify_all();
        loop {
            if script.cancelled {
                return Err(NoReply::Cancelled);
            }
            if let Some(reply) = script.replies.get_mut(method).and_then(VecDeque::pop_front) {
                return reply;
            }
            if method != "getUpdates" {
                return Ok(Reply { status: 200, body: br#"{"ok":true,"result":{}}"#.to_vec() });
            }
            script = self.changed.wait(script).unwrap();
        }
    }

    fn cancel(&self) {
        self.script.lock().unwrap().cancelled = true;
        self.changed.notify_all();
    }
}

/// Un aggiornamento con un messaggio di testo in chat privata, scritto adesso.
pub fn private_message(update_id: i64, user_id: i64, text: &str) -> Value {
    message_at(update_id, user_id, text, NOW_MS / 1000)
}

/// Un pulsante toccato sotto il messaggio 1 di una chat privata.
pub fn tap_update(update_id: i64, user_id: i64, data: &str) -> Value {
    json!({
        "update_id": update_id,
        "callback_query": {
            "id": format!("tap-{update_id}"),
            "from": { "id": user_id, "is_bot": false, "first_name": "Ada" },
            "message": { "message_id": 1, "date": NOW_MS / 1000, "chat": { "id": user_id, "type": "private" } },
            "data": data,
        }
    })
}

pub fn message_at(update_id: i64, user_id: i64, text: &str, date: i64) -> Value {
    json!({
        "update_id": update_id,
        "message": {
            "message_id": 1,
            "date": date,
            "from": { "id": user_id, "is_bot": false, "first_name": "Ada", "last_name": "Prova", "username": "ada_prova" },
            "chat": { "id": user_id, "type": "private" },
            "text": text,
        }
    })
}

/// Un orologio che si muove solo quando lo dice il test.
#[derive(Clone)]
pub struct FakeClock(Arc<AtomicI64>);

impl FakeClock {
    pub fn new() -> Self {
        Self(Arc::new(AtomicI64::new(NOW_MS)))
    }

    pub fn advance(&self, by: Duration) {
        self.0.fetch_add(by.as_millis() as i64, Ordering::SeqCst);
    }

    pub fn reader(&self) -> super::link::Clock {
        let time = self.0.clone();
        Box::new(move || time.load(Ordering::SeqCst))
    }
}

/// L'app vista da Telegram, con una panoramica fissa e gli stati pubblicati. Le
/// decisioni si annotano soltanto; i permessi passano dall'hub vero della chat.
#[derive(Default)]
pub struct FakeApp {
    pub workspaces: Mutex<Vec<WorkspaceOverview>>,
    pub published: Mutex<Vec<TelegramStatus>>,
    news: Condvar,
    pub boards: Mutex<Vec<WorkspaceBoard>>,
    /// Le decisioni ricevute, in ordine.
    pub decisions: Mutex<Vec<String>>,
    /// Il rifiuto delle prossime decisioni.
    pub refusal: Mutex<Option<String>>,
    /// L'esito delle prossime risposte a un worker.
    pub answer_error: Mutex<Option<AnswerError>>,
    pub hub: ChatHub,
    /// L'agente di tutte le sessioni.
    pub agent: FakeAgent,
    /// Le sessioni aperte, tutte nel workspace `ws-1`.
    pub sessions: Mutex<Vec<OpenSession>>,
    /// I tab il cui agente ha ricevuto un messaggio: l'interfaccia li mostra al lavoro.
    pub replied: Mutex<Vec<String>>,
    /// Dove girano le azioni.
    pub workers: Workers,
}

pub struct FakeAgent(pub FakeIntegration);

impl Default for FakeAgent {
    fn default() -> Self {
        Self(FakeIntegration::full("fake"))
    }
}

struct NoTerminal;

impl TerminalInput for NoTerminal {
    fn write(&self, _: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn write_after(&self, _: Duration, _: Vec<u8>) {}
}

pub fn chat_context(tab_id: &str) -> ChatContext {
    let terminal = Arc::new(NoTerminal);
    ChatContext { tab_id: tab_id.to_string(), target: Target::Windows, transcript_path: None, terminal }
}

impl FakeApp {
    /// Aspetta che sia stato pubblicato uno stato che soddisfa `wanted`.
    pub fn wait_published(&self, wanted: impl Fn(&TelegramStatus) -> bool) {
        let published = self.published.lock().unwrap();
        let missing = |all: &mut Vec<TelegramStatus>| !all.iter().any(&wanted);
        let (_published, timeout) = self.news.wait_timeout_while(published, PATIENCE, missing).unwrap();
        assert!(!timeout.timed_out(), "stato mai pubblicato");
    }
}

impl FakeApp {
    /// Mette questa board al posto di quella con lo stesso workspace.
    pub fn show(&self, name: &str, view: BoardView) {
        let mut boards = self.boards.lock().unwrap();
        boards.retain(|board| board.view.workspace_id != view.workspace_id);
        boards.push(WorkspaceBoard { name: name.into(), view });
    }

    /// Le decisioni ricevute finora; poi l'elenco riparte vuoto.
    pub fn decided(&self) -> Vec<String> {
        std::mem::take(&mut *self.decisions.lock().unwrap())
    }

    fn decide(&self, what: String) -> Result<(), String> {
        self.decisions.lock().unwrap().push(what);
        self.refusal.lock().unwrap().clone().map_or(Ok(()), Err)
    }
}

impl AppPort for Arc<FakeApp> {
    fn overview(&self) -> Vec<WorkspaceOverview> {
        self.workspaces.lock().unwrap().clone()
    }

    fn publish(&self, status: &TelegramStatus) {
        self.published.lock().unwrap().push(status.clone());
        self.news.notify_all();
    }

    fn boards(&self) -> Vec<WorkspaceBoard> {
        self.boards.lock().unwrap().clone()
    }

    fn board(&self, workspace_id: &str) -> Option<WorkspaceBoard> {
        self.boards().into_iter().find(|board| board.view.workspace_id == workspace_id)
    }

    fn run(&self, job: Box<dyn FnOnce() + Send>) {
        self.workers.run(job);
    }

    fn set_paused(&self, workspace_id: &str, paused: bool) -> Result<(), String> {
        self.decide(format!("pause {workspace_id} {paused}"))
    }

    fn act_on_task(&self, task: &TaskRef, action: TaskAction) -> Result<(), String> {
        self.decide(format!("{action:?} {}/{}", task.workspace_id, task.task_id))
    }

    fn decide_proposal(&self, workspace_id: &str, id: &str, accept: bool, standby: bool) -> Result<(), String> {
        self.decide(format!("proposal {workspace_id}/{id} accept={accept} standby={standby}"))
    }

    fn decide_settings(&self, workspace_id: &str, id: &str, accept: bool) -> Result<(), String> {
        self.decide(format!("settings {workspace_id}/{id} accept={accept}"))
    }

    fn answer(&self, question: &QuestionRef, text: &str) -> Result<(), AnswerError> {
        if let Some(error) = self.answer_error.lock().unwrap().clone() {
            return Err(error);
        }
        let QuestionRef { workspace_id, task_id, question_id } = question;
        self.decisions.lock().unwrap().push(format!("answer {workspace_id}/{task_id}/{question_id}: {text}"));
        Ok(())
    }

    fn sessions(&self) -> Vec<RemoteSession> {
        let sessions = self.sessions.lock().unwrap().clone();
        let remote = |session: OpenSession| {
            let at_rest = self.hub.is_at_rest(&session.tab_id);
            RemoteSession { session, workspace_id: "ws-1".into(), workspace: "Alfa".into(), at_rest }
        };
        sessions.into_iter().map(remote).collect()
    }

    fn send_to_session(&self, session: &OpenSession, text: &str) -> Result<TurnWatch, AfarError> {
        let (tab, agent) = (&session.tab_id, &session.agent_id);
        self.hub.open_unattended(&self.agent.0, agent, chat_context(tab)).map_err(AfarError::Unavailable)?;
        self.hub.wait_to_send(tab)?;
        let watch = self.hub.send_from_afar(tab, text)?;
        self.replied.lock().unwrap().push(tab.clone());
        Ok(watch)
    }

    fn interrupt_session(&self, session: &OpenSession) -> Result<bool, String> {
        self.hub.open_unattended(&self.agent.0, &session.agent_id, chat_context(&session.tab_id))?;
        if !self.hub.can_interrupt(&session.tab_id) {
            return Ok(false);
        }
        self.hub.interrupt(&session.tab_id).map(|()| true)
    }

    fn origin(&self, tab_id: &str, agent_id: &str) -> Origin {
        Origin { workspace: format!("Workspace di {tab_id}"), agent: agent_id.to_string() }
    }

    fn decide_permission(&self, tab_id: &str, id: &str, decision: RemoteDecision) -> bool {
        self.hub.decide_remotely(tab_id, id, decision)
    }

    fn release_permissions(&self) {
        self.hub.remote_approver_left();
    }
}

/// Aggiunge alla board un task "Titolo <id>" in questo stato.
pub fn put_task(board: &mut Board, id: &str, state: TaskState) {
    let mut task = board.tasks.iter().position(|t| t.id == id).map(|at| board.tasks.remove(at)).unwrap_or_else(|| {
        let spec = TaskSpec { id: id.into(), title: format!("Titolo {id}"), ..TaskSpec::default() };
        Task::from_spec(spec, 0)
    });
    task.set_state(state);
    board.tasks.push(task);
}

pub fn finished(at: i64, report: Option<TaskReport>) -> Finished {
    Finished { started_at: Some(0), finished_at: at, report }
}

pub fn failed(at: i64, reason: FailReason) -> TaskState {
    TaskState::Failed { finished: finished(at, None), cause: FailCause::Other, reason: Some(reason) }
}

pub fn live(worker: WorkerActivity) -> TaskState {
    let phase = RunPhase::Live { session: "tab-1".into(), worker };
    TaskState::Running(Run { started_at: 0, previous_attempt: None, phase })
}

pub fn board_view(board: &Board) -> BoardView {
    board.view_with(None, false, &AgentGate::default())
}

/// Cartella temporanea che si elimina da sola.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("cc-telegram-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
