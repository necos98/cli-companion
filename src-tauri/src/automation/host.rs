//! Effetti verso l'esterno dell'automazione: il trait `Host` (eventi Tauri,
//! git, file, timer, workspace) e la sua implementazione reale `TauriHost`.
//! I test usano un host finto (vedi `tests`).

use super::process::CancelFlag;
use super::*;
use crate::agents::{self, AutomationRequest, AutomationStart};
use crate::bots::AgentBot;
use crate::platform::{Target, TargetKind};
use crate::project::{Project, ProposalRequest, TaskOutcome};
use crate::schedule::{Schedule, ScheduleState};
use crate::user_skills::targets;
use crate::workspaces::{SettingsPatch, WorkspaceStore};
use crate::wsl::wsl_dir_exists;
use tauri::Emitter;

/// Eventi Tauri verso il frontend.
const SPAWN_EVENT: &str = "automation-spawn";
const CLOSE_EVENT: &str = "automation-close";
const UPDATE_EVENT: &str = "automation-update";
const BOARD_EVENT: &str = "board-update";
const NOTICE_EVENT: &str = "task-notify";
const SCHEDULE_EVENT: &str = "schedule-state";
const E2E_EVENT: &str = "e2e-update";

/// Effetti verso l'esterno. `Clone + Send + 'static`: i timer li portano in
/// un thread.
pub trait Host: Clone + Send + 'static {
    /// Workspace in cui e' aperto il tab (None se il tab non ha un pty vivo).
    fn tab_workspace(&self, tab_id: &str) -> Option<Workspace>;
    /// La cartella esiste nell'ambiente del workspace?
    fn dir_exists(&self, ws: &Workspace, path: &str) -> bool;
    /// Comando da digitare e variabili d'ambiente del tab per avviare l'agente.
    fn launch_command(
        &self,
        agent: &str,
        env_kind: TargetKind,
        req: &AutomationRequest,
    ) -> Result<AutomationStart, String>;
    /// Prepara le variabili d'ambiente del PTY del tab `tab_id`: il backend le
    /// applica allo spawn del tab, nulla passa dal frontend. Prima di `emit_spawn`.
    fn stage_env(&self, tab_id: &str, env: Vec<(String, String)>);
    /// File con le regole di permesso pre-approvate/vietate del workspace per
    /// l'agente `agent`, scritto dal contratto `WorkerPermissions` e nel formato
    /// di path del suo ambiente. `None` = nessuna regola o agente senza il contratto.
    fn worker_permissions_file(&self, _ws: &Workspace, _agent: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn emit_spawn(&self, ev: &SpawnEvent);
    fn emit_close(&self, tab_id: &str);
    fn emit_update(&self, info: &AutomationTabInfo);
    /// Esegue `job` dopo `delay` su un altro thread.
    fn defer(&self, delay: Duration, job: Box<dyn FnOnce() + Send>);
    /// Mette `data` nella coda di scrittura del terminale del tab: non blocca.
    fn write_to_tab(&self, tab_id: &str, data: &[u8]) -> Result<(), String>;
    /// Ferma il thread che chiama per `delay`. Mai sotto un lock.
    fn pause(&self, delay: Duration);
    /// Workspace per id.
    fn workspace(&self, id: &str) -> Option<Workspace>;
    /// Esegue `git <args>` in `dir` nell'ambiente del workspace (argv, mai
    /// una shell). `Err` solo se git non parte.
    fn git(&self, ws: &Workspace, dir: &str, args: &[&str]) -> Result<GitOut, String>;
    /// Aggiunge `line` al file `file` (info/exclude) se manca.
    fn append_exclude(&self, ws: &Workspace, file: &str, line: &str) -> Result<(), String>;
    /// Repository del workspace: "." se la root e' un repo, piu' le
    /// sottocartelle dirette con un `.git`.
    fn list_repos(&self, ws: &Workspace) -> Result<Vec<String>, String>;
    /// Il percorso (file o cartella) esiste nell'ambiente del workspace?
    fn path_exists(&self, ws: &Workspace, path: &str) -> bool;
    /// Copia ricorsiva `src` -> `dst` (file o cartella), creando le cartelle padre.
    fn copy_path(&self, ws: &Workspace, src: &str, dst: &str) -> Result<(), String>;
    /// Esegue un comando dell'utente (setup / pulizia / E2E) con la shell della
    /// piattaforma, cwd `dir`, `env` in piu'. `Err` solo se non parte, scade o
    /// viene annullato. Annullabile: con `cancel` alzato il comando e tutto il
    /// suo albero di processi vengono uccisi ("cancelled"); gia' alzato = non parte.
    fn run_hook(
        &self,
        ws: &Workspace,
        dir: &str,
        command: &str,
        env: &[(String, String)],
        timeout: Duration,
        cancel: Option<&CancelFlag>,
    ) -> Result<GitOut, String>;
    /// Legge un file di testo UTF-8 (BOM tolto) nell'ambiente del workspace.
    /// `Ok(None)` se non esiste; `Err` se supera `max_bytes`, non e' UTF-8 o
    /// non e' leggibile.
    fn read_text_file(&self, ws: &Workspace, path: &str, max_bytes: u64) -> Result<Option<String>, String>;
    /// Elimina un file (mai una cartella). Ok anche se non esiste.
    fn remove_file(&self, ws: &Workspace, path: &str) -> Result<(), String>;
    fn save_board(&self, board: &Board) -> Result<(), String>;
    fn delete_board(&self, ws_id: &str);
    /// Aggiunge all'archivio del workspace i task conclusi usciti dalla board.
    fn archive_tasks(&self, ws_id: &str, tasks: &[Task]) -> Result<(), String>;
    fn emit_board(&self, view: &BoardView);
    /// Esecuzione E2E manuale di un repository partita o conclusa (evento `e2e-update`).
    fn emit_e2e(&self, ev: &e2e::E2eEvent);
    /// Notifica di sistema (evento `task-notify`): il frontend la mostra.
    fn emit_notice(&self, notice: &Notice);
    /// Tutti i workspace.
    fn workspaces(&self) -> Vec<Workspace>;
    /// Minuti locali del giorno all'istante `now` (unix ms).
    fn local_minute(&self, now: i64) -> u16;
    fn emit_schedule(&self, state: &ScheduleState);
    fn save_schedule(&self, s: &Schedule) -> Result<(), String>;
    /// Prende o rilascia il blocco dello standby.
    fn set_keep_awake(&self, on: bool);
    /// Archivio sorgente delle skill utente (`<app data>/user-skills`).
    fn skills_store_dir(&self) -> Result<std::path::PathBuf, String>;
    /// Ambienti in cui le skill utente devono comparire: Windows e le distro WSL
    /// in uso (vedi `user_skills::targets`).
    fn skill_targets(&self) -> Vec<SkillTarget>;
    /// Applica una patch alle impostazioni del workspace (rivalidata sulla
    /// configurazione attuale, salvata su disco) e ritorna il workspace.
    fn apply_settings(&self, ws_id: &str, patch: &SettingsPatch) -> Result<Workspace, String>;
    /// Gli avvii integrati e dei Bot abilitati che `default_launch` puo'
    /// nominare (vedi `workspaces::shared_launch_ids`).
    fn shared_launch_ids(&self) -> Vec<String>;
    /// I Bot-agente, tutti (anche i disabilitati), nell'ordine dell'elenco: da
    /// qui si risolvono i Bot dei task (vedi `board::SpecContext`).
    fn agent_bots(&self) -> Vec<AgentBot>;
    /// Ultima prontezza nota di `agent` nel target di `ws`, SENZA bloccare (sicuro
    /// sotto il lock del registro). `None`: non nota ancora, un controllo e'
    /// partito e a fine lavoro l'automazione rivaluta le board.
    fn agent_readiness(&self, ws: &Workspace, agent: &str) -> Option<Readiness>;
    /// Prontezza fresca di `agent` nel target di `ws`; aggiorna quella nota.
    /// BLOCCANTE (lancia processi): mai sotto un lock.
    fn probe_agent(&self, ws: &Workspace, agent: &str) -> Readiness;
    /// Il Progetto del workspace com'e' ora (vuoto se non c'e' ancora un file;
    /// si legge anche spento). La prima volta legge il disco: mai sotto il lock
    /// del registro.
    fn project(&self, ws_id: &str) -> Result<Project, String>;
    /// Registra o sostituisce una proposta di modifica del Progetto, validata
    /// sullo stato corrente; ritorna il suo id. Rifiutata con il Progetto
    /// spento. Errori in inglese (li legge il modello). Mai sotto il lock del registro.
    fn submit_project_proposal(&self, ws_id: &str, request: ProposalRequest) -> Result<String, String>;
    /// Registra nel Progetto l'esito di un task concluso ed emette
    /// `project-update`. Rifiutata con il Progetto spento. BLOCCANTE (disco):
    /// mai sotto il lock del registro ne' sul main thread.
    fn record_task_outcome(&self, ws_id: &str, outcome: &TaskOutcome) -> Result<(), String>;
}

