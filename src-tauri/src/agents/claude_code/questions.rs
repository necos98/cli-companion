//! Cio' che Claude Code chiede all'utente, tradotto nella richiesta neutra della chat:
//! le domande di `AskUserQuestion` (`choices`), il piano di `ExitPlanMode` (`plan`) e i
//! moduli dei server MCP (`form`). La risposta torna dall'output dello stesso hook che
//! ha portato la domanda (`PreToolUse` o `Elicitation`).
//!
//! Il canale e' `PreToolUse` e non `PermissionRequest`: solo il primo consegna la
//! risposta senza che il dialogo compaia, anche senza richieste di permesso, e dopo di
//! lui valgono ancora le regole "deny" e "ask" dell'utente.

mod choices;
mod form;
mod plan;

use crate::chat::{check_request, QuestionReply, QuestionRequest};
use serde_json::{json, Value};

const ASK_TOOL: &str = "AskUserQuestion";
const PLAN_TOOL: &str = "ExitPlanMode";
/// Strumenti che chiedono all'utente: il matcher del loro `PreToolUse` in `plugin.rs`.
pub(super) const QUESTION_TOOLS_MATCHER: &str = "AskUserQuestion|ExitPlanMode";
/// Hook delle richieste dei server MCP.
pub(super) const ELICITATION_HOOK: &str = "Elicitation";
const PRE_TOOL_HOOK: &str = "PreToolUse";

/// Lo strumento interroga l'utente: la sua richiesta di permesso non e' un permesso.
pub(super) fn is_question_tool(name: &str) -> bool {
    name == ASK_TOOL || name == PLAN_TOOL
}

/// La richiesta della chiamata `call` a `tool` con questo input; `None` se non chiede
/// all'utente o non si puo' mostrare per intero nella chat.
pub(super) fn from_tool(tool: &str, call: Option<&str>, input: &Value) -> Option<QuestionRequest> {
    let mut request = match tool {
        ASK_TOOL => choices::parse(input)?,
        PLAN_TOOL => plan::parse(input)?,
        _ => return None,
    };
    request.call = call.map(str::to_string);
    check_request(&request).then_some(request)
}

/// La richiesta nello stdin dell'hook di una domanda.
pub(super) fn from_hook(raw: &str) -> Option<QuestionRequest> {
    let raw = raw.trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(raw).ok()?;
    if v.get("hook_event_name")?.as_str()? == ELICITATION_HOOK {
        return form::parse(raw).map(|form| form.request).filter(check_request);
    }
    from_tool(v.get("tool_name")?.as_str()?, v.get("tool_use_id").and_then(Value::as_str), v.get("tool_input")?)
}

fn pre_tool_output(decision: Value) -> Value {
    let mut output = json!({ "hookEventName": PRE_TOOL_HOOK });
    if let (Some(output), Value::Object(decision)) = (output.as_object_mut(), decision) {
        output.extend(decision);
    }
    output
}

/// L'output dell'hook che ha ricevuto `raw`, con la risposta `reply`. Si lega alla
/// richiesta originale: un altro hook o un altro strumento non ricevono mai un consenso.
pub(super) fn hook_output(raw: &str, reply: &QuestionReply) -> Option<String> {
    let raw = raw.trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(raw).ok()?;
    let output = match v.get("hook_event_name")?.as_str()? {
        ELICITATION_HOOK => {
            let mut output = form::parse(raw)?.answer(reply)?;
            output["hookEventName"] = json!(ELICITATION_HOOK);
            output
        }
        PRE_TOOL_HOOK => {
            let input = v.get("tool_input")?;
            pre_tool_output(match v.get("tool_name")?.as_str()? {
                ASK_TOOL => choices::decision(input, reply)?,
                PLAN_TOOL => plan::decision(input, reply)?,
                _ => return None,
            })
        }
        _ => return None,
    };
    Some(json!({ "hookSpecificOutput": output }).to_string())
}

/// Com'e' finita la richiesta, dal risultato della chiamata: `result` e' la risposta
/// strutturata dello strumento, `error` il testo del rifiuto.
/// `None` = chiusa senza una risposta.
pub(super) fn reply_of(
    request: &QuestionRequest,
    result: Option<&Value>,
    error: Option<&str>,
) -> Option<QuestionReply> {
    match (choices::is_choices(request), error) {
        (true, None) => choices::reply_of(request, result?),
        (true, Some(_)) => None,
        (false, error) => Some(plan::reply_of(error)),
    }
}

/// La richiesta di una chiamata finita: il piano, che alla fine non e' piu' nell'input,
/// si riprende dal risultato.
pub(super) fn from_finished(tool: &str, call: &str, input: &Value, result: &Value) -> Option<QuestionRequest> {
    from_tool(tool, Some(call), input).or_else(|| {
        let plan = result.get("plan").filter(|_| tool == PLAN_TOOL)?;
        from_tool(tool, Some(call), &json!({ "plan": plan }))
    })
}

/// Cosa chiede, in breve, per un avviso.
pub(super) fn headline(request: &QuestionRequest) -> Option<&str> {
    request.body.as_deref().or_else(|| request.fields.first().map(|field| field.prompt.as_str()))
}

#[cfg(test)]
mod tests;
