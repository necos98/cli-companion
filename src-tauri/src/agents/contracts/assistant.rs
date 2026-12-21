//! Contratto della sessione dell'assistente: un processo dell'agente, senza terminale,
//! che risponde a domande in sequenza parlando a righe su stdin e stdout.
//!
//! L'integrazione prepara il comando e conduce il dialogo; processo, conversazione e
//! conferme restano del core (`assistant`). La sessione deve poter usare solo gli
//! strumenti elencati in `AssistantSetup`: niente shell, file, server MCP, hook o
//! istruzioni dell'utente e dei progetti. E deve dirlo la sessione vera, non il comando:
//! finche' non arriva `AssistantSignal::ToolsVerified` il core non esegue nessuno strumento.
//!
//! Gli strumenti arrivano al modello in uno dei due modi:
//! - dal server MCP dell'app (`<exe> --mcp`), che li esegue da solo;
//! - dal protocollo dell'agente: il dialogo emette `AssistantSignal::ToolCalled`, il core
//!   esegue e l'esito torna con `AssistantDialogue::tool_answer`.

use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

/// Uno strumento dell'assistente, come lo elenca il server MCP.
#[derive(Debug, Clone, PartialEq)]
pub struct AssistantToolSpec {
    pub name: String,
    /// In inglese: la legge il modello.
    pub description: String,
    /// JSON Schema degli argomenti.
    pub input_schema: Value,
}

/// Cio' che serve a preparare la sessione.
#[derive(Debug, Clone)]
pub struct AssistantSetup {
    /// L'eseguibile dell'app, col suo server MCP (`--mcp`).
    pub exe: String,
    pub tools: Vec<AssistantToolSpec>,
    /// Le istruzioni di sistema, in inglese.
    pub instructions: String,
    /// Cartella dell'app dove l'integrazione puo' scrivere i file della sessione.
    pub files_dir: PathBuf,
    /// La cartella vuota, solo dell'assistente, in cui gira il processo.
    pub work_dir: PathBuf,
}

impl AssistantSetup {
    pub fn tool_names(&self) -> Vec<String> {
        self.tools.iter().map(|tool| tool.name.clone()).collect()
    }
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
    /// La versione installata non sa aprire una sessione con i soli strumenti dell'assistente.
    Outdated,
}

/// Il modello chiama uno strumento che deve eseguire il core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantToolCall {
    /// Lo riconosce il dialogo che l'ha emessa.
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

/// Cosa dice una riga della sessione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistantSignal {
    /// Una riga da scrivere subito al processo: il protocollo aspetta una risposta.
    Send(String),
    /// La sessione e' pronta a ricevere la prima domanda.
    Ready,
    /// La sessione vede tutti e soli gli strumenti dell'assistente: prima di saperlo non se ne
    /// esegue nessuno.
    ToolsVerified,
    /// Solo per chi non passa dal server MCP.
    ToolCalled(AssistantToolCall),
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

impl AssistantSignal {
    /// Il verdetto sugli strumenti che la sessione dichiara di avere. `None`: elenco
    /// illeggibile, che vale come uno strumento di troppo.
    pub fn of_tools<S: AsRef<str>>(listed: Option<&[S]>, expected: &[String]) -> Self {
        let has = |name: &str| listed.is_some_and(|all| all.iter().any(|tool| tool.as_ref() == name));
        let known = |name: &str| expected.iter().any(|tool| tool == name);
        match listed {
            Some(all) if all.iter().all(|tool| known(tool.as_ref())) => {
                if expected.iter().all(|tool| has(tool)) {
                    Self::ToolsVerified
                } else {
                    Self::Trouble(AssistantTrouble::MissingTools)
                }
            }
            _ => Self::Trouble(AssistantTrouble::UnexpectedTools),
        }
    }
}

pub trait AssistantRuntime: Sync {
    /// Il comando della sessione. Scrive in `files_dir` cio' che gli serve. Sulla riga di
    /// comando non mette segreti: le credenziali stanno nell'ambiente, che decide il core.
    fn prepare(&self, setup: &AssistantSetup) -> Result<Command, String>;

    /// Il dialogo di una sessione nuova. Puro: nessun file, nessun processo.
    fn dialogue(&self, setup: &AssistantSetup) -> Box<dyn AssistantDialogue>;

    /// La versione rilevata sa fare da assistente. Si chiede solo quando la sessione non
    /// parte, per dire all'utente di aggiornare; `None`: versione illeggibile.
    fn supports(&self, _version: Option<&str>) -> bool {
        true
    }
}

/// Il dialogo con una sessione: ricorda cio' che il protocollo dell'agente chiede di
/// ripetere (id della conversazione, della risposta in corso). Una riga per messaggio.
pub trait AssistantDialogue: Send {
    /// Le righe da scrivere appena il processo parte; poi arriva `AssistantSignal::Ready`.
    fn opening(&mut self) -> Vec<String>;

    /// La riga con una domanda.
    fn question(&mut self, text: &str) -> String;

    /// La riga che interrompe la risposta in corso, lasciando viva la sessione. `None`: ora
    /// non si puo' ancora scrivere, e uscira' da `read` come `AssistantSignal::Send`.
    fn interrupt(&mut self) -> Option<String>;

    /// La riga con l'esito di `AssistantSignal::ToolCalled`; l'errore e' in inglese.
    fn tool_answer(&mut self, _call: &str, _outcome: Result<&str, &str>) -> Option<String> {
        None
    }

    /// Le righe che, prima di chiudere, tolgono cio' che l'agente ha salvato della conversazione.
    fn farewell(&mut self) -> Vec<String> {
        Vec::new()
    }

    /// Traduce una riga dello stdout. Una riga che non si riconosce non dice nulla.
    fn read(&mut self, line: &str) -> Vec<AssistantSignal>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_set_of_tools_is_verified() {
        let expected = ["a".to_string(), "b".to_string()];
        let of = |listed: &[&str]| AssistantSignal::of_tools(Some(listed), &expected);
        assert_eq!(of(&["b", "a"]), AssistantSignal::ToolsVerified);
        assert_eq!(of(&["a"]), AssistantSignal::Trouble(AssistantTrouble::MissingTools));
        assert_eq!(of(&["a", "a"]), AssistantSignal::Trouble(AssistantTrouble::MissingTools));
        assert_eq!(of(&["a", "b", "shell"]), AssistantSignal::Trouble(AssistantTrouble::UnexpectedTools));
        let unreadable = AssistantSignal::of_tools::<String>(None, &expected);
        assert_eq!(unreadable, AssistantSignal::Trouble(AssistantTrouble::UnexpectedTools));
    }
}