/// Timer di `Host::defer`: un solo thread con coda a priorita' al posto di un
/// thread per timer. Il job gira su un thread del pool bloccante (puo' fare
/// git e I/O) cosi' non ritarda gli altri timer.
mod timer {
    use crate::automation::lock;
    use std::cmp::Ordering;
    use std::collections::BinaryHeap;
    use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
    use std::time::{Duration, Instant};

    struct Entry {
        at: Instant,
        seq: u64,
        job: Box<dyn FnOnce() + Send>,
    }

    // BinaryHeap e' un max-heap: ordine invertito, scade prima il piu' vicino.
    impl Ord for Entry {
        fn cmp(&self, other: &Self) -> Ordering {
            (other.at, other.seq).cmp(&(self.at, self.seq))
        }
    }
    impl PartialOrd for Entry {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }
    impl PartialEq for Entry {
        fn eq(&self, other: &Self) -> bool {
            (self.at, self.seq) == (other.at, other.seq)
        }
    }
    impl Eq for Entry {}

    #[derive(Default)]
    struct Queue {
        heap: BinaryHeap<Entry>,
        seq: u64,
    }

    struct Timer {
        queue: Mutex<Queue>,
        wake: Condvar,
    }

    static TIMER: OnceLock<&'static Timer> = OnceLock::new();

