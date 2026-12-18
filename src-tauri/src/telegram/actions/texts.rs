//! I testi dei messaggi con cui si decide da Telegram e dei loro esiti (puri).

use super::action::ProposalChoice;
use crate::automation::AnswerError;
use crate::board::{Proposal, SettingsProposalView, TaskKind, TaskSpec, TaskStatus};
use crate::telegram::message::{Message, Span};
use crate::telegram::texts::{heading, title, QUESTION_SHOWN_MAX};
use crate::validate::clip_with_ellipsis;
use serde_json::Value;
use Span::{Bold, Text};

/// Task mostrati per intero nel dettaglio di una proposta.
const DETAILED_TASKS_MAX: usize = 10;
/// Caratteri della specifica di un task mostrati nel dettaglio.
const SPEC_SHOWN_MAX: usize = 1_500;
const REASON_MAX: usize = 600;
/// Righe e caratteri per valore di un confronto fra impostazioni.
const CHANGES_MAX: usize = 30;
const VALUE_MAX: usize = 200;
/// Caratteri della risposta ripetuti nella conferma.
const ANSWER_SHOWN_MAX: usize = 200;

// --- domande ---

pub fn write_the_answer(task: &str) -> Message {
    Message::new()
        .line(&[Text("✍️ Scrivi qui la risposta per "), Bold(&title(task))])
        .text("Il tuo prossimo messaggio arriva al worker così com'è. Hai 10 minuti.")
}

pub fn answer_window_closed() -> Message {
    Message::new()
        .text("È passato troppo tempo da quando hai scelto di rispondere. Usa /attesa per riaprire la domanda.")
}

pub fn answered(workspace: &str, task: &str, answer: &str) -> Message {
    heading("✅ Risposta inviata", workspace).text(&title(task)).blank().paragraphs(answer, ANSWER_SHOWN_MAX)
}

pub fn text_dropped() -> Message {
    Message::new().text("Va bene, non ho inviato il messaggio a nessuno.")
}

pub fn question_closed() -> Message {
    Message::new().text("La domanda non è più aperta: è già stata gestita altrove. Non ho inviato nulla.")
}

pub fn answer_not_submitted() -> Message {
    Message::new()
        .text("⚠️ Non ho inviato la risposta: mentre la scrivevo il worker ha chiesto altro o qualcuno ha risposto dal PC.")
        .text("Il testo può essere rimasto nel suo terminale: controllalo dal PC.")
}

pub fn answer_refused(error: &AnswerError, workspace: &str, task: &str, question: &str) -> Message {
    let reason = match error {
        AnswerError::NotWaiting => {
            "Il worker non aspetta ancora questa risposta: sta finendo il turno o chiede un permesso. Riprova fra poco."
        }
        AnswerError::Empty => "La risposta è vuota.",
        AnswerError::TooLong => "La risposta è troppo lunga.",
        AnswerError::InProgress => "Un'altra risposta è già in consegna.",
        AnswerError::Closed | AnswerError::NotSubmitted | AnswerError::Terminal(_) => {
            "Il terminale del worker non accetta la risposta: controllalo dal PC."
        }
    };
    heading("⚠️ Risposta non inviata", workspace)
        .text(reason)
        .blank()
        .line(&[Bold(&title(task))])
        .paragraphs(question, QUESTION_SHOWN_MAX)
}

// --- proposte di task ---

pub fn proposal_details(workspace: &str, proposal: &Proposal) -> Message {
    let count = proposal.tasks.len();
    let message = heading("📥 Proposta di task", workspace).text(&format!("Task proposti: {count}"));
    let message = proposal.tasks.iter().take(DETAILED_TASKS_MAX).fold(message, task_details);
    if count > DETAILED_TASKS_MAX {
        return message.blank().text("… gli altri task si leggono nell'app; la decisione vale per tutti.");
    }
    message
}

fn task_details(message: Message, task: &TaskSpec) -> Message {
    let kind = match task.kind {
        TaskKind::Work => None,
        TaskKind::Review => Some("revisione".to_string()),
        TaskKind::Plan => Some("pianificazione".to_string()),
    };
    let facts: Vec<String> = [
        kind,
        task.repo.as_ref().map(|repo| format!("repository {repo}")),
        task.bot.as_ref().map(|bot| format!("Bot {bot}")),
        task.agent.as_ref().map(|agent| format!("agente {agent}")),
        (!task.depends_on.is_empty()).then(|| format!("dopo {}", task.depends_on.join(", "))),
    ]
    .into_iter()
    .flatten()
    .collect();
    let message = message.blank().line(&[Text("• "), Bold(&title(&task.title))]);
    let message = if facts.is_empty() { message } else { message.text(&facts.join(" · ")) };
    let message = message.paragraphs(&task.task, SPEC_SHOWN_MAX);
    if task.task.trim().chars().count() > SPEC_SHOWN_MAX {
        return message.text("(testo accorciato: quello completo è nell'app)");
    }
    message
}

pub fn proposal_decided(workspace: &str, proposal: &Proposal, choice: ProposalChoice) -> Message {
    let headline = match choice {
        ProposalChoice::Accept => "✅ Proposta accettata",
        ProposalChoice::AcceptStandby => "⏸ Proposta accettata in stand-by",
        ProposalChoice::Discard => "🗑 Proposta scartata",
    };
    let shown = proposal.tasks.iter().take(DETAILED_TASKS_MAX);
    shown.fold(heading(headline, workspace), |m, task| m.text(&format!("• {}", title(&task.title))))
}

