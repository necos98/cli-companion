//! Le chiamate del modello e le conferme dell'utente. Il modello arriva solo a `call`, che
//! al piu' apre una richiesta; eseguirla passa da `confirm`, che chiama solo l'interfaccia.
//! Le richieste che apre l'app da sola sono in `announce`.

use super::decisions::{describe, perform, Decision, Description, Refusal};
use super::events::{AssistantActionState, AssistantRequestState};
use super::lock;
use super::requests::{Pending, Taken, REQUEST_TTL_MS};
use super::service::AssistantService;
use super::state::State;
use super::tools::{label, run, Outcome};
use crate::agents::AssistantToolCall;
use crate::automation::{AssistantDesk, AssistantTool};
use serde_json::{json, Value};
use std::time::Duration;

/// Strumenti per risposta: oltre, il modello sta girando a vuoto.
pub(super) const CALLS_MAX: usize = 25;
const STOPPED: &str = "the user stopped this answer";
const EXPIRED: &str = "expired, not done";
const NO_LONGER_VALID: &str = "La richiesta non è più valida.";
pub(super) const TOO_MANY: &str = "Ci sono già troppe richieste da confermare.";
const REPLACED: &str = "Annullata: vale la nuova scelta.";
const CHANGED: &str = "Nel frattempo qualcosa è cambiato e la richiesta non vale più. Chiedilo di nuovo.";

impl AssistantDesk for AssistantService {
    fn call(&self, session: &str, tool: AssistantTool, params: &Value) -> Result<Value, String> {
        let (turn, action) = self.admit(session, tool)?;
        let outcome = run(&*self.app, tool, params).and_then(|outcome| match outcome {
            Outcome::Ask(decision) => self.propose(turn, decision),
            Outcome::Done { result, about } => Ok(Answer { result, state: AssistantActionState::Done, about }),
            Outcome::NotDone { result, told } => Ok(Answer::failed(result, told)),
        });
        match outcome {
            Ok(Answer { result, state, about }) => {
                self.journal.end_action(&action, state, about);
                Ok(result)
            }
            Err(error) => {
                self.journal.end_action(&action, AssistantActionState::Failed, None);
                Err(error)
            }
        }
    }
}

/// Cosa torna al modello e cosa legge l'utente.
struct Answer {
    result: Value,
    state: AssistantActionState,
    about: Option<String>,
}

/// Com'e' finita una richiesta confermata.
struct Executed {
    state: AssistantRequestState,
    /// Per l'utente.
    told: String,
    /// Per il modello, con la prossima domanda.
    outcome: String,
}

impl Answer {
    fn failed(result: Value, told: String) -> Self {
        Self { result, state: AssistantActionState::Failed, about: Some(told) }
    }

    fn refused(reason: &str, told: &str) -> Self {
        Self::failed(json!({ "status": "failed", "reason": reason }), told.to_string())
    }
}

impl AssistantService {
    /// Esegue uno strumento chiamato dal protocollo dell'agente invece che dal server MCP: gli
    /// stessi controlli, e lo stesso testo di ritorno.
    pub(super) fn serve(&self, generation: u64, call: &AssistantToolCall) {
        let caller = lock(&self.state)
            .session_of(generation)
            .and_then(|session| session.credential.as_ref().map(|credential| credential.session().to_string()));
        let Some(caller) = caller else { return };
        let outcome = self.call_by_name(&caller, call);
        let answer = outcome.as_deref().map_err(String::as_str);
        let state = &mut *lock(&self.state);
        // Nel frattempo la sessione puo' essere stata chiusa.
        let Some(session) = state.session_of(generation) else { return };
        if let Some(line) = session.dialogue.as_mut().and_then(|dialogue| dialogue.tool_answer(&call.id, answer)) {
            session.send(line);
        }
    }

    fn call_by_name(&self, caller: &str, call: &AssistantToolCall) -> Result<String, String> {
        let tool = AssistantTool::ALL.into_iter().find(|tool| tool.name() == call.name);
        let tool = tool.ok_or_else(|| format!("unknown tool: {}", call.name))?;
        let params = match &call.arguments {
            Value::Null => json!({}),
            params @ Value::Object(_) => params.clone(),
            _ => return Err("arguments must be an object".to_string()),
        };
        let result = self.call(caller, tool, &params)?;
        serde_json::to_string_pretty(&result).map_err(|e| format!("unreadable result: {e}"))
    }

    /// Solo la sessione in uso, coi suoi strumenti verificati, mentre risponde.
    fn admit(&self, caller: &str, tool: AssistantTool) -> Result<(u64, String), String> {
        let state = &mut *lock(&self.state);
        let known = state.session.as_ref().is_some_and(|session| {
            session.verified && session.credential.as_ref().is_some_and(|credential| credential.session() == caller)
        });
        if !known {
            return Err("this session cannot use the assistant's tools".to_string());
        }
        let Some(turn) = state.turn.as_mut().filter(|turn| turn.sent && !turn.stopping) else {
            return Err(STOPPED.to_string());
        };
        if turn.calls >= CALLS_MAX {
            return Err("too many tool calls for one answer: tell the user what you know".to_string());
        }
        turn.calls += 1;
        Ok((turn.id, self.journal.start_action(label(tool))))
    }