    fn timer() -> &'static Timer {
        TIMER.get_or_init(|| {
            let t: &'static Timer =
                Box::leak(Box::new(Timer { queue: Mutex::new(Queue::default()), wake: Condvar::new() }));
            std::thread::Builder::new()
                .name("automation-timer".to_string())
                .spawn(move || t.run())
                .expect("thread timer automazione");
            t
        })
    }

    impl Timer {
        fn run(&self) {
            let mut q = lock(&self.queue);
            loop {
                let now = Instant::now();
                match q.heap.peek().map(|e| e.at) {
                    None => q = self.wake.wait(q).unwrap_or_else(PoisonError::into_inner),
                    Some(at) if at > now => {
                        q = self.wake.wait_timeout(q, at - now).unwrap_or_else(PoisonError::into_inner).0
                    }
                    Some(_) => {
                        let Some(entry) = q.heap.pop() else { continue };
                        drop(q);
                        tauri::async_runtime::spawn_blocking(entry.job);
                        q = lock(&self.queue);
                    }
                }
            }
        }
    }

    pub(super) fn schedule(delay: Duration, job: Box<dyn FnOnce() + Send>) {
        let t = timer();
        let mut q = lock(&t.queue);
        q.seq += 1;
        let seq = q.seq;
        q.heap.push(Entry { at: Instant::now() + delay, seq, job });
        drop(q);
        t.wake.notify_one();
    }
}

/// Esegue `job` dopo `delay` sul timer dell'automazione (un solo thread per
/// tutti): per chi, fuori dall'automazione, ha bisogno di una scrittura
/// differita e non vuole un thread suo.
pub(super) fn defer(delay: Duration, job: Box<dyn FnOnce() + Send>) {
    timer::schedule(delay, job);
}

#[derive(Clone)]
pub struct TauriHost(pub AppHandle);

impl Host for TauriHost {
    fn tab_workspace(&self, tab_id: &str) -> Option<Workspace> {
        let id = crate::pty::workspace_of_tab(&self.0, tab_id)?;
        self.0.state::<WorkspaceStore>().find(&id)
    }

