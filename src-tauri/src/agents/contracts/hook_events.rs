//! Contratto degli eventi hook: come l'agente avvisa l'app (sessione avviata,
//! finita, in attesa di una risposta) e che dettagli porta con se'.

use super::tool_calls::ToolCallMark;
use crate::chat::{QuestionReply, QuestionRequest};
use serde::{Deserialize, Serialize};

/// Evento che l'hook dell'agente segnala con `cli-companion --notify <evento> <agente>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookEventKind {
    SessionStart,
    Finished,
    SessionEnd,
    NeedsInput,
    PermissionRequest,
    /// Lo strumento che sta per partire, o chi lo serve, chiede qualcosa all'utente.
    Question,
}

impl HookEventKind {
    /// Tutti i tipi, per le suite di conformita' e di protocollo.
    #[cfg(test)]
    pub const ALL: [HookEventKind; 6] = [
        HookEventKind::SessionStart,
        HookEventKind::Finished,
        HookEventKind::SessionEnd,
        HookEventKind::NeedsInput,
        HookEventKind::PermissionRequest,
        HookEventKind::Question,
    ];
}

/// Cosa aspetta l'agente quando segnala `needs-input`, in forma neutra: ogni
/// integrazione traduce in uno di questi i propri tipi di notifica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitKind {
    /// Un permesso per un tool: la sessione e' ferma su un dialogo.
    Permission,
    /// Turno finito, la sessione aspetta da tempo un nuovo messaggio: non e'
    /// ferma su un dialogo.
    Idle,
    /// Una domanda posta all'utente (una scelta, un modulo).
    Question,
    /// Un'attesa che l'integrazione non sa classificare.
    Other,
}

impl WaitKind {
    /// Tutti i tipi, per le suite di conformita' e di protocollo.
    #[cfg(test)]
    pub const ALL: [WaitKind; 4] = [WaitKind::Permission, WaitKind::Idle, WaitKind::Question, WaitKind::Other];
}

/// Dettagli di un evento in forma neutra, indipendente dall'agente. Ogni
/// campo e' opzionale: l'agente fornisce quelli che conosce.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookEvent {
    pub agent_session_id: Option<String>,
    /// Solo `needs-input`: cosa aspetta l'agente. Anche un `permission-request` puo'
    /// dire `Question`: lo strumento chiede qualcosa all'utente, non un permesso.
    pub wait: Option<WaitKind>,
    pub message: Option<String>,
    /// La sessione sta gia' proseguendo dopo uno stop bloccato.
    pub already_continuing: Option<bool>,
    /// Lavori in background ancora attivi.
    pub background_work: Option<u32>,
    pub start_source: Option<String>,
    pub end_reason: Option<String>,
    pub transcript_path: Option<String>,
    pub tool_name: Option<String>,
    /// Riassunto breve dell'input del tool (comando, path, URL).
    pub tool_summary: Option<String>,
    /// Il riassunto dice tutto cio' che il tool fara', senza tagli ne' parti omesse:
    /// chi lo legge lontano dal PC puo' decidere. Nel dubbio `false`.
    pub tool_summary_complete: bool,
    /// Solo `question`: cosa chiede, se si puo' mostrare e rispondere dalla chat
    /// (`chat::check_request`). Assente = lo chiede il terminale dell'agente.
    pub question: Option<QuestionRequest>,
    /// Solo `permission-request` e `question`: la chiamata che aspetta l'utente, se l'agente
    /// la sa riconoscere negli altri hook (`HookEvents::call_mark`).
    pub call: Option<ToolCallMark>,
}

/// Decisione dell'utente su una richiesta di permesso, in forma neutra: viaggia
/// nella risposta del canale e ogni integrazione la traduce nel formato del suo
/// hook (`HookEvents::permission_output`). Niente "consenti sempre": vale per
/// questa richiesta soltanto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "behavior", rename_all = "kebab-case")]
pub enum PermissionVerdict {
    Allow,
    /// `message` spiega all'agente perche' non puo' procedere.
    Deny {
        message: String,
    },
}

/// Lettura degli eventi hook dell'agente.
pub trait HookEvents: Sync {
    /// Normalizza lo stdin grezzo dell'hook. Tollerante: un input malformato
    /// da' un evento senza dettagli, mai un errore.
    fn normalize(&self, kind: HookEventKind, raw: &str) -> HookEvent;

    /// La chiamata a uno strumento che un hook della chat (`--notify chat`) dice cominciata o
    /// finita, anche quando non ha un frame da mostrare: e' la prova che un suo dialogo non
    /// aspetta piu'. `None` (il default) = l'hook non riguarda una chiamata, o l'agente non
    /// le sa riconoscere.
    fn call_mark(&self, _raw: &str) -> Option<ToolCallMark> {
        None
    }

    /// Riga da scrivere su stdout dell'hook di fine turno perche' l'agente
    /// prosegua invece di fermarsi.
    fn stop_block_output(&self, reason: &str) -> String;

    /// Riga da scrivere su stdout dell'hook di richiesta di permesso perche'
    /// l'agente applichi la decisione presa nell'app. `None` (il default) =
    /// l'hook dell'agente non sa ricevere una decisione: chiede nel terminale.
    fn permission_output(&self, _verdict: &PermissionVerdict) -> Option<String> {
        None
    }

    /// Riga da scrivere su stdout dell'hook di una domanda perche' l'agente riceva la
    /// risposta data nell'app. `raw` e' lo stdin dello stesso hook: la risposta si lega
    /// alla richiesta originale dell'agente, senza fidarsi di cio' che torna dal canale.
    /// Risponde solo alla domanda: non deve concedere altro ne' scavalcare le regole di
    /// permesso dell'utente. `None` (il default) = l'agente chiede nel terminale.
    fn question_output(&self, _raw: &str, _reply: &QuestionReply) -> Option<String> {
        None
    }
}