    /// Mette la decisione davanti all'utente.
    fn propose(&self, turn: u64, decision: Decision) -> Result<Answer, String> {
        let description = match describe(&*self.app, &decision) {
            Ok(description) => description,
            Err(Refusal { told, reason }) => return Ok(Answer::refused(&reason, &told)),
        };
        let recipient = description.request.recipient.clone();
        let state = &mut *lock(&self.state);
        if !state.is_answering(turn) {
            return Err(STOPPED.to_string());
        }
        let now = self.app.now();
        if !state.requests.already_open(&decision, &description.seen, now) {
            if let Some(replaced) = state.requests.take_replaced(&decision, now) {
                let told = Some(REPLACED.to_string());
                self.settle(state, &replaced.id, AssistantRequestState::Cancelled, told, "replaced by a newer choice");
            }
            if state.requests.is_full(now) {
                return Ok(Answer::refused(
                    "too many requests already wait for the user, who has to decide those first",
                    TOO_MANY,
                ));
            }
            self.open_request(state, decision, description, false);
        }
        let next = "Not done yet. The app presents it to the user, who confirms or cancels.";
        let result = json!({ "status": "awaiting_confirmation", "recipient": recipient, "next": next });
        Ok(Answer { result, state: AssistantActionState::Done, about: Some(recipient) })
    }

    /// Apre la richiesta: da qui in poi si puo' confermare, e il suo tempo corre.
    pub(super) fn open_request(
        &self,
        state: &mut State,
        decision: Decision,
        description: Description,
        announced: bool,
    ) {
        let Description { request, seen } = description;
        let expires_at = self.app.now() + REQUEST_TTL_MS;
        let id = self.journal.ask(request, expires_at, announced);
        state.requests.add(Pending { id: id.clone(), decision, seen, expires_at, announced });
        self.later(Duration::from_millis(REQUEST_TTL_MS.unsigned_abs()), move |service| service.expire(&id));
    }

    /// L'utente ha premuto "Conferma". Bloccante: torna quando l'azione e' finita.
    pub fn confirm(&self, id: &str) -> Result<(), String> {
        let pending = {
            let state = &mut *lock(&self.state);
            match state.requests.take(id, self.app.now()) {
                Taken::Valid(pending) => {
                    self.journal.settle_request(id, AssistantRequestState::Running, None);
                    pending
                }
                Taken::Expired => {
                    self.settle(state, id, AssistantRequestState::Expired, None, EXPIRED);
                    return Ok(());
                }
                Taken::Unknown => return Err(NO_LONGER_VALID.to_string()),
            }
        };
        let Executed { state, told, outcome } = self.execute(&pending);
        self.settle(&mut lock(&self.state), id, state, Some(told), &outcome);
        Ok(())
    }

    /// Rilegge la situazione ed esegue solo se e' quella che l'utente ha letto.
    fn execute(&self, pending: &Pending) -> Executed {
        let outdated = |told: String, why: &str| Executed {
            state: AssistantRequestState::Outdated,
            told,
            outcome: format!("not done: {why}"),
        };
        match describe(&*self.app, &pending.decision) {
            Ok(now) if now.seen == pending.seen => {}
            Ok(_) => return outdated(CHANGED.to_string(), "the situation changed in the meantime"),
            Err(refusal) => return outdated(refusal.told, &refusal.reason),
        }
        match perform(&*self.app, &pending.decision) {
            Ok(told) => Executed {
                state: AssistantRequestState::Done,
                told: told.to_string(),
                outcome: "confirmed by the user and done".to_string(),
            },
            Err(Refusal { told, reason }) => Executed {
                state: AssistantRequestState::Failed,
                told,
                outcome: format!("confirmed by the user, but it failed: {reason}"),
            },
        }
    }

    /// L'utente ha premuto "Annulla".
    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let state = &mut *lock(&self.state);
        if state.requests.take(id, self.app.now()) == Taken::Unknown {
            return Err(NO_LONGER_VALID.to_string());
        }
        self.settle(state, id, AssistantRequestState::Cancelled, None, "cancelled by the user, not done");
        Ok(())
    }

    fn expire(&self, id: &str) {
        let state = &mut *lock(&self.state);
        if state.requests.take(id, self.app.now()) != Taken::Unknown {
            self.settle(state, id, AssistantRequestState::Expired, None, EXPIRED);
        }
    }

    /// Segna l'esito, e lo ricorda al modello per la prossima domanda.
    pub(super) fn settle(
        &self,
        state: &mut State,
        id: &str,
        settled: AssistantRequestState,
        told: Option<String>,
        outcome: &str,
    ) {
        if let Some(request) = self.journal.settle_request(id, settled, told) {
            state.note(format!("{} ({}): {outcome}", request.title, request.recipient));
        }
    }
}
