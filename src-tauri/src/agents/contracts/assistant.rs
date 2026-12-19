//! Contratto della sessione dell'assistente: un processo dell'agente, senza terminale,
//! che risponde a domande in sequenza parlando a righe su stdin e stdout.
//!
//! L'integrazione prepara il comando e traduce le righe; processo, conversazione e
//! conferme restano del core (`assistant`). La sessione deve poter usare solo gli
//! strumenti MCP elencati in `AssistantSetup`: niente shell, file, altri server MCP,
//! hook o istruzioni dei progetti.

use std::path::PathBuf;
use std::process::Command;

/// Cio' che serve a preparare la sessione.
#[derive(Debug, Clone)]
pub struct AssistantSetup {
    /// L'eseguibile dell'app, col suo server MCP (`--mcp`).
    pub exe: String,
    /// I nomi degli strumenti dell'assistente, come li elenca il server MCP.
    pub tools: Vec<String>,
    /// Le istruzioni di sistema, in inglese.
    pub instructions: String,
    /// Cartella dell'app dove l'integrazione puo' scrivere i file della sessione.
    pub files_dir: PathBuf,
}

/// Perche' la sessione non ha risposto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantTrouble {
    /// Nessun accesso valido al servizio dell'agente.
    SignedOut,
    /// Il piano non ha piu' disponibilita'. `resets_at`: quando torna (secondi Unix), se noto.
    LimitReached { resets_at: Option<i64> },
    /// Il servizio e' sovraccarico o non raggiungibile.
    ServiceUnavailable,
    /// Gli strumenti dell'assistente non si sono collegati.
    MissingTools,
    /// La sessione vede uno strumento o un server che non e' dell'assistente: va chiusa.
    UnexpectedTools,
}

/// Cosa dice una riga della sessione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantSignal {
    /// La sessione e' pronta a ricevere la prima domanda.
    Ready,
    /// La sessione vede tutti e soli gli strumenti dell'assistente: prima di saperlo non se ne
    /// esegue nessuno.
    ToolsVerified,
    /// Comincia un blocco di testo della risposta.
    TextStarted,
    /// Un pezzo del blocco.
    Text(String),
    Trouble(AssistantTrouble),
    /// La risposta e' finita. `failed`: non per intero (errore o interruzione).
    TurnEnded {
        failed: bool,
    },
}

pub trait AssistantRuntime: Sync {
    /// Il comando della sessione. Scrive in `files_dir` cio' che gli serve. Sulla riga di
    /// comando non mette segreti: le credenziali stanno nell'ambiente, che decide il core.
    fn prepare(&self, setup: &AssistantSetup) -> Result<Command, String>;

    /// Le righe da scrivere appena il processo parte; poi arriva `AssistantSignal::Ready`.
    fn opening(&self) -> Vec<String>;

    /// La riga con una domanda.
    fn question(&self, text: &str) -> String;

    /// La riga che interrompe la risposta in corso, lasciando viva la sessione.
    fn interrupt(&self) -> String;

    /// Traduce una riga dello stdout; `tools` sono i nomi ammessi. Una riga che non si
    /// riconosce non dice nulla.
    fn read(&self, line: &str, tools: &[String]) -> Vec<AssistantSignal>;
}
