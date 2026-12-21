//! Lo stato dell'assistente: la sessione, la risposta in corso, le richieste aperte.

use super::events::AssistantOrigin;
use super::names::Heard;
use super::port::{Agent, AssistantProcess};
use super::requests::Requests;
use crate::agents::AssistantDialogue;
use crate::automation::SessionCredential;
use std::sync::Arc;

/// Esiti delle richieste ricordati fino alla prossima domanda.
const NOTES_MAX: usize = 20;

#[derive(Default)]
pub struct State {
    /// L'app si sta chiudendo: non parte piu' nulla.
    pub closed: bool,
    /// Cambia a ogni sessione: cio' che arriva da una precedente si ignora.
    pub generation: u64,
    pub session: Option<Session>,
    pub turn: Option<Turn>,
    last_turn: u64,
    /// Cresce a ogni uso: un'attesa di inattivita' vale solo se non e' cambiato.
    pub uses: u64,
    /// La domanda rimasta senza risposta per un problema, da rifare con "Riprova".
    pub unanswered: Option<Question>,
    pub requests: Requests,
    /// Com'e' finita ogni richiesta dopo l'ultima domanda, per il modello.
    notes: Vec<String>,
}

pub struct Session {
    pub agent: Agent,
    /// `None` finche' il processo sta partendo.
    pub process: Option<Arc<dyn AssistantProcess>>,
    /// Arriva col processo.
    pub dialogue: Option<Box<dyn AssistantDialogue>>,
    /// Vale finche' vive la sessione: al drop viene revocata.
    pub credential: Option<SessionCredential>,
    pub ready: bool,
    /// Gli strumenti veri sono tutti e soli quelli dell'assistente.
    pub verified: bool,
    /// Non ha ancora ricevuto una domanda: non sa nulla della conversazione.
    pub fresh: bool,
}

impl Session {
    pub fn send(&self, line: String) {
        if let Some(process) = &self.process {
            process.send(line);
        }
    }

    /// Bloccante: mai col lock dello stato in mano.
    pub fn close(self) {
        let farewell = self.dialogue.map(|mut dialogue| dialogue.farewell()).unwrap_or_default();
        // Prima la credenziale: un processo duro a morire non puo' piu' fare nulla.
        drop(self.credential);
        if let Some(process) = self.process {
            process.dismiss(farewell);
        }
    }

    /// Come `close`, ma subito: la sessione puo' fare cio' che non deve.
    pub fn kill(self) {
        drop(self.credential);
        if let Some(process) = self.process {
            process.kill();
        }
    }
}

/// Una domanda, con cio' che il modello deve sapere oltre al testo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    pub origin: AssistantOrigin,
    /// I nomi di workspace a cui somigliano le parole sentite.
    pub heard: Vec<Heard>,
    /// Lo stesso, fra i workspace archiviati.
    pub heard_archived: Vec<Heard>,
}

/// Una domanda e la sua risposta.
pub struct Turn {
    pub id: u64,
    pub question: Question,
    pub sent: bool,
    /// L'elemento della conversazione che sta crescendo.
    pub answer: Option<String>,
    /// L'utente ha interrotto: cio' che arriva ancora non conta.
    pub stopping: bool,
    /// Strumenti usati.
    pub calls: usize,
}

impl State {
    /// Apre una sessione: il processo arriva dopo.
    pub fn open_session(&mut self, agent: Agent) -> u64 {
        self.generation += 1;
        self.session = Some(Session {
            agent,
            process: None,
            dialogue: None,
            credential: None,
            ready: false,
            verified: false,
            fresh: true,
        });
        self.generation
    }

    /// Toglie la sessione: chi la riceve la termina fuori dal lock.
    pub fn take_session(&mut self) -> Option<Session> {
        self.generation += 1;
        self.session.take()
    }

    /// La sessione `generation`, se e' ancora quella in uso.
    pub fn session_of(&mut self, generation: u64) -> Option<&mut Session> {
        if self.generation == generation {
            self.session.as_mut()
        } else {
            None
        }
    }

    pub fn open_turn(&mut self, question: Question) -> u64 {
        self.last_turn += 1;
        self.uses += 1;
        self.unanswered = None;
        let id = self.last_turn;
        self.turn = Some(Turn { id, question, sent: false, answer: None, stopping: false, calls: 0 });
        id
    }

    /// La risposta `id` e' ancora in corso e nessuno l'ha interrotta.
    pub fn is_answering(&self, id: u64) -> bool {
        self.turn.as_ref().is_some_and(|turn| turn.id == id && !turn.stopping)
    }

    pub fn note(&mut self, note: String) {
        if self.notes.len() < NOTES_MAX {
            self.notes.push(note);
        }
    }

    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// Dimentica la conversazione; la sessione la toglie `take_session`.
    pub fn forget(&mut self) {
        self.turn = None;
        self.unanswered = None;
        self.requests.clear();
        self.notes.clear();
    }
}
