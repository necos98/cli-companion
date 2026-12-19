//! La vita della sessione: parte al primo uso, e finisce per inattivita', per un problema
//! o con l'app. Una sola alla volta: `generation` dice a quale appartiene cio' che arriva.

use super::events::{AssistantPhase, AssistantProblem};
use super::port::{Agent, AssistantProcess, ProcessSink};
use super::service::{AssistantService, Start};
use super::{lock, problems, prompt};
use crate::agents::{AssistantSetup, AssistantSignal};
use crate::automation::SessionCredential;
use crate::ipc::{listening_port, PORT_ENV, SESSION_ENV, TOKEN_ENV};
use std::process::Command;
use std::sync::{Arc, Weak};
use std::time::Duration;

/// Quanto puo' impiegare la sessione a essere pronta.
const START_LIMIT: Duration = Duration::from_secs(30);
/// La cartella vuota in cui vive la sessione, dentro quella dell'assistente.
const WORK_DIR: &str = "empty";

struct Sink {
    service: Weak<AssistantService>,
    generation: u64,
}

impl ProcessSink for Sink {
    fn line(&self, line: &str) {
        if let Some(service) = self.service.upgrade() {
            service.hear(self.generation, line);
        }
    }

    fn ended(&self, stderr: &str) {
        if let Some(service) = self.service.upgrade() {
            service.lost(self.generation, stderr);
        }
    }
}

/// Il token sta solo nell'ambiente del processo, mai in un file o sulla riga di comando.
fn apply_env(command: &mut Command, credential: &SessionCredential) {
    command.env(SESSION_ENV, credential.session()).env(TOKEN_ENV, credential.secret());
    match listening_port() {
        Some(port) => command.env(PORT_ENV, port.to_string()),
        // Senza listener non si eredita la porta di un'altra istanza.
        None => command.env_remove(PORT_ENV),
    };
}

impl AssistantService {
    /// Avvia il processo di una sessione gia' decisa. Bloccante.
    pub(super) fn launch(&self, start: Start) {
        let Start { generation, agent } = start;
        let (process, credential) = match self.spawn(&agent) {
            Ok(spawned) => spawned,
            Err(error) => return self.lost(generation, &error),
        };
        let wanted = match lock(&self.state).session_of(generation) {
            Some(session) => {
                session.process = Some(process.clone());
                session.credential = Some(credential);
                true
            }
            None => false,
        };
        if !wanted {
            // Nel frattempo e' stata chiusa.
            return process.kill();
        }
        for line in agent.runtime.opening() {
            process.send(line);
        }
        process.listen(Arc::new(Sink { service: self.me.clone(), generation }));
        self.later(START_LIMIT, move |service| service.not_ready(generation));
    }

    fn spawn(&self, agent: &Agent) -> Result<(Arc<dyn AssistantProcess>, SessionCredential), String> {
        let files_dir = self.app.files_dir()?;
        let work_dir = files_dir.join(WORK_DIR);
        std::fs::create_dir_all(&work_dir).map_err(|e| format!("cartella di lavoro non creata: {e}"))?;
        let instructions = prompt::INSTRUCTIONS.to_string();
        let setup = AssistantSetup { exe: self.app.exe()?, tools: self.tools.clone(), instructions, files_dir };
        let mut command = agent.runtime.prepare(&setup)?;
        let credential = self.app.credential()?;
        command.current_dir(work_dir);
        apply_env(&mut command, &credential);
        Ok((self.app.spawn(command)?, credential))
    }

    fn hear(&self, generation: u64, line: &str) {
        let Some(agent) = lock(&self.state).session_of(generation).map(|session| session.agent) else { return };
        for signal in agent.runtime.read(line, &self.tools) {
            if let AssistantSignal::Trouble(trouble) = &signal {
                let (problem, text) = problems::of(trouble, agent.name);
                return self.fail(generation, problem, text);
            }
            self.on_signal(generation, signal);
        }
    }

    fn not_ready(&self, generation: u64) {
        let late = lock(&self.state).session_of(generation).is_some_and(|session| !session.ready);
        if late {
            log::warn!("assistente: la sessione non e' partita in tempo");
            self.stop(generation);
        }
    }

    pub(super) fn stop(&self, generation: u64) {
        let problem = AssistantProblem::Stopped;
        self.fail(generation, problem, problems::explain(problem, ""));
    }

    /// Il processo e' finito, o non e' partito.
    fn lost(&self, generation: u64, why: &str) {
        let (agent, ready, unused) = {
            let state = &mut *lock(&self.state);
            let unused = state.turn.is_none();
            let Some(session) = state.session_of(generation) else { return };
            (session.agent, session.ready, unused)
        };
        if ready && unused {
            // Nessuno aspettava: la prossima domanda ne apre un'altra.
            log::warn!("assistente: la sessione inattiva e' finita da sola");
            return self.close_session(generation);
        }
        if !ready {
            // Prima della prima domanda non puo' contenere nulla della conversazione.
            log::warn!("assistente: sessione non partita: {}", why.trim());
        }
        let missing = !ready && !self.app.is_installed(&agent);
        let problem = if missing { AssistantProblem::NotInstalled } else { AssistantProblem::Stopped };
        self.fail(generation, problem, problems::explain(problem, agent.name));
    }

    /// Chiude la sessione `generation` per un problema, e lo dice.
    fn fail(&self, generation: u64, problem: AssistantProblem, text: String) {
        let session = {
            let state = &mut *lock(&self.state);
            if state.session_of(generation).is_none() {
                return;
            }
            self.give_up(state, problem, text);
            state.take_session()
        };
        if let Some(session) = session {
            session.kill();
        }
    }

    pub(super) fn close_if_unused(&self, uses: u64) {
        let generation = {
            let state = lock(&self.state);
            (state.uses == uses).then_some(state.generation)
        };
        if let Some(generation) = generation {
            self.close_session(generation);
        }
    }

    /// Termina la sessione senza toccare la conversazione, se nessuno aspetta una risposta.
    fn close_session(&self, generation: u64) {
        let session = {
            let state = &mut *lock(&self.state);
            if state.turn.is_some() || state.session_of(generation).is_none() {
                return;
            }
            self.journal.phase(AssistantPhase::Idle);
            state.take_session()
        };
        if let Some(session) = session {
            session.kill();
        }
    }

    /// L'app si chiude: termina la sessione e non ne apre altre.
    pub fn close(&self) {
        let session = {
            let state = &mut *lock(&self.state);
            state.closed = true;
            state.take_session()
        };
        if let Some(session) = session {
            session.kill();
        }
    }
}
