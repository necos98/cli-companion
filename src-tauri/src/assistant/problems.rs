//! I problemi della sessione nelle parole dell'utente.

use super::events::AssistantProblem;
use crate::agents::AssistantTrouble;
use chrono::{DateTime, Local};

/// Cosa e' successo e come ripartire. `agent`: il nome dell'agente.
pub fn explain(problem: AssistantProblem, agent: &str) -> String {
    match problem {
        AssistantProblem::Unsupported => {
            "Nessun agente attivo sa fare da assistente. Attivane uno che lo sa fare in Impostazioni › Agenti.".into()
        }
        AssistantProblem::NotInstalled => format!("{agent} non è installato su questo PC. Installalo, poi riprova."),
        AssistantProblem::Outdated => {
            format!("La versione di {agent} installata non sa fare da assistente. Aggiorna {agent}, poi riprova.")
        }
        AssistantProblem::SignedOut => {
            format!("L'accesso a {agent} è scaduto. Apri una sua sessione, accedi di nuovo e poi riprova.")
        }
        AssistantProblem::LimitReached => format!("Il piano di {agent} ha raggiunto il limite. Riprova più tardi."),
        AssistantProblem::ServiceUnavailable => {
            format!("Il servizio di {agent} non risponde. Controlla la connessione e riprova.")
        }
        AssistantProblem::Tools => format!(
            "{agent} non ha aperto la sessione con i soli strumenti dell'assistente, quindi l'ho chiusa. Aggiorna \
             {agent} e riprova."
        ),
        AssistantProblem::Stopped => "L'assistente si è fermato prima di rispondere. Riprova.".into(),
    }
}

pub fn of(trouble: &AssistantTrouble, agent: &str) -> (AssistantProblem, String) {
    let problem = match trouble {
        AssistantTrouble::SignedOut => AssistantProblem::SignedOut,
        AssistantTrouble::LimitReached { .. } => AssistantProblem::LimitReached,
        AssistantTrouble::ServiceUnavailable => AssistantProblem::ServiceUnavailable,
        AssistantTrouble::Outdated => AssistantProblem::Outdated,
        AssistantTrouble::MissingTools | AssistantTrouble::UnexpectedTools => AssistantProblem::Tools,
    };
    let text = match trouble {
        AssistantTrouble::LimitReached { resets_at: Some(at) } => back_at(*at, agent),
        _ => None,
    };
    (problem, text.unwrap_or_else(|| explain(problem, agent)))
}

fn back_at(resets_at: i64, agent: &str) -> Option<String> {
    let at = DateTime::from_timestamp(resets_at, 0)?.with_timezone(&Local);
    Some(format!("Il piano di {agent} ha raggiunto il limite. Torna disponibile il {}.", at.format("%d/%m alle %H:%M")))
}
