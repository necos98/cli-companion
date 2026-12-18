//! Le chiamate all'API del server di un tab (`/api/...`). Ogni chiamata e' una
//! richiesta (`http`) con i suoi percorsi e corpi; gli esiti sono `Result` con
//! messaggi per l'utente. Gli id che finiscono in un percorso si controllano
//! prima (`is_safe_id`).

use super::http::{open_stream, request, Endpoint, EventStream, HttpError, Response};
use super::wire::{is_safe_id, str_of};
use crate::chat::PermissionDecision;
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Percorso del flusso di eventi del server.
const EVENTS_PATH: &str = "/api/event";

/// Le forme del corpo di `prompt` da provare, nell'ordine: l'API e'
/// sperimentale e la forma che accetta puo' cambiare. Si passa alla successiva
/// solo se il server rifiuta il corpo (400/422); quella che ha funzionato si ricorda.
const PROMPT_SHAPES: usize = 3;

fn prompt_body(shape: usize, text: &str) -> Value {
    match shape {
        0 => json!({ "text": text }),
        1 => json!({ "prompt": { "text": text } }),
        _ => json!({ "parts": [{ "type": "text", "text": text }] }),
    }
}

/// Le chiamate al server di un tab.
#[derive(Clone)]
pub(super) struct Api {
    endpoint: Endpoint,
    /// La forma del corpo di `prompt` che il server ha accettato.
    prompt_shape: Arc<AtomicUsize>,
}

fn failed(what: &str, error: &HttpError) -> String {
    format!("{what}: {error}")
}

fn rejected(what: &str, response: &Response) -> String {
    format!("{what}: il server ha risposto {}", response.status)
}

fn is_success(response: &Response) -> bool {
    (200..300).contains(&response.status)
}

/// Perche' una risposta a un modulo non e' andata.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum FormError {
    /// Qualcuno ha gia' risposto, o il modulo non c'e' piu'.
    Settled,
    /// Questo server non ha la rotta: si risponde dal terminale.
    Unsupported,
    Failed(String),
}

/// La risposta dice che il server non conosce la rotta? Un suo errore ha invece un nome (`_tag`).
fn is_missing_route(response: &Response) -> bool {
    match response.status {
        405 | 501 => true,
        404 => error_name(response).is_none(),
        _ => false,
    }
}

fn error_name(response: &Response) -> Option<String> {
    str_of(&serde_json::from_slice(&response.body).ok()?, &["_tag", "name"])
}

/// Il corpo come JSON. Un corpo che non lo e' e' un errore, non un valore vuoto:
/// dare per vuota una storia illeggibile la azzererebbe nella chat.
fn json_of(what: &str, response: &Response) -> Result<Value, String> {
    serde_json::from_slice(&response.body).map_err(|_| format!("{what}: risposta del server non valida"))
}

impl Api {
    pub fn new(endpoint: Endpoint) -> Self {
        Self { endpoint, prompt_shape: Arc::new(AtomicUsize::new(0)) }
    }

    pub fn url(&self) -> String {
        self.endpoint.url()
    }