    fn dir_exists(&self, ws: &Workspace, path: &str) -> bool {
        match ws.target() {
            Ok(Target::Wsl { distro }) => wsl_dir_exists(&distro, path).unwrap_or_else(|e| {
                // Il chiamante sa solo "c'e'/non c'e'": la causa va almeno nel log.
                eprintln!("dir check {path}: {e}");
                false
            }),
            Ok(Target::Windows) => std::path::Path::new(path).is_dir(),
            Err(_) => false,
        }
    }

    fn launch_command(
        &self,
        agent: &str,
        env_kind: TargetKind,
        req: &AutomationRequest,
    ) -> Result<AutomationStart, String> {
        let mut start = agents::automation_command(agent, env_kind, req)?;
        let headroom = crate::headroom::launch_env(agent, env_kind, crate::headroom::Patience::Wait);
        crate::headroom::merge_env(&mut start.launch.env, &headroom);
        start.warnings.extend(headroom.warning);
        Ok(start)
    }

    fn stage_env(&self, tab_id: &str, env: Vec<(String, String)>) {
        crate::pty::stage_env(&self.0, tab_id, env);
    }

    fn worker_permissions_file(&self, ws: &Workspace, agent: &str) -> Result<Option<String>, String> {
        let data_dir = auto::data_dir(&self.0)?;
        // fase 4a: chat. I worker leggono senza conferme (e non modificano mai)
        // gli allegati che l'utente manda nella loro chat. Il file delle regole
        // e' del workspace e si scrive prima che il tab del worker esista: la
        // cartella piu' stretta che contiene la sessione del worker e' quella
        // delle sessioni, mai lo staging ne' il resto dei dati dell'app.
        let readable = [crate::attachments::layout::sessions_root(&crate::attachments::app::root(&self.0)?)];
        agents::worker_permissions_file(agent, &data_dir, &ws.id, ws.kind, ws.worker.rules_for(agent), &readable)
    }

    fn emit_spawn(&self, ev: &SpawnEvent) {
        // Il frontend apre subito il terminale: prepara la chat prima dell'evento.
        crate::chat::stage_launch(&self.0, &ev.tab_id, &ev.agent_id);
        let _ = self.0.emit(SPAWN_EVENT, ev);
    }

    fn emit_close(&self, tab_id: &str) {
        // Se il tab non e' mai stato aperto, le sue variabili non servono piu'.
        crate::pty::discard_staged_env(&self.0, tab_id);
        crate::chat::discard_staged_launch(&self.0, tab_id);
        let _ = self.0.emit(CLOSE_EVENT, TabEvent { tab_id: tab_id.to_string() });
    }

    fn emit_update(&self, info: &AutomationTabInfo) {
        let _ = self.0.emit(UPDATE_EVENT, info);
    }

    fn defer(&self, delay: Duration, job: Box<dyn FnOnce() + Send>) {
        defer(delay, job);
    }

    fn write_to_tab(&self, tab_id: &str, data: &[u8]) -> Result<(), String> {
        crate::pty::write_to_tab(&self.0, tab_id, data)
    }

    fn pause(&self, delay: Duration) {
        std::thread::sleep(delay);
    }

    fn workspace(&self, id: &str) -> Option<Workspace> {
        self.0.state::<WorkspaceStore>().find(id)
    }

    fn git(&self, ws: &Workspace, dir: &str, args: &[&str]) -> Result<GitOut, String> {
        worktrees::run_git(ws, dir, args)
    }

    fn append_exclude(&self, ws: &Workspace, file: &str, line: &str) -> Result<(), String> {
        worktrees::append_exclude_line(ws, file, line)
    }

    fn list_repos(&self, ws: &Workspace) -> Result<Vec<String>, String> {
        worktrees::detect_repos(ws)
    }

    fn path_exists(&self, ws: &Workspace, path: &str) -> bool {
        hooks::path_exists_real(ws, path)
    }

    fn copy_path(&self, ws: &Workspace, src: &str, dst: &str) -> Result<(), String> {
        hooks::copy_path_real(ws, src, dst)
    }

    fn run_hook(
        &self,
        ws: &Workspace,
        dir: &str,
        command: &str,
        env: &[(String, String)],
        timeout: Duration,
        cancel: Option<&CancelFlag>,
    ) -> Result<GitOut, String> {
        hooks::run_hook_real(ws, dir, command, env, timeout, cancel)
    }

