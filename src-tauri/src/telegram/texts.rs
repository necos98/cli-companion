//! I testi in italiano che il bot scrive (puri). Dei dati dell'app escono solo nome
//! del workspace, titoli e una sintesi breve.

use super::alerts::Alert;
use super::message::{Message, Span};
use super::overview::WorkspaceOverview;
use super::pairing::PAIRING_TTL_MS;
use crate::validate::clip_with_ellipsis;
use Span::{Bold, Text};

pub const NAME_MAX: usize = 60;
const TITLE_MAX: usize = 120;
const SUMMARY_MAX: usize = 300;
/// Una domanda si legge per intero (`board::QUESTION_MAX`): da qui si risponde.
pub const QUESTION_SHOWN_MAX: usize = 2_000;
/// Titoli elencati in una proposta.
const PROPOSED_TITLES_MAX: usize = 5;

const NO_WORKSPACES: &str = "Nessun workspace: aggiungine uno nell'app.";

pub fn title(text: &str) -> String {
    clip_with_ellipsis(text.trim(), TITLE_MAX)
}

/// `1 task`, `3 task`; `1 proposta`, `2 proposte`.
fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

// --- avvisi ---

/// Un permesso in attesa quando i permessi si possono decidere da qui: la richiesta, se
/// l'agente accetta la risposta, arriva subito dopo con i suoi pulsanti.
pub fn permission_waiting(workspace: &str, task: &str) -> Message {
    heading("🔐 Permesso in attesa", workspace)
        .text(&title(task))
        .blank()
        .text("Se si può decidere da qui arriva un messaggio con i pulsanti; altrimenti rispondi dal PC.")
}

pub fn alert(workspace: &str, alert: &Alert) -> Message {
    let (headline, subject, detail) = match alert {
        Alert::TaskDone { title, summary } => ("✅ Task finito", *title, *summary),
        Alert::TaskFailed { title, reason } => ("❌ Task fallito", *title, *reason),
        Alert::Question { title: task, text } => {
            let message = heading("❓ Un worker ha una domanda", workspace).text(&title(task));
            return message.blank().paragraphs(text, QUESTION_SHOWN_MAX);
        }
        Alert::Permission { title } => ("🔐 Permesso in attesa", *title, "Rispondi dall'app."),
        Alert::Stopped { title } => ("✋ Un worker si è fermato e ti aspetta", *title, "Rispondi dall'app."),
        Alert::Proposal { titles } => return proposal(workspace, titles),
        Alert::SettingsProposal { reason } => ("📥 Nuova proposta", "Modifiche alle impostazioni", *reason),
        Alert::ProjectProposal { reason } => ("📥 Nuova proposta", "Modifiche al Progetto", *reason),
    };
    let message = heading(headline, workspace).text(&title(subject));
    if detail.trim().is_empty() {
        message
    } else {
        message.blank().text(&clip_with_ellipsis(detail.trim(), SUMMARY_MAX))
    }
}

pub fn heading(headline: &str, workspace: &str) -> Message {
    Message::new().line(&[Bold(headline), Text(" · "), Text(&clip_with_ellipsis(workspace, NAME_MAX))])
}

fn proposal(workspace: &str, titles: &[&str]) -> Message {
    let count = format!("{} task da decidere:", titles.len());
    let message = heading("📥 Nuova proposta", workspace).text(&count);
    let message = titles.iter().take(PROPOSED_TITLES_MAX).fold(message, |m, t| m.text(&format!("• {}", title(t))));
    match titles.len().saturating_sub(PROPOSED_TITLES_MAX) {
        0 => message,
        more => message.text(&format!("… e {}", counted(more, "altro", "altri"))),
    }
}

// --- risposte ai comandi ---

pub fn help() -> Message {
    with_help(Message::new())
}

fn with_help(message: Message) -> Message {
    message
        .line(&[Bold("Cosa puoi chiedere")])
        .text("/stato: cosa succede adesso in tutti i workspace")
        .text("/workspace: l'elenco dei workspace")
        .text("/coda: i task in corso e in attesa, con i pulsanti per fermarli, riprovarli o mettere in pausa")
        .text("/attesa: le domande e le proposte che aspettano te")
        .text("/sessioni: le sessioni aperte a cui scrivere, se hai acceso la chat nell'app; poi /ferma ed /esci")
        .text("/aiuto: questo messaggio")
        .blank()
        .text("Rispondo solo mentre cli-companion è aperto e il PC è acceso.")
}

