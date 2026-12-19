//! Gli strumenti dell'assistente. Ognuno rilegge lo stato vero dell'app e ne riporta
//! l'esito; quelli che toccano un agente restituiscono solo una richiesta (`Outcome::Ask`),
//! che diventa un'azione se l'utente la conferma.
//!
//! - `lookup`: da un nome a un workspace, una sessione, un task;
//! - `read`: leggere; `navigate`: spostarsi; `act`: agire.

mod act;
mod lookup;
mod navigate;
mod read;

use super::decisions::Decision;
use super::port::AssistantPort;
use crate::automation::AssistantTool;
use crate::validate::{is_deceptive, req_text};
use serde_json::{json, Map, Value};

/// Caratteri di un nome cercato.
pub const NAME_MAX: usize = 200;
/// Caratteri di un testo da mandare a un agente.
pub const MESSAGE_MAX: usize = 8_000;

/// Com'e' andata una chiamata riuscita.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Fatto, o letto. `about`: su cosa, per l'utente.
    Done { result: Value, about: Option<String> },
    /// Non fatto: `result` dice al modello perche', `told` all'utente.
    NotDone { result: Value, told: String },
    /// Da chiedere all'utente.
    Ask(Decision),
}

impl Outcome {
    fn read(result: Value, about: impl Into<String>) -> Self {
        Self::Done { result, about: Some(about.into()) }
    }

    /// Un'azione immediata riuscita.
    fn done(about: impl Into<String>) -> Self {
        Self::Done { result: json!({ "status": "done" }), about: Some(about.into()) }
    }

    pub fn failed(reason: &str, told: impl Into<String>) -> Self {
        Self::NotDone { result: json!({ "status": "failed", "reason": reason }), told: told.into() }
    }

    /// L'interfaccia ha detto no: il modello legge lo stesso motivo.
    fn failed_in_interface(told: String) -> Self {
        Self::failed(&told, told.clone())
    }
}

/// Un'uscita anticipata e' comunque un esito.
type Step<T> = Result<T, Outcome>;

/// Cosa sta facendo lo strumento, per l'utente.
pub fn label(tool: AssistantTool) -> &'static str {
    match tool {
        AssistantTool::Overview => "Guardo i workspace",
        AssistantTool::ListWaiting => "Guardo cosa ti aspetta",
        AssistantTool::ListSessions => "Guardo le sessioni",
        AssistantTool::ReadSession => "Leggo la sessione",
        AssistantTool::ReadQueue => "Leggo la coda",
        AssistantTool::ReadTask => "Leggo il task",
        AssistantTool::GoTo => "Apro",
        AssistantTool::InterruptSession => "Interrompo la sessione",
        AssistantTool::PauseQueue => "Metto in pausa la coda",
        AssistantTool::ResumeQueue => "Preparo la ripresa della coda",
        AssistantTool::SendMessage => "Preparo il messaggio",
        AssistantTool::AnswerQuestion => "Preparo la risposta",
        AssistantTool::DecideProposal => "Preparo la decisione",
        AssistantTool::OpenSession => "Preparo la sessione",
        AssistantTool::OpenIntake => "Preparo il Task Intake",
    }
}

/// Esegue lo strumento. `Err`: i parametri non vanno bene (in inglese, per il modello).
pub fn run(app: &dyn AssistantPort, tool: AssistantTool, params: &Value) -> Result<Outcome, String> {
    let params = Params::new(params)?;
    let step = match tool {
        AssistantTool::Overview => Ok(read::overview(app)),
        AssistantTool::ListWaiting => read::waiting(app),
        AssistantTool::ListSessions => read::sessions(app, params.name("workspace")?),
        AssistantTool::ReadSession => read::session(app, params.name("workspace")?, params.name("session")?),
        AssistantTool::ReadQueue => read::queue(app, params.name("workspace")?),
        AssistantTool::ReadTask => read::task(app, params.name("workspace")?, params.name("task")?),
        AssistantTool::GoTo => navigate::go_to(app, &navigate::Destination::parse(&params)?),
        AssistantTool::InterruptSession => act::interrupt(app, params.name("workspace")?, params.name("session")?),
        AssistantTool::PauseQueue => act::pause(app, params.name("workspace")?),
        AssistantTool::ResumeQueue => act::resume(app, params.name("workspace")?),
        AssistantTool::SendMessage => {
            act::send(app, params.name("workspace")?, params.name("session")?, params.required_text()?)
        }
        AssistantTool::AnswerQuestion => {
            act::answer(app, params.name("workspace")?, params.name("task")?, params.required_text()?)
        }
        AssistantTool::DecideProposal => {
            let choice = act::choice(params.word("decision")?)?;
            act::decide(app, params.name("workspace")?, params.name("proposal")?, choice)
        }
        AssistantTool::OpenSession => act::open(app, params.name("workspace")?, params.text()?),
        AssistantTool::OpenIntake => act::open_intake(app, params.name("workspace")?, params.required_text()?),
    };
    Ok(step.unwrap_or_else(|early| early))
}

/// I parametri scritti dal modello, validati uno per uno.
struct Params<'a>(Option<&'a Map<String, Value>>);

impl<'a> Params<'a> {
    fn new(params: &'a Value) -> Result<Self, String> {
        match params {
            Value::Null => Ok(Self(None)),
            Value::Object(map) => Ok(Self(Some(map))),
            _ => Err("params must be an object".to_string()),
        }
    }

    /// Una stringa; assente, nulla o vuota non c'e'.
    fn word(&self, key: &str) -> Result<Option<&'a str>, String> {
        match self.0.and_then(|map| map.get(key)) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.trim()).filter(|text| !text.is_empty())),
            Some(_) => Err(format!("{key} must be a string")),
        }
    }

    fn name(&self, key: &str) -> Result<Option<&'a str>, String> {
        match self.word(key)? {
            Some(name) if name.chars().count() > NAME_MAX => Err(format!("{key} is too long (max {NAME_MAX})")),
            name => Ok(name),
        }
    }

    /// Il testo da mandare, com'e' mostrato: senza caratteri che non si vedono.
    fn text(&self) -> Result<Option<String>, String> {
        let Some(text) = self.word("text")? else { return Ok(None) };
        let visible: String = text
            .replace("\r\n", "\n")
            .chars()
            .map(|c| if c == '\t' { ' ' } else { c })
            .filter(|c| *c == '\n' || !is_deceptive(*c))
            .collect();
        req_text("text", &visible, MESSAGE_MAX).map(Some)
    }

    fn required_text(&self) -> Result<String, String> {
        self.text()?.ok_or_else(|| "text is missing".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_to_send_has_nothing_hidden() {
        let text = |value: &str| Params::new(&json!({ "text": value })).unwrap().text();
        assert_eq!(text(" riga\r\naltra\tfine "), Ok(Some("riga\naltra fine".into())));
        assert_eq!(text("via\u{202E} tutto\u{200B}\u{1b}[31m"), Ok(Some("via tutto[31m".into())));
        assert_eq!(text("  "), Ok(None));
        assert!(text("\u{200B}").is_err());
        assert!(text(&"a".repeat(MESSAGE_MAX + 1)).is_err());
    }

    #[test]
    fn parameters_of_the_wrong_type_are_refused() {
        assert!(Params::new(&json!([1])).is_err());
        let params = json!({ "workspace": 3, "session": null, "task": "a".repeat(NAME_MAX + 1) });
        let params = Params::new(&params).unwrap();
        assert!(params.name("workspace").is_err() && params.name("task").is_err());
        assert_eq!(params.name("session"), Ok(None));
    }
}
