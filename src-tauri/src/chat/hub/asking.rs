//! Le domande dell'agente all'utente: trattenute da un hook come card finche' la chat
//! e' in vista, o della sessione stessa se e' lei a sapere come rispondere.

use super::{lock, run, ChatHub};
use crate::chat::model::{ChatCommand, ChatEvent, ChatItem};
use crate::chat::question::{question_card_id, QuestionReply, QuestionRequest, QuestionState};
use crate::chat::question_rules::{check_request, validate_reply};
use std::time::Duration;

const NOT_WAITING: &str = "La domanda non è più in attesa: ha già avuto una risposta o è passata al terminale";

fn question_card(id: &str, request: &QuestionRequest, state: QuestionState) -> ChatEvent {
    ChatEvent::Upsert { item: ChatItem::Question { id: id.to_string(), request: request.clone(), state } }
}

impl ChatHub {
    /// Una domanda di un hook del tab. Se la chat del tab e' aperta per lo stesso
    /// agente, sa rispondere ed e' in vista, la mostra come card e aspetta la risposta
    /// (al massimo `timeout`). Altrimenti risponde subito. `None` = nessuna risposta:
    /// l'agente chiede nel suo terminale. `abandoned()` = l'hook non aspetta piu'.
    /// Blocca: da chiamare fuori dal main thread, senza lock dell'hub in mano.
    pub fn ask_question(
        &self,
        tab_id: &str,
        agent_id: &str,
        request: &QuestionRequest,
        timeout: Duration,
        abandoned: &dyn Fn() -> bool,
    ) -> Option<QuestionReply> {
        if !check_request(request) {
            return None;
        }
        let tab = self.live_tab(tab_id).ok().filter(|tab| tab.agent_id == agent_id && tab.features.question_reply)?;
        let call = request.call.as_deref();
        let Some(pending) = self.held.enqueue_question(tab_id, call) else {
            // Nessuno vede la chat: chi ci torna trova la domanda e dove si risponde.
            if let Some(id) = call.map(question_card_id).filter(|id| !self.held.holds_question(tab_id, id)) {
                tab.live.dispatch(question_card(&id, request, QuestionState::InTerminal));
            }
            return None;
        };
        let id = pending.id.clone();
        tab.live.dispatch(question_card(&id, request, QuestionState::Open));
        let reply = self.held.wait(pending, timeout, &|| abandoned() || !self.is_current(tab_id, &tab));
        let state = match &reply {
            Some(reply) => QuestionState::answered(request, reply),
            None if abandoned() => QuestionState::Expired,
            None => QuestionState::InTerminal,
        };
        tab.live.dispatch(question_card(&id, request, state));
        self.held.question_closed(&id);
        reply
    }

    /// Risponde a una domanda ancora aperta, con una risposta che ammette.
    pub fn reply_question(&self, tab_id: &str, id: &str, reply: QuestionReply) -> Result<(), String> {
        let tab = self.live_tab(tab_id)?;
        if !tab.features.question_reply {
            return Err("L'agente non permette di rispondere alle domande dalla chat".to_string());
        }
        // Prima di chi e' la domanda, poi se e' aperta: un hook chiude la sua card prima di
        // lasciarla, quindi una che finisce nel mezzo non passa per una della sessione.
        let of_a_hook = self.held.holds_question(tab_id, id);
        let request = lock(&tab.live.state).open_question(id).cloned().ok_or(NOT_WAITING)?;
        let reply = validate_reply(&request, reply)?;
        if !of_a_hook {
            return run(&tab, ChatCommand::ReplyQuestion { id: id.to_string(), reply }, "risposta alla domanda");
        }
        let answered = QuestionState::answered(&request, &reply);
        if !self.held.answer(tab_id, id, reply) {
            return Err(NOT_WAITING.to_string());
        }
        // La card si chiude qui, non quando l'hook si sveglia: un secondo clic la trova risposta.
        tab.live.dispatch(question_card(id, &request, answered));
        Ok(())
    }

    /// L'utente preferisce rispondere nel terminale. Una domanda trattenuta da un hook si
    /// rilascia e l'agente mostra il suo dialogo; una della sessione e' gia' anche nel
    /// terminale, e resta aperta da entrambe le parti.
    pub fn question_to_terminal(&self, tab_id: &str, id: &str) -> Result<(), String> {
        if self.held.release(tab_id, id) {
            return Ok(());
        }
        let tab = self.live_tab(tab_id)?;
        let of_the_session = !self.held.holds_question(tab_id, id);
        if of_the_session && lock(&tab.live.state).open_question(id).is_some() {
            return Ok(());
        }
        Err(NOT_WAITING.to_string())
    }
}