pub fn already_decided() -> Message {
    Message::new().text("La proposta non c'è più: è già stata decisa altrove. Non ho fatto nulla.")
}

pub fn changed_meanwhile() -> Message {
    Message::new().text("⚠️ È cambiata da quando l'hai letta, quindi non ho fatto nulla. Ecco com'è adesso:")
}

// --- proposte di impostazioni ---

/// Le modifiche di una proposta, riga per riga.
pub struct SettingsChanges {
    pub lines: Vec<String>,
    /// Ogni modifica si legge per intero.
    pub complete: bool,
}

/// Il confronto fra i valori attuali e quelli proposti.
pub fn settings_changes(proposal: &SettingsProposalView) -> SettingsChanges {
    let as_json = |patch: &crate::workspaces::SettingsPatch| serde_json::to_value(patch).unwrap_or(Value::Null);
    let (proposed, current) = (as_json(&proposal.proposal.patch), as_json(&proposal.current));
    let mut changes = SettingsChanges { lines: Vec::new(), complete: true };
    compare("", &proposed, &current, &mut changes);
    if changes.lines.len() > CHANGES_MAX {
        changes.lines.truncate(CHANGES_MAX);
        changes.complete = false;
    }
    changes
}

fn compare(path: &str, proposed: &Value, current: &Value, changes: &mut SettingsChanges) {
    match proposed.as_object().filter(|fields| !fields.is_empty()) {
        Some(fields) => {
            for (name, value) in fields {
                let path = if path.is_empty() { name.clone() } else { format!("{path}.{name}") };
                compare(&path, value, &current[name.as_str()], changes);
            }
        }
        None => {
            let (before, after) = (current.to_string(), proposed.to_string());
            changes.complete &= [&before, &after].iter().all(|v| v.chars().count() <= VALUE_MAX);
            let (before, after) = (clip_with_ellipsis(&before, VALUE_MAX), clip_with_ellipsis(&after, VALUE_MAX));
            changes.lines.push(format!("{path}: {before} → {after}"));
        }
    }
}

pub fn settings_details(
    workspace: &str,
    proposal: &SettingsProposalView,
    changes: &SettingsChanges,
    acceptable: bool,
) -> Message {
    let message = heading("📥 Modifiche alle impostazioni", workspace)
        .paragraphs(&proposal.proposal.reason, REASON_MAX)
        .blank()
        .line(&[Bold("Da → a")]);
    let message = changes.lines.iter().fold(message, |m, line| m.text(line));
    if acceptable {
        return message;
    }
    let why = if changes.complete {
        "🔒 Tocca permessi, regole o comandi: da qui puoi solo scartarla. Per approvarla apri l'app."
    } else {
        "🔒 Le modifiche non stanno tutte in questo messaggio: da qui puoi solo scartarla. Per approvarla apri l'app."
    };
    message.blank().text(why)
}

pub fn settings_decided(workspace: &str, accepted: bool) -> Message {
    let headline = if accepted { "✅ Impostazioni approvate" } else { "🗑 Modifiche alle impostazioni scartate" };
    heading(headline, workspace)
}

// --- task e code ---

pub fn confirm_stop(workspace: &str, task: &str) -> Message {
    heading("⏹ Fermare il task?", workspace)
        .text(&title(task))
        .blank()
        .text("Il suo terminale si chiude e il lavoro in corso si interrompe. Potrai riprovarlo. Hai 2 minuti.")
}

pub fn not_stopped() -> Message {
    Message::new().text("Va bene, il task continua.")
}

pub fn task_acted(workspace: &str, task: &str, stopped: bool) -> Message {
    heading(if stopped { "⏹ Task fermato" } else { "🔁 Task rimesso in coda" }, workspace).text(&title(task))
}

pub fn task_changed(workspace: &str, task: &str, status: TaskStatus) -> Message {
    let now = match status {
        TaskStatus::Queued => "in coda",
        TaskStatus::Standby => "in stand-by",
        TaskStatus::Running => "in corso",
        TaskStatus::Done => "finito",
        TaskStatus::Failed => "fallito",
    };
    heading("Non ho fatto nulla", workspace)
        .text(&title(task))
        .text(&format!("Nel frattempo il task è cambiato: adesso è {now}."))
}

pub fn task_gone() -> Message {
    Message::new().text("Il task non c'è più: non ho fatto nulla.")
}

pub fn queue_paused(workspace: &str, paused: bool) -> Message {
    if paused {
        heading("⏸ Coda in pausa", workspace).text("I task in corso continuano, non ne partono di nuovi.")
    } else {
        heading("▶️ Coda ripresa", workspace)
    }
}

pub fn queue_already(workspace: &str, paused: bool) -> Message {
    let now = if paused { "già in pausa" } else { "già attiva" };
    heading("Non ho fatto nulla", workspace).text(&format!("La coda è {now}."))
}

pub fn workspace_gone() -> Message {
    Message::new().text("Il workspace non c'è più: non ho fatto nulla.")
}

pub fn nothing_waiting() -> Message {
    Message::new().text("Nessuna domanda o proposta da decidere da qui. Le proposte del Progetto si decidono nell'app.")
}

/// Il motivo resta nel log del PC: puo' nominare file e percorsi.
pub fn refused() -> Message {
    Message::new().text("⚠️ L'app non ha potuto farlo: apri cli-companion sul PC per vedere perché.")
}
