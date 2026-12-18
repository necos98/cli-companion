//! Le richieste di Codex che sono un consenso, come schede di permesso: comandi, modifiche ai
//! file (anche nella forma vecchia, `execCommandApproval` e `applyPatchApproval`), permessi
//! aggiuntivi e chiamate a strumenti MCP. Una scheda dice per intero cosa si concede e offre solo
//! le risposte che la richiesta ammette; quando non ci riesce si puo' solo negare.

use super::grants;
use super::items::{file_diff, readable_command};
use super::wire::{approval_result, card_options, offered_decisions, str_of, ApprovalKind};
use crate::chat::{permission_is_shown_whole, PermissionDecision};
use serde_json::{json, Value};

const COMMAND_TOOL: &str = "exec_command";
const PATCH_TOOL: &str = "apply_patch";
const PERMISSIONS_TOOL: &str = "request_permissions";
const FILE_CHANGES: &str = "Modifiche ai file";
const MORE_PERMISSIONS: &str = "Permessi aggiuntivi";
const NOT_SHOWN: &str = "La richiesta non si può mostrare per intero: da qui si può solo negare.";
/// L'ambiente in cui Codex lavora di solito: non serve dirlo.
const LOCAL_ENVIRONMENT: &str = "local";
/// La motivazione di un rifiuto, obbligatoria nella forma vecchia.
const REJECTED: &str = "rejected by user";

/// Come si scrive la decisione per il server.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Consent {
    /// `item/commandExecution/requestApproval` e `item/fileChange/requestApproval`.
    Approval,
    /// La forma vecchia (`ReviewDecision`).
    Review,
    /// Permessi aggiuntivi: si restituisce il profilo chiesto, che la scheda ha mostrato.
    Grant(Value),
    /// Una chiamata a uno strumento MCP, chiesta come modulo senza campi.
    ToolCall,
}

impl Consent {
    /// Il risultato JSON-RPC di `decision`.
    pub fn result(&self, decision: PermissionDecision) -> Value {
        use PermissionDecision::{Always, Once, Reject};
        match (self, decision) {
            (Self::Approval, decision) => approval_result(decision),
            (Self::Review, Once) => json!({ "decision": "approved" }),
            (Self::Review, Always) => json!({ "decision": "approved_for_session" }),
            (Self::Review, Reject) => json!({ "decision": { "denied": { "rejection": REJECTED } } }),
            (Self::Grant(profile), Once) => json!({ "permissions": profile, "scope": "turn" }),
            (Self::Grant(profile), Always) => json!({ "permissions": profile, "scope": "session" }),
            (Self::Grant(_), Reject) => json!({ "permissions": {}, "scope": "turn" }),
            (Self::ToolCall, Once) => json!({ "action": "accept" }),
            (Self::ToolCall, Always) => json!({ "action": "accept", "_meta": { "persist": "session" } }),
            (Self::ToolCall, Reject) => json!({ "action": "decline" }),
        }
    }
}

/// Il contenuto di una scheda di permesso e come si risponde.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Approval {
    pub tool: String,
    pub summary: String,
    pub resources: Vec<String>,
    pub options: Vec<PermissionDecision>,
    pub consent: Consent,
}

impl Approval {
    fn new(tool: &str, summary: String, resources: Vec<String>, consent: Consent) -> Self {
        let options = vec![PermissionDecision::Once, PermissionDecision::Always, PermissionDecision::Reject];
        Self { tool: tool.to_string(), summary, resources, options, consent }
    }

    fn offering(mut self, options: Vec<PermissionDecision>) -> Self {
        self.options = options;
        self
    }

    /// Senza tutto sotto gli occhi non si concede nulla (`known`: la richiesta si e' letta per intero).
    fn checked(mut self, known: bool) -> Self {
        if !known || !permission_is_shown_whole(&self.summary, &self.resources) {
            self.options = vec![PermissionDecision::Reject];
            self.resources.insert(0, NOT_SHOWN.to_string());
        }
        self
    }
}