    fn read_text_file(&self, ws: &Workspace, path: &str, max_bytes: u64) -> Result<Option<String>, String> {
        hooks::read_text_file_real(ws, path, max_bytes)
    }

    fn remove_file(&self, ws: &Workspace, path: &str) -> Result<(), String> {
        hooks::remove_file_real(ws, path)
    }

    fn save_board(&self, board: &Board) -> Result<(), String> {
        board_files::save(&worktrees::boards_dir(&self.0)?, board)
    }

    fn delete_board(&self, ws_id: &str) {
        match worktrees::boards_dir(&self.0) {
            Ok(dir) => board_files::delete(&dir, ws_id),
            Err(e) => log::error!("board {ws_id}: cartella dati non disponibile: {e}"),
        }
    }

    fn archive_tasks(&self, ws_id: &str, tasks: &[Task]) -> Result<(), String> {
        board_files::append_archive(&worktrees::boards_dir(&self.0)?, ws_id, tasks)
    }

    fn emit_board(&self, view: &BoardView) {
        let _ = self.0.emit(BOARD_EVENT, view);
        observer::notify(&self.0, |observer| observer.board_changed(view));
    }

    fn emit_e2e(&self, ev: &e2e::E2eEvent) {
        let _ = self.0.emit(E2E_EVENT, ev);
    }

    fn emit_notice(&self, notice: &Notice) {
        let _ = self.0.emit(NOTICE_EVENT, notice);
    }

    fn workspaces(&self) -> Vec<Workspace> {
        self.0.state::<WorkspaceStore>().all()
    }

    fn local_minute(&self, now: i64) -> u16 {
        use chrono::{Local, TimeZone, Timelike};
        Local.timestamp_millis_opt(now).single().map(|t| (t.hour() * 60 + t.minute()) as u16).unwrap_or(0)
    }

    fn emit_schedule(&self, state: &ScheduleState) {
        let _ = self.0.emit(SCHEDULE_EVENT, state);
    }

    fn save_schedule(&self, s: &Schedule) -> Result<(), String> {
        crate::schedule::save_schedule(&auto::data_dir(&self.0)?, s)
    }

    fn set_keep_awake(&self, on: bool) {
        crate::awake::set(on);
    }

    fn skills_store_dir(&self) -> Result<std::path::PathBuf, String> {
        auto::data_dir(&self.0).map(|dir| crate::user_skills::store_dir(&dir))
    }

    fn skill_targets(&self) -> Vec<SkillTarget> {
        match auto::data_dir(&self.0) {
            Ok(dir) => targets::all(&dir),
            Err(e) => {
                eprintln!("user skills: {e}");
                targets::windows_only()
            }
        }
    }

    fn apply_settings(&self, ws_id: &str, patch: &SettingsPatch) -> Result<Workspace, String> {
        crate::workspaces::apply_settings_patch(&self.0, ws_id, patch)
    }

    fn shared_launch_ids(&self) -> Vec<String> {
        crate::workspaces::shared_launch_ids(crate::bots::enabled_launch_ids(&self.0))
    }

    fn agent_bots(&self) -> Vec<AgentBot> {
        crate::bots::agent_bots(&self.0)
    }

    fn project(&self, ws_id: &str) -> Result<Project, String> {
        crate::project::commands::load(&self.0, ws_id)
    }

    fn submit_project_proposal(&self, ws_id: &str, request: ProposalRequest) -> Result<String, String> {
        let reason = request.reason.clone();
        let id = crate::project::commands::submit_proposal(&self.0, ws_id, request).map_err(|e| e.message_en())?;
        observer::notify(&self.0, |observer| observer.project_proposed(ws_id, &reason));
        Ok(id)
    }

    fn record_task_outcome(&self, ws_id: &str, outcome: &TaskOutcome) -> Result<(), String> {
        crate::project::commands::record_task_outcome(&self.0, ws_id, outcome).map_err(|e| e.message_it())
    }

    fn agent_readiness(&self, ws: &Workspace, agent: &str) -> Option<Readiness> {
        agent_probe::cached_readiness(&self.0, ws, agent)
    }

    fn probe_agent(&self, ws: &Workspace, agent: &str) -> Readiness {
        agent_probe::fresh_readiness(&self.0, ws, agent)
    }
}