    /// Il server risponde. Qualunque risposta HTTP vale (l'esito dice solo che
    /// ascolta), tranne le credenziali rifiutate, che sono un errore nostro.
    pub fn ping(&self) -> Result<(), String> {
        match request(&self.endpoint, "GET", "/api/info", None) {
            Ok(response) if response.status == 401 => Err("il server ha rifiutato le credenziali".to_string()),
            Ok(_) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Crea una sessione e ne restituisce l'id.
    pub fn create_session(&self) -> Result<String, String> {
        const WHAT: &str = "creazione della sessione";
        let response = request(&self.endpoint, "POST", "/api/session", Some("{}")).map_err(|e| failed(WHAT, &e))?;
        if !is_success(&response) {
            return Err(rejected(WHAT, &response));
        }
        let id = str_of(&json_of(WHAT, &response)?, &["id", "sessionID"]).filter(|id| is_safe_id(id));
        id.ok_or_else(|| format!("{WHAT}: risposta senza id"))
    }

    /// I messaggi della sessione. Solo una sessione che il server non conosce
    /// (404) e' vuota: una risposta troncata o non JSON e' un errore.
    pub fn messages(&self, session: &str) -> Result<Value, String> {
        const WHAT: &str = "lettura della conversazione";
        let path = session_path(session, "/message")?;
        let response = request(&self.endpoint, "GET", &path, None).map_err(|e| failed(WHAT, &e))?;
        match response.status {
            404 => Ok(Value::Null),
            _ if is_success(&response) => json_of(WHAT, &response),
            _ => Err(rejected(WHAT, &response)),
        }
    }

    /// Le richieste di permesso ancora aperte della sessione (`GET .../permission`):
    /// quelle chieste prima che la chat si collegasse non arrivano dal flusso.
    /// Ognuna ha la forma dell'evento `permission.asked`.
    pub fn pending_permissions(&self, session: &str) -> Result<Vec<Value>, String> {
        const WHAT: &str = "lettura dei permessi";
        let path = session_path(session, "/permission")?;
        let response = request(&self.endpoint, "GET", &path, None).map_err(|e| failed(WHAT, &e))?;
        match response.status {
            404 => Ok(Vec::new()),
            _ if is_success(&response) => Ok(list_of(&json_of(WHAT, &response)?)),
            _ => Err(rejected(WHAT, &response)),
        }
    }

    /// I moduli ancora aperti della sessione (`GET .../form`), nella forma di `form.created`.
    /// `None` se questo server non ha la rotta: allora non riceve nemmeno le risposte.
    pub fn pending_forms(&self, session: &str) -> Result<Option<Vec<Value>>, String> {
        const WHAT: &str = "lettura delle domande";
        let path = session_path(session, "/form")?;
        let response = request(&self.endpoint, "GET", &path, None).map_err(|e| failed(WHAT, &e))?;
        match response.status {
            _ if is_missing_route(&response) => Ok(None),
            404 => Ok(Some(Vec::new())),
            _ if is_success(&response) => Ok(Some(list_of(&json_of(WHAT, &response)?))),
            _ => Err(rejected(WHAT, &response)),
        }
    }

    /// Risponde a un modulo con i valori dei campi.
    pub fn reply_form(&self, session: &str, form: &str, answer: Map<String, Value>) -> Result<(), FormError> {
        let body = json!({ "answer": answer }).to_string();
        self.settle_form("POST", session, form, "/reply", Some(&body))
    }

    /// Annulla un modulo: chi l'ha chiesto sa che l'utente non risponde.
    pub fn cancel_form(&self, session: &str, form: &str) -> Result<(), FormError> {
        self.settle_form("DELETE", session, form, "", None)
    }

    fn settle_form(
        &self,
        method: &str,
        session: &str,
        form: &str,
        tail: &str,
        body: Option<&str>,
    ) -> Result<(), FormError> {
        const WHAT: &str = "risposta alla domanda";
        if !is_safe_id(form) {
            return Err(FormError::Failed(format!("{WHAT}: id non valido")));
        }
        let path = session_path(session, &format!("/form/{form}{tail}")).map_err(FormError::Failed)?;
        let response = request(&self.endpoint, method, &path, body).map_err(|e| FormError::Failed(failed(WHAT, &e)))?;
        match response.status {
            _ if is_success(&response) => Ok(()),
            _ if is_missing_route(&response) => Err(FormError::Unsupported),
            404 | 409 => Err(FormError::Settled),
            _ => Err(FormError::Failed(rejected(WHAT, &response))),
        }
    }

    /// Invia un messaggio. Se il server non risponde entro il tempo il messaggio
    /// e' comunque partito (il turno puo' durare a lungo): si da' per inviato.
    pub fn prompt(&self, session: &str, text: &str) -> Result<(), String> {
        const WHAT: &str = "invio del messaggio";
        let path = session_path(session, "/prompt")?;
        let first = self.prompt_shape.load(Ordering::Relaxed).min(PROMPT_SHAPES - 1);
        for shape in first..PROMPT_SHAPES {
            let body = prompt_body(shape, text).to_string();
            let response = match request(&self.endpoint, "POST", &path, Some(&body)) {
                Ok(response) => response,
                Err(HttpError::Timeout) => return Ok(()),
                Err(e) => return Err(failed(WHAT, &e)),
            };
            if is_success(&response) {
                self.prompt_shape.store(shape, Ordering::Relaxed);
                return Ok(());
            }
            if !matches!(response.status, 400 | 422) || shape + 1 == PROMPT_SHAPES {
                return Err(rejected(WHAT, &response));
            }
        }
        Err(format!("{WHAT}: il server non accetta il messaggio"))
    }

    pub fn interrupt(&self, session: &str) -> Result<(), String> {
        const WHAT: &str = "interruzione";
        let path = session_path(session, "/interrupt")?;
        let response = request(&self.endpoint, "POST", &path, Some("{}")).map_err(|e| failed(WHAT, &e))?;
        if is_success(&response) {
            Ok(())
        } else {
            Err(rejected(WHAT, &response))
        }
    }

    /// Risponde a una richiesta di permesso (`once` / `always` / `reject`).
    pub fn reply_permission(
        &self,
        session: &str,
        request_id: &str,
        decision: PermissionDecision,
    ) -> Result<(), String> {
        const WHAT: &str = "risposta al permesso";
        if !is_safe_id(request_id) {
            return Err(format!("{WHAT}: id non valido"));
        }
        let path = session_path(session, &format!("/permission/{request_id}/reply"))?;
        let word = match decision {
            PermissionDecision::Once => "once",
            PermissionDecision::Always => "always",
            PermissionDecision::Reject => "reject",
        };
        let body = json!({ "decision": word }).to_string();
        let response = request(&self.endpoint, "POST", &path, Some(&body)).map_err(|e| failed(WHAT, &e))?;
        if is_success(&response) {
            Ok(())
        } else {
            Err(rejected(WHAT, &response))
        }
    }

    /// Apre il flusso degli eventi del server.
    pub fn open_events(&self) -> Result<EventStream, String> {
        open_stream(&self.endpoint, EVENTS_PATH).map_err(|e| failed("connessione agli eventi", &e))
    }
}

/// L'elenco in una risposta: la risposta stessa, o il primo elenco fra i campi usuali.
fn list_of(body: &Value) -> Vec<Value> {
    let list = match body {
        Value::Array(list) => Some(list),
        _ => ["items", "permissions", "data"].iter().find_map(|key| body.get(*key)?.as_array()),
    };
    list.map(|list| list.iter().filter(|entry| entry.is_object()).cloned().collect()).unwrap_or_default()
}

fn session_path(session: &str, tail: &str) -> Result<String, String> {
    if is_safe_id(session) {
        Ok(format!("/api/session/{session}{tail}"))
    } else {
        Err("id di sessione non valido".to_string())
    }
}