/// Un campo presente e non nullo.
fn given<'a>(params: &'a Value, key: &str) -> Option<&'a Value> {
    params.get(key).filter(|value| !value.is_null())
}

fn with_reason(what: String, reason: Option<&str>) -> String {
    match reason {
        Some(reason) if what.is_empty() => reason.to_string(),
        Some(reason) => format!("{what}\n{reason}"),
        None => what,
    }
}

/// Cartella (preceduta da `label`) e ambiente in cui si applica la richiesta.
fn place(params: &Value, label: &str) -> Vec<String> {
    let environment = str_of(params, "environmentId").filter(|id| *id != LOCAL_ENVIRONMENT);
    let cwd = str_of(params, "cwd").map(|cwd| format!("{label}{cwd}"));
    cwd.into_iter().chain(environment.map(|id| format!("Ambiente: {id}"))).collect()
}

fn write_root(params: &Value) -> Option<String> {
    str_of(params, "grantRoot").map(|root| format!("Scrittura in tutta la cartella fino a fine sessione: {root}"))
}

/// Un comando (`item/commandExecution/requestApproval`), o del testo per uno gia' avviato.
pub(super) fn command(params: &Value) -> Approval {
    let readable = readable_command(params).unwrap_or_default();
    let raw = str_of(params, "command").unwrap_or_default();
    let mut known = true;
    let mut resources = place(params, "");
    // Le azioni riconosciute possono tralasciare una parte del comando.
    if !raw.contains(&readable) {
        resources.push(format!("Comando completo: {raw}"));
    }
    let what = match str_of(params, "kind") {
        None | Some("command" | "humanCommand") => readable,
        Some("writeStdin") => format!("Scrive a un comando già avviato: {readable}"),
        Some(_) => {
            known = false;
            readable
        }
    };
    let network = given(params, "networkApprovalContext");
    if let Some(network) = network {
        match (str_of(network, "protocol"), str_of(network, "host")) {
            (Some(protocol), Some(host)) => resources.push(format!("Rete: {host} ({protocol})")),
            _ => known = false,
        }
    }
    if let Some(extra) = given(params, "additionalPermissions") {
        match grants::describe(extra) {
            Some(lines) => resources.extend(lines),
            // Un profilo vuoto non chiede nulla in piu'.
            None => known &= extra.as_object().is_some_and(|extra| extra.values().all(Value::is_null)),
        }
    }
    known &= !raw.is_empty() || !what.is_empty() || network.is_some();
    let offered = offered_decisions(params);
    let mut options = card_options(ApprovalKind::Command, offered.as_deref());
    if str_of(params, "kind") == Some("humanCommand") {
        options.retain(|option| *option != PermissionDecision::Always);
    }
    let summary = with_reason(what, str_of(params, "reason"));
    Approval::new(COMMAND_TOOL, summary, resources, Consent::Approval).offering(options).checked(known)
}

/// Modifiche ai file (`item/fileChange/requestApproval`); `files` sono quelli dell'elemento
/// gia' mostrato nella conversazione, con le sue modifiche.
pub(super) fn file_change(params: &Value, files: Vec<String>) -> Approval {
    // Senza l'elemento della conversazione non si vede cosa cambierebbe.
    let known = !files.is_empty();
    let mut resources = files;
    resources.extend(write_root(params));
    let summary = str_of(params, "reason").unwrap_or(FILE_CHANGES).to_string();
    let options = card_options(ApprovalKind::FileChange, offered_decisions(params).as_deref());
    Approval::new(PATCH_TOOL, summary, resources, Consent::Approval).offering(options).checked(known)
}

/// Permessi aggiuntivi (`item/permissions/requestApproval`), per il turno o per la sessione.
pub(super) fn permissions(params: &Value) -> Approval {
    let profile = given(params, "permissions").cloned().unwrap_or_else(|| json!({}));
    let lines = grants::describe(&profile);
    let known = lines.is_some();
    let mut resources = lines.unwrap_or_default();
    resources.extend(place(params, "Cartella di lavoro: "));
    let summary = with_reason(MORE_PERMISSIONS.to_string(), str_of(params, "reason"));
    Approval::new(PERMISSIONS_TOOL, summary, resources, Consent::Grant(profile)).checked(known)
}

