//! L'app finta dei test: il processo e' un elenco di righe, il tempo passa quando lo dice
//! il test, l'interfaccia risponde come deciso prima.

use super::events::{
    AssistantActionState, AssistantEvent, AssistantItem, AssistantOrigin, AssistantPhase, AssistantRequestState,
};
use super::port::{Agent, AssistantPort, AssistantProcess, Installation, ProcessSink};
use super::service::AssistantService;
use super::ui::{AssistantLaunchPlan, AssistantUiAction, AssistantUiReply};
use crate::agents::testing::{FakeIntegration, FAKE_QUESTION};
use crate::agents::AssistantToolSpec;
use crate::automation::{AssistantDesk, AssistantTool, AutomationState, SessionCredential};
use crate::board::Board;
use crate::chat::{OpenSession, Reading, SessionActivity};
use crate::control::testing::{board_view, ControlledFake, FakeControl, SESSIONS_WORKSPACE};
use crate::control::WorkspaceBoard;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub struct FakeProcess {
    pub written: Mutex<Vec<String>>,
    pub killed: AtomicBool,
    sink: Mutex<Option<Arc<dyn ProcessSink>>>,
}

impl FakeProcess {
    /// Il processo scrive queste righe.
    pub fn say(&self, lines: &[&str]) {
        let sink = self.sink.lock().unwrap().clone().expect("processo in ascolto");
        for line in lines {
            sink.line(line);
        }
    }

    pub fn exit(&self, stderr: &str) {
        let sink = self.sink.lock().unwrap().clone().expect("processo in ascolto");
        sink.ended(stderr);
    }

    /// Le domande arrivate al processo.
    pub fn questions(&self) -> Vec<String> {
        let written = self.written.lock().unwrap();
        written.iter().filter_map(|line| line.strip_prefix(FAKE_QUESTION)).map(str::to_string).collect()
    }

    pub fn is_killed(&self) -> bool {
        self.killed.load(Ordering::SeqCst)
    }
}

impl AssistantProcess for FakeProcess {
    fn listen(&self, sink: Arc<dyn ProcessSink>) {
        *self.sink.lock().unwrap() = Some(sink);
    }

    fn send(&self, line: String) {
        self.written.lock().unwrap().push(line);
    }

    fn kill(&self) {
        self.killed.store(true, Ordering::SeqCst);
    }

    fn dismiss(&self, farewell: Vec<String>) {
        farewell.into_iter().for_each(|line| self.send(line));
        self.kill();
    }
}

pub struct FakeApp {
    pub control: FakeControl,
    /// I workspace archiviati; l'interfaccia finta li ripristina davvero.
    pub archived: Mutex<Vec<WorkspaceBoard>>,
    pub enabled: AtomicBool,
    pub supported: AtomicBool,
    pub installation: Mutex<Installation>,
    /// L'id dell'agente che risponde.
    pub agent: Mutex<&'static str>,
    /// Il prossimo avvio fallisce.
    pub broken: AtomicBool,
    pub processes: Mutex<Vec<Arc<FakeProcess>>>,
    pub credentials: Mutex<Vec<String>>,
    pub events: Mutex<Vec<AssistantEvent>>,
    pub reading: Mutex<Reading>,
    /// Le richieste all'interfaccia, in ordine.
    pub ui: Mutex<Vec<AssistantUiAction>>,
    pub plan: Mutex<AssistantLaunchPlan>,
    pub waiting: Mutex<Option<AssistantUiReply>>,
    pub ui_error: Mutex<Option<String>>,
    runtime: &'static FakeIntegration,
    automation: AutomationState,
    jobs: Mutex<Vec<(Duration, Job)>>,
    clock: AtomicI64,
    files: PathBuf,
}

impl ControlledFake for FakeApp {
    fn control(&self) -> &FakeControl {
        &self.control
    }
}

impl AssistantPort for FakeApp {
    fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    fn save_enabled(&self, enabled: bool) -> Result<(), String> {
        self.enabled.store(enabled, Ordering::SeqCst);
        Ok(())
    }

    fn agent(&self) -> Option<Agent> {
        let agent = Agent { id: *self.agent.lock().unwrap(), name: "Finto", runtime: self.runtime };
        self.supported.load(Ordering::SeqCst).then_some(agent)
    }