pub fn unknown_command() -> Message {
    Message::new().text("Non conosco questo comando. Prova /stato, /workspace, /coda, /attesa, /sessioni o /aiuto.")
}

pub fn stale_command() -> Message {
    Message::new()
        .text("Il messaggio mi è arrivato con più di 2 minuti di ritardo e non l'ho eseguito. Mandalo di nuovo.")
}

pub fn status(workspaces: &[WorkspaceOverview]) -> Message {
    let sum = |count: fn(&WorkspaceOverview) -> usize| workspaces.iter().map(count).sum::<usize>();
    let message = Message::new()
        .line(&[Bold("Stato di cli-companion")])
        .text(&format!("In corso: {}", sum(|w| w.running.len())))
        .text(&format!("Aspettano te: {}", sum(|w| w.waiting.len())))
        .text(&format!("In coda: {}", sum(|w| w.queued.len())))
        .text(&format!("Falliti: {}", sum(|w| w.failed)))
        .text(&format!("Proposte da decidere: {}", sum(|w| w.proposals)));
    let busy: Vec<&WorkspaceOverview> = workspaces.iter().filter(|w| !w.is_idle()).collect();
    if busy.is_empty() {
        return message.blank().text("Nessun workspace ha lavoro in corso o in attesa.");
    }
    busy.into_iter().fold(message.blank(), workspace_line)
}

pub fn workspaces(workspaces: &[WorkspaceOverview]) -> Message {
    if workspaces.is_empty() {
        return Message::new().text(NO_WORKSPACES);
    }
    let heading = Message::new().line(&[Bold("Workspace"), Text(&format!(" ({})", workspaces.len()))]);
    workspaces.iter().fold(heading, workspace_line)
}

fn workspace_line(message: Message, workspace: &WorkspaceOverview) -> Message {
    let counts = [
        (workspace.running.len(), "in corso", "in corso"),
        (workspace.waiting.len(), "aspetta te", "aspettano te"),
        (workspace.queued.len(), "in coda", "in coda"),
        (workspace.standby.len(), "in stand-by", "in stand-by"),
        (workspace.failed, "fallito", "falliti"),
        (workspace.proposals, "proposta", "proposte"),
    ];
    let mut facts: Vec<String> =
        counts.iter().filter(|(count, ..)| *count > 0).map(|(count, one, many)| counted(*count, one, many)).collect();
    if facts.is_empty() {
        facts.push("nessun task".to_string());
    }
    facts.extend(gate(workspace).map(str::to_string));
    message.line(&[Bold(&clip_with_ellipsis(&workspace.name, NAME_MAX)), Text(": "), Text(&facts.join(", "))])
}

/// Perche' la coda non avvia nuovi task.
fn gate(workspace: &WorkspaceOverview) -> Option<&'static str> {
    if workspace.paused {
        Some("coda in pausa")
    } else if workspace.off_hours {
        Some("fuori orario")
    } else {
        None
    }
}

pub fn queue(workspaces: &[WorkspaceOverview]) -> Message {
    let sections: Vec<(&WorkspaceOverview, Vec<String>)> =
        workspaces.iter().map(|w| (w, queue_lines(w))).filter(|(_, lines)| !lines.is_empty()).collect();
    if sections.is_empty() {
        return Message::new().text("La coda è vuota: nessun task in corso o in attesa.");
    }
    let heading = Message::new().line(&[Bold("Coda dei task")]);
    sections.into_iter().fold(heading, |message, (workspace, lines)| {
        let gate = gate(workspace).map(|why| format!(" ({why})")).unwrap_or_default();
        let name = clip_with_ellipsis(&workspace.name, NAME_MAX);
        lines.iter().fold(message.blank().line(&[Bold(&name), Text(&gate)]), |m, line| m.text(line))
    })
}

fn queue_lines(workspace: &WorkspaceOverview) -> Vec<String> {
    let groups = [
        ("▶ in corso", &workspace.running),
        ("✋ aspetta te", &workspace.waiting),
        ("• in coda", &workspace.queued),
        ("⏸ in stand-by", &workspace.standby),
    ];
    groups.iter().flat_map(|(label, titles)| titles.iter().map(move |t| format!("{label}: {}", title(t)))).collect()
}

// --- abbinamento ---

