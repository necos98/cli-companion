//! I moduli dei server MCP (hook `Elicitation`). Le richieste che aprono un indirizzo restano
//! al terminale, come i campi che `mcp_form` non gestisce.

use crate::agents::mcp_form::{McpForm, McpSchema};
use serde::Deserialize;
use serde_json::Value;

const FORM_MODE: &str = "form";

#[derive(Deserialize)]
struct Elicitation {
    mcp_server_name: Option<String>,
    message: Option<String>,
    mode: Option<String>,
    url: Option<Value>,
    requested_schema: McpSchema,
}

/// Il modulo nello stdin dell'hook, se e' fatto solo di campi gestiti.
pub(super) fn parse(raw: &str) -> Option<McpForm> {
    let asked: Elicitation = serde_json::from_str(raw).ok()?;
    let is_form = asked.mode.as_deref().is_none_or(|mode| mode == FORM_MODE) && asked.url.is_none();
    is_form.then(|| asked.requested_schema.into_form(asked.mcp_server_name, asked.message))?
}