    fn installation(&self, _: &Agent) -> Installation {
        *self.installation.lock().unwrap()
    }

    fn credential(&self) -> Result<SessionCredential, String> {
        let credential = self.automation.issue_assistant_credential()?;
        self.credentials.lock().unwrap().push(credential.session().to_string());
        Ok(credential)
    }

    fn files_dir(&self) -> Result<PathBuf, String> {
        Ok(self.files.clone())
    }

    fn exe(&self) -> Result<String, String> {
        Ok("cli-companion".into())
    }

    fn spawn(&self, _: Command) -> Result<Arc<dyn AssistantProcess>, String> {
        if self.broken.load(Ordering::SeqCst) {
            return Err("non trovato".into());
        }
        let process = Arc::new(FakeProcess::default());
        self.processes.lock().unwrap().push(process.clone());
        Ok(process)
    }

    fn archived_boards(&self) -> Vec<WorkspaceBoard> {
        self.archived.lock().unwrap().clone()
    }

    fn read_session(&self, _: &OpenSession) -> Result<Reading, String> {
        Ok(self.reading.lock().unwrap().clone())
    }

    fn ask_ui(&self, action: AssistantUiAction) -> Result<AssistantUiReply, String> {
        let reply = match &action {
            AssistantUiAction::PlanLaunch { .. } => AssistantUiReply::Plan { plan: self.plan.lock().unwrap().clone() },
            AssistantUiAction::ListWaiting => self.waiting.lock().unwrap().clone().expect("voci in attesa"),
            AssistantUiAction::Go { .. }
            | AssistantUiAction::Open { .. }
            | AssistantUiAction::RestoreWorkspace { .. } => AssistantUiReply::Done,
        };
        self.ui.lock().unwrap().push(action.clone());
        if let Some(error) = self.ui_error.lock().unwrap().clone() {
            return Err(error);
        }
        if let AssistantUiAction::RestoreWorkspace { workspace_id } = &action {
            self.unarchive(workspace_id);
        }
        Ok(reply)
    }

    fn publish(&self, event: &AssistantEvent) {
        self.events.lock().unwrap().push(event.clone());
    }

    fn defer(&self, delay: Duration, job: Job) {
        self.jobs.lock().unwrap().push((delay, job));
    }

    fn now(&self) -> i64 {
        self.clock.load(Ordering::SeqCst)
    }
}

impl FakeApp {
    pub fn process(&self) -> Arc<FakeProcess> {
        self.processes.lock().unwrap().last().expect("processo avviato").clone()
    }

    pub fn spawned(&self) -> usize {
        self.processes.lock().unwrap().len()
    }

    /// Passa il tempo: scattano le attese cominciate fin qui, se erano abbastanza corte.
    pub fn elapse(&self, time: Duration) {
        self.clock.fetch_add(i64::try_from(time.as_millis()).unwrap(), Ordering::SeqCst);
        let mut due = Vec::new();
        self.jobs.lock().unwrap().retain_mut(|(delay, job)| {
            if *delay <= time {
                due.push(std::mem::replace(job, Box::new(|| {})));
                return false;
            }
            *delay -= time;
            true
        });
        for job in due {
            job();
        }
    }

    /// Le richieste all'interfaccia finora; poi l'elenco riparte vuoto.
    pub fn asked_ui(&self) -> Vec<AssistantUiAction> {
        std::mem::take(&mut *self.ui.lock().unwrap())
    }

    /// Archivia il workspace `name` con questa board, al posto di quella che aveva.
    pub fn archive(&self, name: &str, board: &Board) {
        let mut archived = self.archived.lock().unwrap();
        archived.retain(|other| other.view.workspace_id != board.workspace_id);
        archived.push(WorkspaceBoard { name: name.into(), group: None, view: board_view(board) });
    }

    /// Riporta il workspace fra gli attivi, se e' archiviato.
    pub fn unarchive(&self, workspace_id: &str) {
        let mut archived = self.archived.lock().unwrap();
        if let Some(at) = archived.iter().position(|board| board.view.workspace_id == workspace_id) {
            self.control.boards.lock().unwrap().push(archived.remove(at));
        }
    }