pub fn code_received() -> Message {
    let minutes = PAIRING_TTL_MS / 60_000;
    Message::new().text(&format!("Codice ricevuto. Conferma nell'app che sei tu: hai {minutes} minuti."))
}

pub fn linked() -> Message {
    with_help(Message::new().text("✅ Collegato: da qui ricevi gli avvisi di cli-companion.").blank())
}

pub fn test() -> Message {
    Message::new().text("🔔 Messaggio di prova da cli-companion: il collegamento funziona.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(message: &Message) -> String {
        message.parts().into_iter().map(|part| part.plain).collect::<Vec<_>>().join("\n---\n")
    }

    fn alfa() -> WorkspaceOverview {
        WorkspaceOverview {
            name: "Alfa".into(),
            paused: true,
            running: vec!["Login".into()],
            waiting: vec!["Menu".into()],
            queued: vec!["Ricerca".into(), "Filtri".into()],
            failed: 1,
            proposals: 1,
            ..WorkspaceOverview::default()
        }
    }

    fn beta() -> WorkspaceOverview {
        WorkspaceOverview { name: "Beta".into(), ..WorkspaceOverview::default() }
    }

    #[test]
    fn an_alert_says_what_where_and_a_short_summary() {
        let summary = "parola ".repeat(200);
        let message = alert("Alfa", &Alert::TaskDone { title: "Login", summary: &summary });
        let text = plain(&message);
        assert!(text.starts_with("✅ Task finito · Alfa\nLogin\n\nparola parola"));
        assert!(text.ends_with('…') && text.chars().count() < 400, "{}", text.chars().count());
        let bare = plain(&alert("Alfa", &Alert::TaskFailed { title: "Login", reason: "" }));
        assert_eq!(bare, "❌ Task fallito · Alfa\nLogin");
    }

    #[test]
    fn names_titles_and_summaries_cannot_inject_html() {
        let hostile = "<a href=\"x\">&</a>";
        let part = alert(hostile, &Alert::Question { title: hostile, text: hostile }).parts().remove(0);
        assert!(!part.html.contains("<a") && part.html.matches("&lt;a").count() == 3, "{}", part.html);
        let list = [WorkspaceOverview { name: hostile.into(), queued: vec![hostile.into()], ..beta() }];
        for message in [status(&list), workspaces(&list), queue(&list)] {
            assert!(message.parts().iter().all(|part| !part.html.contains("<a")));
        }
    }

    #[test]
    fn a_proposal_lists_a_few_titles() {
        let titles = ["1", "2", "3", "4", "5", "6"];
        let text = plain(&alert("Alfa", &Alert::Proposal { titles: titles.to_vec() }));
        assert_eq!(text, "📥 Nuova proposta · Alfa\n6 task da decidere:\n• 1\n• 2\n• 3\n• 4\n• 5\n… e 1 altro");
    }

    #[test]
    fn the_status_sums_up_and_lists_only_the_busy_workspaces() {
        let text = plain(&status(&[alfa(), beta()]));
        assert!(text.contains("In corso: 1\nAspettano te: 1\nIn coda: 2\nFalliti: 1\nProposte da decidere: 1"));
        assert!(text.ends_with("Alfa: 1 in corso, 1 aspetta te, 2 in coda, 1 fallito, 1 proposta, coda in pausa"));
        assert!(plain(&status(&[beta()])).ends_with("Nessun workspace ha lavoro in corso o in attesa."));
    }

    #[test]
    fn workspaces_and_queue_are_listed() {
        assert_eq!(plain(&workspaces(&[beta()])), "Workspace (1)\nBeta: nessun task");
        assert_eq!(plain(&workspaces(&[])), NO_WORKSPACES);
        let text = plain(&queue(&[beta(), alfa()]));
        assert!(!text.contains("Beta"));
        assert!(text.contains("Alfa (coda in pausa)\n▶ in corso: Login\n✋ aspetta te: Menu\n• in coda: Ricerca"));
        assert!(plain(&queue(&[beta()])).starts_with("La coda è vuota"));
    }

    #[test]
    fn a_long_queue_is_split_into_more_messages() {
        let queued = (0..120).map(|n| format!("{n} {}", "titolo ".repeat(12))).collect();
        let message = queue(&[WorkspaceOverview { queued, ..beta() }]);
        assert!(message.parts().len() > 1);
        assert_eq!(plain(&message).matches("• in coda").count(), 120);
    }
}
