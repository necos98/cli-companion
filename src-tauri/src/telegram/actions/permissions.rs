//! I permessi trattenuti, visti da Telegram: il messaggio con cui si decide e, quando
//! la richiesta si chiude da qualunque parte, lo stesso messaggio con l'esito.

use super::action::{Action, Choice};
use super::offers::Draft;
use crate::chat::{HeldOutcome, HeldPermission, RemoteDecision};
use crate::telegram::message::{reorders_text, Message, Span};
use crate::telegram::port::Origin;
use crate::telegram::texts::heading;
use Span::{Bold, Code, Text};

const PERMISSION_HEADLINE: &str = "🔐 Permesso richiesto";

/// Un permesso annunciato, finche' il suo messaggio non dice com'e' finito.
pub struct Announced {
    pub chat_id: i64,
    /// Cosa si chiede, senza l'esito.
    request: Message,
    /// Il messaggio su Telegram, quando la consegna e' confermata.
    pub message_id: Option<i64>,
    pub outcome: Option<HeldOutcome>,
}

impl Announced {
    pub fn new(chat_id: i64, request: Message) -> Self {
        Self { chat_id, request, message_id: None, outcome: None }
    }

    /// Il messaggio con l'esito al posto dei pulsanti.
    pub fn closed(&self, outcome: HeldOutcome) -> Message {
        self.request.clone().blank().text(outcome_text(outcome))
    }
}

fn outcome_text(outcome: HeldOutcome) -> &'static str {
    match outcome {
        HeldOutcome::Allowed => "✅ Consentito una volta.",
        HeldOutcome::Denied => "⛔ Negato.",
        HeldOutcome::TimedOut => "⌛ Tempo scaduto senza risposta: rispondi dal PC, nel terminale dell'agente.",
        HeldOutcome::InTerminal => "🖥 La richiesta è passata al terminale: rispondi dal PC.",
        HeldOutcome::Abandoned => "L'agente non aspetta più una risposta.",
    }
}

/// Un carattere che non si vede, o che fa leggere un comando diverso da quello vero.
fn is_deceptive(c: char) -> bool {
    reorders_text(c)
        || c.is_control()
        || matches!(
            c,
            '\u{00AD}' | '\u{034F}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200D}' | '\u{2028}' | '\u{2029}' | '\u{2060}'..='\u{2065}' | '\u{206A}'..='\u{206F}'
                | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}'
                | '\u{E0000}'..='\u{E0FFF}'
        )
}

/// Cosa si chiede, e se da qui si puo' anche consentire.
fn request_text(origin: &Origin, held: &HeldPermission) -> (Message, bool) {
    let summary = held.prompt.summary.trim();
    let deceptive = summary.chars().any(is_deceptive);
    let can_allow = held.prompt.complete && !summary.is_empty() && !deceptive;
    let message = heading(PERMISSION_HEADLINE, &origin.workspace)
        .line(&[Text("Agente: "), Bold(&origin.agent)])
        .line(&[Text("Strumento: "), Bold(&held.prompt.tool)]);
    let message = if summary.is_empty() {
        message.text("Comando: non disponibile")
    } else {
        // Al posto di un carattere nascosto si vede un segno.
        let visible: String = summary.chars().map(|c| if is_deceptive(c) { '\u{FFFD}' } else { c }).collect();
        message.line(&[Text("Comando: "), Code(&visible)])
    };
    if can_allow {
        return (message, true);
    }
    let why = if deceptive { "contiene caratteri nascosti" } else { "è incompleto" };
    let warning = format!("⚠️ Il comando mostrato {why}: da qui puoi solo negare. Per consentire usa il PC.");
    (message.text(&warning), false)
}

/// Il messaggio con le scelte, e cio' che ne resta quando la richiesta si chiude.
pub fn announce(chat_id: i64, origin: &Origin, held: &HeldPermission) -> (Draft, Announced) {
    let (request, can_allow) = request_text(origin, held);
    let decide = |label: &str, decision| {
        Choice::new(label, Action::Permission { tab_id: held.tab_id.clone(), id: held.id.clone(), decision })
    };
    let mut row = Vec::new();
    if can_allow {
        row.push(decide("✅ Consenti una volta", RemoteDecision::AllowOnce));
    }
    row.push(decide("⛔ Nega", RemoteDecision::Deny));
    let minutes = held.expires_in.as_secs() / 60;
    let message = request.clone().blank().text(&format!("Hai circa {minutes} minuti, poi si decide solo dal PC."));
    let ttl_ms = i64::try_from(held.expires_in.as_millis()).unwrap_or(i64::MAX);
    let draft = Draft { message, rows: vec![row], exclusive: true, ttl_ms };
    (draft, Announced::new(chat_id, request))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::PermissionPrompt;
    use std::time::Duration;

    fn held(summary: &str, complete: bool) -> HeldPermission {
        HeldPermission {
            id: "permission:hook:1".into(),
            tab_id: "tab-1".into(),
            agent_id: "fake".into(),
            prompt: PermissionPrompt { tool: "Bash".into(), summary: summary.into(), complete },
            expires_in: Duration::from_secs(280),
        }
    }

    fn announced(summary: &str, complete: bool) -> (String, Vec<String>) {
        let origin = Origin { workspace: "Alfa".into(), agent: "Agente Finto".into() };
        let (draft, _) = announce(7, &origin, &held(summary, complete));
        let labels = draft.rows.concat().into_iter().map(|choice| choice.label).collect();
        (draft.message.parts().remove(0).plain, labels)
    }

    #[test]
    fn the_request_says_who_where_and_what() {
        let (text, labels) = announced("git push --force", true);
        assert_eq!(
            text,
            "🔐 Permesso richiesto · Alfa\nAgente: Agente Finto\nStrumento: Bash\nComando: git push --force\n\n\
             Hai circa 4 minuti, poi si decide solo dal PC."
        );
        assert_eq!(labels, ["✅ Consenti una volta", "⛔ Nega"], "mai \"sempre\"");
    }

    #[test]
    fn what_cannot_be_read_in_full_can_only_be_denied() {
        for (summary, complete, why) in [
            ("git status …", false, "è incompleto"),
            ("", true, "è incompleto"),
            ("ls \u{202E}txt", true, "caratteri nascosti"),
            ("ls a\u{200B}b", true, "caratteri nascosti"),
            ("ls\u{E0041}", true, "caratteri nascosti"),
        ] {
            let (text, labels) = announced(summary, complete);
            assert!(text.contains(why) && text.contains("solo negare"), "{text}");
            assert_eq!(labels, ["⛔ Nega"], "{summary:?}");
        }
        assert!(announced("ls a\u{200B}b", true).0.contains("ls a\u{FFFD}b"));
    }

    #[test]
    fn every_outcome_replaces_the_buttons_and_an_expiry_points_to_the_pc() {
        let origin = Origin { workspace: "Alfa".into(), agent: "Agente Finto".into() };
        let (_, announced) = announce(7, &origin, &held("ls", true));
        let closed = |outcome| announced.closed(outcome).parts().remove(0).plain;
        assert!(closed(HeldOutcome::Allowed).ends_with("Comando: ls\n\n✅ Consentito una volta."));
        assert!(closed(HeldOutcome::Denied).ends_with("⛔ Negato."));
        assert!(
            closed(HeldOutcome::TimedOut).contains("Tempo scaduto") && closed(HeldOutcome::TimedOut).contains("PC")
        );
        assert!(closed(HeldOutcome::InTerminal).contains("dal PC"));
    }
}
