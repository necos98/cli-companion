//! La vita della sessione: parte al primo uso, e finisce per inattivita', per un problema
//! o con l'app. Una sola alla volta: `generation` dice a quale appartiene cio' che arriva.

use super::events::{AssistantPhase, AssistantProblem};
use super::port::{Agent, AssistantProcess, Installation, ProcessSink};
use super::service::{AssistantService, Start};
use super::state::Session;
use super::{lock, problems, prompt};
use crate::agents::{AssistantDialogue, AssistantSetup, AssistantSignal, AssistantTrouble};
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

/// Un processo appena partito e come parlarci.
struct Spawned {
    process: Arc<dyn AssistantProcess>,
    dialogue: Box<dyn AssistantDialogue>,
    credential: SessionCredential,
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
        let Spawned { process, mut dialogue, credential } = match self.spawn(&agent) {
            Ok(spawned) => spawned,
            Err(error) => return self.lost(generation, &error),
        };
        let opening = dialogue.opening();
        let wanted = match lock(&self.state).session_of(generation) {
            Some(session) => {
                session.process = Some(process.clone());
                session.dialogue = Some(dialogue);
                session.credential = Some(credential);
                true
            }
            None => false,
        };
        if !wanted {
            // Nel frattempo e' stata chiusa.
            return process.kill();
        }
        for line in opening {
            process.send(line);
        }
        process.listen(Arc::new(Sink { service: self.me.clone(), generation }));
        self.later(START_LIMIT, move |service| service.not_ready(generation));
    }

    fn spawn(&self, agent: &Agent) -> Result<Spawned, String> {
        let files_dir = self.app.files_dir()?;
        let work_dir = files_dir.join(WORK_DIR);
        std::fs::create_dir_all(&work_dir).map_err(|e| format!("cartella di lavoro non creata: {e}"))?;
        let instructions = prompt::INSTRUCTIONS.to_string();
        let (exe, tools) = (self.app.exe()?, self.tools.clone());
        let setup = AssistantSetup { exe, tools, instructions, files_dir, work_dir };
        let mut command = agent.runtime.prepare(&setup)?;
        let credential = self.app.credential()?;
        command.current_dir(&setup.work_dir);
        apply_env(&mut command, &credential);
        Ok(Spawned { process: self.app.spawn(command)?, dialogue: agent.runtime.dialogue(&setup), credential })
    }

    fn hear(&self, generation: u64, line: &str) {
        let (agent, signals) = {
            let state = &mut *lock(&self.state);
            let Some(session) = state.session_of(generation) else { return };
            let Some(dialogue) = &mut session.dialogue else { return };
            (session.agent, dialogue.read(line))
        };
        for signal in signals {
            match signal {
                AssistantSignal::Trouble(trouble) => {
                    let (problem, text) = problems::of(&trouble, agent.name);
                    let session = self.give_up_session(generation, problem, text);
                    return match session {
                        Some(session) if trouble == AssistantTrouble::UnexpectedTools => session.kill(),
                        Some(session) => session.close(),
                        None => {}
                    };
                }
                // Su un altro thread: uno strumento puo' aspettare l'interfaccia, e intanto le
                // righe del processo (un'interruzione) vanno lette.
                AssistantSignal::ToolCalled(call) => {
                    self.later(Duration::ZERO, move |service| service.serve(generation, &call));
                }
                signal => self.on_signal(generation, signal),
            }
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
        let problem = match (!ready).then(|| self.app.installation(&agent)) {
            Some(Installation::Missing) => AssistantProblem::NotInstalled,
            Some(Installation::Outdated) => AssistantProblem::Outdated,
            Some(Installation::Suitable) | None => AssistantProblem::Stopped,
        };
        self.fail(generation, problem, problems::explain(problem, agent.name));
    }

    /// Chiude la sessione `generation` per un problema, e lo dice.
    fn fail(&self, generation: u64, problem: AssistantProblem, text: String) {
        if let Some(session) = self.give_up_session(generation, problem, text) {
            session.close();
        }
    }

    /// Dice il problema e toglie la sessione `generation`: chi la riceve la termina.
    fn give_up_session(&self, generation: u64, problem: AssistantProblem, text: String) -> Option<Session> {
        let state = &mut *lock(&self.state);
        state.session_of(generation)?;
        self.give_up(state, problem, text);
        state.take_session()
    }

    /// L'agente non e' piu' quello della sessione: la prossima domanda ne apre una col nuovo.
    pub(super) fn retire_other_agent(&self) {
        let Some(agent) = self.app.agent() else { return };
        let other = {
            let state = lock(&self.state);
            state.session.as_ref().is_some_and(|session| session.agent.id != agent.id).then_some(state.generation)
        };
        if let Some(generation) = other {
            self.close_session(generation);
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
            session.close();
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
            session.close();
        }
    }
}
