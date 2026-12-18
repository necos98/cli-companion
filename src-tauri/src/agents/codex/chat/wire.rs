//! Il vocabolario del protocollo `app-server` di Codex che la chat parla: i
//! nomi dei metodi, i parametri delle richieste che il client manda e le
//! risposte alle richieste del server. Il protocollo si dichiara
//! `[experimental]`: tutto cio' che l'adattatore sa dei nomi sta qui, in
//! `items.rs` (gli elementi di una conversazione) e in `mapping.rs` (le
//! notifiche), e ogni lettura tollera cio' che manca o non conosce.
//!
//! I nomi derivano dagli esperimenti di `docs/analisi/codex-chat.md` (Codex
//! 0.178.0) e dagli schemi che `codex app-server generate-json-schema` produce.
//! Per registrare i flussi veri vedi `CLI_COMPANION_CODEX_RPC_LOG` in `session.rs`.

use crate::agents::PermissionMode;
use crate::chat::PermissionDecision;
use serde_json::{json, Value};

/// Prefisso degli id dei messaggi scritti dalla chat (`clientUserMessageId`):
/// il server lo restituisce nell'elemento `userMessage`, cosi' si distingue
/// cio' che e' stato scritto qui da cio' che e' stato digitato nel terminale.
pub(super) const CLIENT_ID_PREFIX: &str = "cli-companion:";

/// Notifiche che la chat non usa: si chiede al server di non mandarle
/// (`capabilities.optOutNotificationMethods`).
const OPT_OUT: [&str; 10] = [
    "account/rateLimits/updated",
    "account/updated",
    "remoteControl/status/changed",
    "hook/started",
    "hook/completed",
    "mcpServer/startupStatus/updated",
    "turn/diff/updated",
    "thread/settings/updated",
    "deprecationNotice",
    "configWarning",
];

pub(super) const NO_ROLLOUT: &str = "no rollout found";
pub(super) const NO_ACTIVE_TURN: &str = "no active turn";

/// I parametri di `initialize`. `experimentalApi` serve a `thread/settings/update`
/// (cambiare modello, ragionamento e modalita' di un thread senza un turno).
pub(super) fn initialize_params() -> Value {
    json!({
        "clientInfo": { "name": "cli_companion", "title": "cli-companion", "version": env!("CARGO_PKG_VERSION") },
        "capabilities": { "experimentalApi": true, "optOutNotificationMethods": OPT_OUT },
    })
}

/// Un testo come input di un turno.
pub(super) fn text_input(text: &str) -> Value {
    json!({ "type": "text", "text": text, "text_elements": [] })
}

/// Un'immagine locale come input di un turno: Codex la legge dal disco.
pub(super) fn image_input(path: &str) -> Value {
    json!({ "type": "localImage", "path": path })
}

/// Un id (di thread) sicuro da usare come valore: non vuoto, breve, senza caratteri strani.
pub(super) fn is_safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Il valore testuale non vuoto di `key`.
pub(super) fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str).filter(|text| !text.is_empty())
}

/// Il thread a cui appartiene un messaggio (`conversationId` nelle richieste della forma vecchia).
pub(super) fn thread_of(params: &Value) -> Option<&str> {
    str_of(params, "threadId").or_else(|| str_of(params, "conversationId"))
}

/// L'id di una richiesta del server come testo (e' un numero o una stringa).
pub(super) fn request_key(id: &Value) -> String {
    match id {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Approvazione e sandbox di una modalita' di permesso (le stesse dei worker,
/// `agents/codex/launch.rs`). `Bypass` non si sceglie a sessione aperta:
/// toglie ogni protezione, si decide all'avvio.
pub(super) fn mode_policy(mode: PermissionMode) -> Option<(&'static str, Value)> {
    match mode {
        PermissionMode::Plan => Some(("never", json!({ "type": "readOnly" }))),
        PermissionMode::Default => Some(("on-request", json!({ "type": "readOnly" }))),
        PermissionMode::AcceptEdits => Some(("on-request", json!({ "type": "workspaceWrite" }))),
        PermissionMode::Bypass => None,
    }
}

/// Di quale richiesta di approvazione si tratta (decide le risposte possibili).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ApprovalKind {
    Command,
    FileChange,
}

/// Le decisioni che il server offre per una richiesta (`availableDecisions`):
/// solo quelle semplici (testo). Quelle con un contenuto (regole persistenti:
/// `acceptWithExecpolicyAmendment`, `applyNetworkPolicyAmendment`) non si
/// mostrano nella prima versione. `None` = il server non le elenca.
pub(super) fn offered_decisions(params: &Value) -> Option<Vec<String>> {
    let list = params.get("availableDecisions")?.as_array()?;
    Some(list.iter().filter_map(|decision| decision.as_str().map(str::to_string)).collect())
}

/// Le risposte che la card offre: consenti una volta, consenti per la sessione
/// (solo se il server la offre; per le modifiche ai file lo schema la prevede
/// sempre) e nega. Nega non e' mai tolto: `decline` e' valido anche quando
/// il server non lo elenca.
pub(super) fn card_options(kind: ApprovalKind, offered: Option<&[String]>) -> Vec<PermissionDecision> {
    let offers = |decision: &str| offered.is_none_or(|list| list.iter().any(|d| d.as_str() == decision));
    let mut options = Vec::new();
    if offers("accept") {
        options.push(PermissionDecision::Once);
    }
    let for_session = match (kind, offered) {
        (_, Some(list)) => list.iter().any(|d| d.as_str() == "acceptForSession"),
        (ApprovalKind::FileChange, None) => true,
        (ApprovalKind::Command, None) => false,
    };
    if for_session {
        options.push(PermissionDecision::Always);
    }
    options.push(PermissionDecision::Reject);
    options
}

/// La risposta JSON-RPC a una richiesta di approvazione.
pub(super) fn approval_result(decision: PermissionDecision) -> Value {
    let word = match decision {
        PermissionDecision::Once => "accept",
        PermissionDecision::Always => "acceptForSession",
        PermissionDecision::Reject => "decline",
    };
    json!({ "decision": word })
}