    /// Aggiunge una sessione aperta nel workspace `ws-1`.
    pub fn open_tab(&self, tab_id: &str, title: &str) {
        self.control.sessions.lock().unwrap().push(OpenSession {
            tab_id: tab_id.into(),
            agent_id: "fake".into(),
            title: title.into(),
            activity: SessionActivity::Idle,
            awaits_terminal: false,
            worker: false,
        });
    }

    pub fn edit_tab(&self, tab_id: &str, edit: impl FnOnce(&mut OpenSession)) {
        let mut sessions = self.control.sessions.lock().unwrap();
        edit(sessions.iter_mut().find(|session| session.tab_id == tab_id).expect("tab"));
    }
}

/// Il servizio con la sua app.
pub struct Stage {
    pub app: Arc<FakeApp>,
    pub service: Arc<AssistantService>,
}

pub fn stage() -> Stage {
    // Le sessioni finte stanno in "Alfa" (`ws-1`).
    let control = FakeControl::default();
    control.show("Alfa", board_view(&Board::new(SESSIONS_WORKSPACE)));
    // La cartella serve solo a esistere: il processo e' finto.
    let files = std::env::temp_dir().join(format!("cc-assistant-{}", std::process::id()));
    let yes = || AtomicBool::new(true);
    let app = Arc::new(FakeApp {
        control,
        archived: Mutex::default(),
        enabled: yes(),
        supported: yes(),
        installation: Mutex::new(Installation::Suitable),
        agent: Mutex::new("fake"),
        broken: AtomicBool::new(false),
        processes: Mutex::default(),
        credentials: Mutex::default(),
        events: Mutex::default(),
        reading: Mutex::default(),
        ui: Mutex::default(),
        plan: Mutex::new(AssistantLaunchPlan {
            launch_id: Some("l1".into()),
            label: "Finto".into(),
            takes_message: true,
        }),
        waiting: Mutex::default(),
        ui_error: Mutex::default(),
        runtime: Box::leak(Box::new(FakeIntegration::full("fake"))),
        automation: AutomationState::default(),
        jobs: Mutex::default(),
        clock: AtomicI64::new(1_000_000),
        files,
    });
    // Uno solo: le sessioni finte ne dichiarano uno, e gli altri restano eseguibili dal test.
    let tools = vec![AssistantToolSpec {
        name: AssistantTool::Overview.name().into(),
        description: "Everything".into(),
        input_schema: serde_json::json!({ "type": "object" }),
    }];
    Stage { service: AssistantService::new(app.clone(), tools), app }
}

/// Una domanda a cui la sessione sta rispondendo, con gli strumenti verificati.
pub fn answering() -> Stage {
    let stage = stage();
    stage.ask("Ciao").unwrap();
    stage.app.process().say(&["ready", "tools overview"]);
    stage
}

impl Stage {
    /// Una domanda scritta.
    pub fn ask(&self, text: &str) -> Result<(), String> {
        self.service.ask(text, AssistantOrigin::Typed)
    }

    pub fn items(&self) -> Vec<AssistantItem> {
        self.service.view().items
    }

    pub fn phase(&self) -> AssistantPhase {
        self.service.view().phase
    }

    /// Il modello chiama uno strumento dalla sessione in uso.
    pub fn call(&self, tool: AssistantTool, params: Value) -> Result<Value, String> {
        let session = self.app.credentials.lock().unwrap().last().cloned().unwrap_or_default();
        self.service.call(&session, tool, &params)
    }

    /// Le risposte, gia' finite o no.
    pub fn answers(&self) -> Vec<String> {
        let answer = |item| match item {
            AssistantItem::Answer { text, .. } => Some(text),
            _ => None,
        };
        self.items().into_iter().filter_map(answer).collect()
    }

    /// Id, stato ed esito di ogni richiesta.
    pub fn requests(&self) -> Vec<(String, AssistantRequestState, Option<String>)> {
        let request = |item| match item {
            AssistantItem::Request { id, state, outcome, .. } => Some((id, state, outcome)),
            _ => None,
        };
        self.items().into_iter().filter_map(request).collect()
    }

    /// Lo stato e i dettagli dell'ultimo strumento usato.
    pub fn last_action(&self) -> (AssistantActionState, Option<String>) {
        let action = |item| match item {
            AssistantItem::Action { state, detail, .. } => Some((state, detail)),
            _ => None,
        };
        self.items().into_iter().rev().find_map(action).expect("strumento usato")
    }
}
