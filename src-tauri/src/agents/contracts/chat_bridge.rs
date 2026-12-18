//! Contratto della chat: la sessione di un tab mostrata come conversazione.
//! L'adattatore traduce la sorgente dell'agente (hook, trascrizione, server
//! locale) in `ChatEvent`; il core li normalizza e li inoltra al frontend.

use super::{Effort, PermissionMode};
use crate::chat::{ChatCommand, ChatEvent, ChatFeatures, ChatItem, OutgoingMessage};
use crate::platform::Target;
use serde_json::Value;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// Il terminale del tab, offerto dal core all'adattatore: l'adattatore decide
/// cosa scrivere, il core sa solo dove. Si puo' chiamare da qualunque thread.
pub trait TerminalInput: Send + Sync {
    /// Scrive `data` nel terminale come se l'utente lo digitasse.
    fn write(&self, data: &[u8]) -> Result<(), String>;

    /// Scrive `data` dopo `delay`, da un altro thread (es. l'Invio dopo un
    /// incolla). Non blocca; un errore di scrittura si logga.
    fn write_after(&self, delay: Duration, data: Vec<u8>);
}

/// Contesto del tab la cui sessione e' mostrata come chat.
#[derive(Clone)]
pub struct ChatContext {
    pub tab_id: String,
    pub target: Target,
    /// Transcript della sessione, come path visto dall'agente, se un hook del
    /// tab l'ha gia' indicato (`NotifyPayload::transcript_path`).
    pub transcript_path: Option<String>,
    /// Il terminale del tab.
    pub terminal: Arc<dyn TerminalInput>,
}

impl fmt::Debug for ChatContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatContext")
            .field("tab_id", &self.tab_id)
            .field("target", &self.target)
            .field("transcript_path", &self.transcript_path)
            .finish_non_exhaustive()
    }
}

/// Il terminale di un tab che sta per aprirsi (`ChatBridge::prepare_launch`).
#[derive(Clone)]
pub struct LaunchContext {
    pub tab_id: String,
    pub target: Target,
    /// Cartella di partenza del terminale, nel formato del target.
    pub dir: String,
    /// L'ambiente che avra' il terminale: colori, identita' e segreto della
    /// sessione, variabili chieste dall'integrazione. Un processo di supporto
    /// lo eredita, cosi' vede cio' che vede l'agente. Contiene un segreto: mai
    /// nei log.
    pub env: Vec<(String, String)>,
}

impl fmt::Debug for LaunchContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaunchContext")
            .field("tab_id", &self.tab_id)
            .field("target", &self.target)
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

/// Dove l'adattatore invia gli eventi. Si puo' clonare e chiamare da qualunque
/// thread.
#[derive(Clone)]
pub struct ChatSink(Arc<dyn Fn(ChatEvent) + Send + Sync>);

impl ChatSink {
    pub fn new(f: impl Fn(ChatEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }

    pub fn emit(&self, event: ChatEvent) {
        (self.0)(event);
    }
}

impl fmt::Debug for ChatSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChatSink")
    }
}

/// fase 4a: chat. Cosa una sessione aperta sa cambiare dal composer: `None` =
/// si cambia dalla chat; `Some(motivo)` = no, e il composer mostra il
/// controllo disattivato con il motivo (vuoto = il core scrive quello generico,
/// "<agente> sceglie ... all'avvio della sessione").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveControls {
    pub model: Option<&'static str>,
    pub effort: Option<&'static str>,
    pub mode: Option<&'static str>,
}

impl LiveControls {
    /// Niente si cambia a sessione aperta, con i motivi generici.
    pub const FIXED: Self = Self { model: Some(""), effort: Some(""), mode: Some("") };
}

/// Messaggio di una sessione che non sa applicare un controllo.
pub const CONTROL_UNSUPPORTED: &str = "L'agente non permette di cambiarlo dalla chat";

/// Il canale del processo ponte (`cli-companion --chat-bridge <agente>`) verso
/// l'app: spedisce un frame alla chat del tab, come `--notify chat`, con il
/// segreto del tab. Il core lo costruisce, l'adattatore decide cosa spedire.
pub trait ChatUplink {
    /// Spedisce `frame` e aspetta che l'app l'abbia elaborato (o un timeout
    /// breve). `Err` = app non raggiungibile.
    fn send(&self, frame: Value) -> Result<(), String>;
}

/// Apertura della chat di un tab.
pub trait ChatBridge: Sync {
    /// Cosa sa fare la chat di questo agente. Stabile e pura.
    fn features(&self) -> ChatFeatures;

    /// Lato `cli-companion --notify chat`: riduce lo stdin grezzo di un hook a
    /// un frame compatto da spedire all'app, con ogni campo gia' limitato
    /// (la riga sul canale ha un tetto). `None` = niente da spedire. Pura e
    /// tollerante: uno stdin malformato da' `None`, mai un errore.
    fn hook_frame(&self, raw: &str) -> Option<Value>;

    /// Apre la sorgente della chat di un tab: gli eventi vanno a `sink`.
    /// Puo' bloccare (processo, rete): il core la chiama fuori dal main thread.
    fn open(&self, ctx: ChatContext, sink: ChatSink) -> Result<Box<dyn ChatSession>, String>;

    /// fase 4a: chat. Cosa la sessione aperta sa cambiare dal composer (modello,
    /// ragionamento, modalita'). Di base nulla.
    fn live_controls(&self) -> LiveControls {
        LiveControls::FIXED
    }