/// Un argomento come si legge in una riga: fra virgolette se da solo non si capirebbe dove finisce.
fn shown_argument(argument: &str) -> String {
    let plain = !argument.is_empty() && !argument.contains(|c: char| c.is_whitespace() || matches!(c, '"' | '\''));
    if plain {
        argument.to_string()
    } else {
        Value::from(argument).to_string()
    }
}

/// Un comando nella forma vecchia (`execCommandApproval`).
pub(super) fn legacy_command(params: &Value) -> Approval {
    let arguments = params.get("command").and_then(Value::as_array);
    let shown = arguments.and_then(|list| {
        let shown = list.iter().map(|argument| argument.as_str().map(shown_argument));
        shown.collect::<Option<Vec<_>>>().filter(|shown| !shown.is_empty())
    });
    let known = shown.is_some();
    let summary = with_reason(shown.unwrap_or_default().join(" "), str_of(params, "reason"));
    Approval::new(COMMAND_TOOL, summary, place(params, ""), Consent::Review).checked(known)
}

/// Una modifica vecchia nella forma di quelle nuove, come diff; `None` se non si legge.
fn legacy_diff(path: &str, change: &Value, cwd: Option<&str>) -> Option<String> {
    let kind = str_of(change, "type")?;
    let text = match kind {
        "add" | "delete" => change.get("content")?.as_str()?,
        "update" => change.get("unified_diff")?.as_str()?,
        _ => return None,
    };
    let kind = json!({ "type": kind, "move_path": change.get("move_path") });
    file_diff(&json!({ "path": path, "kind": kind, "diff": text }), cwd).map(|diff| diff.patch)
}

/// Modifiche ai file nella forma vecchia (`applyPatchApproval`): nessun elemento della
/// conversazione le mostra, quindi la scheda le porta per intero.
pub(super) fn legacy_patch(params: &Value, cwd: Option<&str>) -> Approval {
    let changes = params.get("fileChanges").and_then(Value::as_object).filter(|changes| !changes.is_empty());
    let diffs = changes.and_then(|changes| {
        changes.iter().map(|(path, change)| legacy_diff(path, change, cwd)).collect::<Option<Vec<_>>>()
    });
    let known = diffs.is_some();
    let names = || changes.into_iter().flat_map(|changes| changes.keys().cloned()).collect();
    let mut resources = diffs.unwrap_or_else(names);
    resources.extend(write_root(params));
    let summary = str_of(params, "reason").unwrap_or(FILE_CHANGES).to_string();
    Approval::new(PATCH_TOOL, summary, resources, Consent::Review).checked(known)
}

/// Il consenso a uno strumento MCP: Codex lo chiede come un modulo senza campi, e dice nei
/// metadati (`meta`) quale strumento e con quali parametri.
pub(super) fn tool_call(params: &Value, meta: &Value) -> Approval {
    let server = str_of(params, "serverName").unwrap_or("mcp");
    let tool = str_of(meta, "tool_name");
    let name = format!("mcp__{server}__{}", tool.unwrap_or("tool"));
    let mut resources: Vec<String> = str_of(meta, "tool_description").map(str::to_string).into_iter().collect();
    resources.push(match given(meta, "tool_params") {
        Some(arguments) => format!("Parametri: {}", serde_json::to_string_pretty(arguments).unwrap_or_default()),
        None => "Senza parametri".to_string(),
    });
    let for_session = match meta.get("persist") {
        Some(Value::String(scope)) => scope == "session",
        Some(Value::Array(scopes)) => scopes.iter().any(|scope| scope == "session"),
        _ => false,
    };
    let mut options = vec![PermissionDecision::Once, PermissionDecision::Reject];
    if for_session {
        options.insert(1, PermissionDecision::Always);
    }
    let summary = str_of(params, "message").unwrap_or_default().to_string();
    Approval::new(&name, summary, resources, Consent::ToolCall).offering(options).checked(tool.is_some())
}
