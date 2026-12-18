//! Il piano di `ExitPlanMode`: approvarlo fa uscire dalla modalita' piano (torna quella
//! di prima), rimandarlo indietro lascia l'agente a pianificare con la nota dell'utente.

use crate::chat::{QuestionKind, QuestionReply, QuestionRequest};
use serde_json::{json, Value};

/// Campi dell'input che non chiedono altro oltre al piano. Con un campo in piu' (es. dei
/// permessi per la sua esecuzione) approvare dalla chat concederebbe cio' che non si vede.
const PLAN_FIELDS: [&str; 2] = ["plan", "planFilePath"];
/// Cosa legge l'agente quando il piano torna indietro (testo per il modello).
const KEEP_PLANNING: &str =
    "The user read the plan in the cli-companion chat and wants to keep planning. Do not start \
                             implementing: revise the plan and submit it again.";
const FEEDBACK: &str = " User feedback: ";
const NO_FEEDBACK: &str = " They left no feedback: ask what they want to change.";

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

pub(super) fn parse(input: &Value) -> Option<QuestionRequest> {
    let fields = input.as_object()?;
    let only_the_plan = fields.iter().all(|(name, value)| PLAN_FIELDS.contains(&name.as_str()) || is_empty(value));
    if !only_the_plan {
        return None;
    }
    Some(QuestionRequest {
        ask: QuestionKind::Plan,
        call: None,
        source: None,
        body: Some(fields.get("plan")?.as_str()?.to_string()),
        fields: Vec::new(),
    })
}

pub(super) fn decision(input: &Value, reply: &QuestionReply) -> Option<Value> {
    // Solo un piano che la chat ha potuto mostrare.
    parse(input)?;
    match reply {
        QuestionReply::Answer { .. } => Some(json!({ "permissionDecision": "allow", "updatedInput": input })),
        QuestionReply::Decline { note } => {
            let reason = match note {
                Some(note) => format!("{KEEP_PLANNING}{FEEDBACK}{note}"),
                None => format!("{KEEP_PLANNING}{NO_FEEDBACK}"),
            };
            Some(json!({ "permissionDecision": "deny", "permissionDecisionReason": reason }))
        }
        QuestionReply::Cancel => None,
    }
}

/// Cosa ha deciso l'utente: senza errore il piano e' approvato; la nota si ritrova solo
/// in un rifiuto dato dalla chat.
pub(super) fn reply_of(error: Option<&str>) -> QuestionReply {
    let Some(error) = error else { return QuestionReply::Answer { answers: Vec::new() } };
    let ours = error.split_once(KEEP_PLANNING).map(|(_, rest)| rest);
    let note = ours.and_then(|rest| rest.strip_prefix(FEEDBACK)).map(str::to_string);
    QuestionReply::Decline { note }
}