    /// fase 4a: chat. La modalita' di permesso con cui partono i tab interattivi
    /// (non i worker, che hanno quella del workspace), se l'agente la fissa.
    fn interactive_mode(&self) -> Option<PermissionMode> {
        None
    }

    /// Il terminale del tab sta per aprirsi: l'agente puo' avviare un processo
    /// di supporto da cui la chat legge la sessione (es. un server locale a cui
    /// si collega anche l'agente nel terminale) e chiedere variabili d'ambiente
    /// per il terminale (es. la password di quel server). Non deve aspettare
    /// che il processo sia pronto: il terminale non puo' aprirsi dopo. Un errore
    /// non ferma il terminale (parte senza chat; `open` riporta il motivo).
    /// I nomi delle variabili devono passare `is_valid_env_name` (niente prefisso
    /// `CLI_COMPANION_`, niente nomi riservati) e i valori `is_valid_env_value`:
    /// il core non mette nella shell le altre, ferma cio' che l'agente ha avviato
    /// e fa partire il tab senza chat (riga invariata). Di base niente.
    fn prepare_launch(&self, _ctx: &LaunchContext) -> Result<Vec<(String, String)>, String> {
        Ok(Vec::new())
    }

    /// La riga che il terminale sta per eseguire per l'agente, come l'ha scelta
    /// l'utente (anche quella salvata per il ripristino): l'agente la riscrive
    /// perche' usi cio' che `prepare_launch` ha avviato. Puo' bloccare a lungo
    /// (attende il processo). Una riga che non sa riscrivere torna com'e'; un
    /// errore la lascia invariata (il core non blocca il lancio). Di base com'e'.
    fn launch_command(&self, _tab_id: &str, command: &str) -> Result<String, String> {
        Ok(command.to_string())
    }

    /// Il terminale del tab e' finito (o l'app esce): ferma cio' che
    /// `prepare_launch` ha avviato. Idempotente, mai un errore.
    fn release_launch(&self, _tab_id: &str) {}

    /// Corpo del processo ponte `cli-companion --chat-bridge <agente>`, per gli
    /// agenti la cui sessione esce verso l'app da un processo che resta vivo
    /// (stdin/stdout verso l'agente). Ritorna quando l'agente chiude lo stdin.
    /// Il predefinito: nessun ponte.
    fn relay(&self, _uplink: &dyn ChatUplink) -> Result<(), String> {
        Err("questo agente non usa un processo ponte per la chat".to_string())
    }
}

/// Una chat aperta. Chi la tiene e' l'hub, che chiama i metodi fuori dal main
/// thread e mai sotto un suo lock.
pub trait ChatSession: Send + Sync {
    /// Lo stato attuale della conversazione.
    fn snapshot(&self) -> Result<Vec<ChatItem>, String>;

    /// Whether a newly launched session can accept the first message.
    fn ready_to_send(&self) -> bool {
        true
    }

    /// Esegue un comando dell'utente.
    fn send(&self, command: ChatCommand) -> Result<(), String>;

    /// fase 4a: chat. Un messaggio dell'utente con i suoi allegati, gia' nella
    /// cartella della sessione. Di base i percorsi (nella forma dell'ambiente
    /// dell'agente) vanno in fondo al testo e l'agente li legge con i suoi
    /// strumenti; un adattatore che passa le immagini all'agente in modo nativo
    /// la sostituisce.
    fn send_message(&self, message: OutgoingMessage) -> Result<(), String> {
        self.send(ChatCommand::Send { text: message.text_with_paths() })
    }

    /// fase 4a: chat. Cambia il modello della sessione (gia' validato con il
    /// `ModelCatalog` dell'agente). Solo se `live_controls().model` e' `None`.
    fn set_model(&self, _model: &str) -> Result<(), String> {
        Err(CONTROL_UNSUPPORTED.to_string())
    }

    /// fase 4a: chat. Cambia il ragionamento della sessione (uno dei livelli
    /// dell'agente). Solo se `live_controls().effort` e' `None`.
    fn set_effort(&self, _effort: Effort) -> Result<(), String> {
        Err(CONTROL_UNSUPPORTED.to_string())
    }

    /// fase 4a: chat. Cambia la modalita' di permesso della sessione. Solo se
    /// `live_controls().mode` e' `None`.
    fn set_mode(&self, _mode: PermissionMode) -> Result<(), String> {
        Err(CONTROL_UNSUPPORTED.to_string())
    }

    /// Un frame arrivato da un hook del tab (prodotto da `hook_frame`, gia'
    /// autenticato dal canale). Puo' arrivare da thread diversi e in ordine
    /// diverso da quello degli hook; non deve bloccare a lungo. Un frame
    /// incomprensibile si ignora.
    fn on_frame(&self, frame: &Value);

    /// Un hook del tab ha indicato il transcript della sessione: l'adattatore
    /// puo' rileggerlo se la chat si e' aperta prima di conoscerlo (es. un tab
    /// ripristinato che riparte con `--resume`). Di base non fa nulla.
    fn on_transcript(&self, _path: &str) {}

    /// La chiamata `call` (`ToolCallMark::id`) ha gia' un esito nella storia della sessione?
    /// Serve per le risposte che nessun hook segnala, come un rifiuto dato nel terminale.
    /// Puo' leggere un file. Nel dubbio `false`: il suo dialogo resta aperto.
    fn has_outcome(&self, _call: &str) -> bool {
        false
    }

    /// Chiude la sorgente. Idempotente.
    fn close(&self);
}
