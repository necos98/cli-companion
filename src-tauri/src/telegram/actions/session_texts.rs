//! I testi della chat con le sessioni aperte (puri). Ogni messaggio dice workspace e
//! sessione; delle risposte dell'agente si mostra solo il testo finale.

use crate::chat::{SessionActivity, TurnOutcome, TurnReply};
use crate::telegram::message::{Message, Span};
use crate::telegram::port::RemoteSession;
use crate::telegram::texts::{heading, title, NAME_MAX};
use crate::validate::clip_with_ellipsis;
use Span::{Bold, Text};

/// Sessioni elencate, al massimo.
pub const LISTED_MAX: usize = 30;
/// Caratteri di una risposta mostrati qui: oltre, la si legge nell'app.
const REPLY_MAX: usize = 12_000;
/// Caratteri del messaggio ripetuti quando non e' partito.
const QUOTED_MAX: usize = 120;

/// Come si chiama una sessione nei messaggi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionLabel {
    pub workspace: String,
    pub title: String,
}

impl From<&RemoteSession> for SessionLabel {
    fn from(session: &RemoteSession) -> Self {
        Self { workspace: session.workspace.clone(), title: session.session.title.clone() }
    }
}

fn about(headline: &str, label: &SessionLabel) -> Message {
    heading(headline, &label.workspace).line(&[Bold(&title(&label.title))])
}

fn state(activity: SessionActivity) -> &'static str {
    match activity {
        SessionActivity::Run => "al lavoro",
        SessionActivity::Wait => "aspetta te",
        SessionActivity::Ok => "ha finito",
        SessionActivity::Err => "fallita",
        SessionActivity::Idle => "ferma",
    }
}

pub fn chat_off() -> Message {
    Message::new().text("La chat con le sessioni è spenta. Si accende nell'app, in Impostazioni › App › Telegram.")
}

pub fn list(sessions: &[RemoteSession], chosen: Option<&str>) -> Message {
    if sessions.is_empty() {
        return Message::new()
            .text("Nessuna sessione aperta a cui scrivere. Aprine una nell'app: quelle senza chat non compaiono.");
    }
    let heading = Message::new().line(&[Bold("💬 Sessioni aperte"), Text(&format!(" ({})", sessions.len()))]);
    let message = sessions.iter().take(LISTED_MAX).fold(heading, |message, entry| {
        let mut facts = state(entry.activity()).to_string();
        if entry.session.worker {
            facts.push_str(", worker");
        }
        if chosen == Some(entry.session.tab_id.as_str()) {
            facts.push_str(" 👈 scelta");
        }
        let workspace = clip_with_ellipsis(&entry.workspace, NAME_MAX);
        let name = format!(" · {}: {facts}", title(&entry.session.title));
        message.line(&[Text("• "), Bold(&workspace), Text(&name)])
    });
    let message = match sessions.len().saturating_sub(LISTED_MAX) {
        0 => message,
        more => message.text(&format!("… e altre {more}, nell'app")),
    };
    message.blank().text("Scegli a quale scrivere.")
}

pub fn chosen(session: &RemoteSession) -> Message {
    about("💬 Sessione scelta", &session.into())
        .text(&format!("Stato: {}", state(session.activity())))
        .blank()
        .text("Da ora i tuoi messaggi comandano questo agente sul PC.")
        .text("/ferma lo interrompe, /esci lascia la sessione. Dopo 30 minuti senza uso la scelta scade.")
}

pub fn left(label: &SessionLabel, awaiting_reply: bool) -> Message {
    let message = about("👋 Sessione lasciata", label).text("I prossimi messaggi non vanno a nessuno.");
    if awaiting_reply {
        return message.text("La risposta che aspettavi arriva lo stesso.");
    }
    message
}

/// Un testo o un comando senza una sessione a cui darlo.
pub fn no_session(expired: Option<&SessionLabel>) -> Message {
    let message = match expired {
        Some(label) => about("⌛ Scelta scaduta", label).text("Sono passati 30 minuti senza uso."),
        None => Message::new().text("Nessuna sessione scelta."),
    };
    message.text("Non ho inviato nulla a nessuno: scegli una sessione con /sessioni, o vedi /aiuto.")
}

pub fn only_text() -> Message {
    Message::new().text("Posso passare solo messaggi di testo: non ho inviato nulla, nemmeno la didascalia.")
}

pub fn sent(label: &SessionLabel) -> Message {
    about("📨 Messaggio inviato", label).text("La risposta arriva qui quando l'agente ha finito.")
}

/// Perche' un messaggio non e' partito.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSent {
    Working,
    /// Un permesso o una domanda aspettano nel terminale, o in una card.
    Dialog,
    /// Il worker della sessione aspetta la risposta a una sua domanda.
    WorkerQuestion,
    Refused,
}

pub fn not_sent(label: &SessionLabel, why: NotSent, text: &str) -> Message {
    let reason = match why {
        NotSent::Working => "L'agente sta lavorando: aspetta che finisca, o interrompilo con /ferma.",
        NotSent::Dialog => {
            "L'agente aspetta la risposta a un permesso o a una domanda, e un messaggio potrebbe darla per sbaglio. \
             Rispondi con i pulsanti della richiesta, se è arrivata qui, o dal PC."
        }
        NotSent::WorkerQuestion => "Il worker aspetta la risposta a una sua domanda: usa /attesa.",
        NotSent::Refused => "La chat della sessione non accetta messaggi adesso: riprova fra poco, o guarda nell'app.",
    };
    quoting(about("⚠️ Messaggio non inviato", label).text(reason), text)
}

fn quoting(message: Message, text: &str) -> Message {
    message.blank().text(&format!("«{}»", clip_with_ellipsis(text.trim(), QUOTED_MAX)))
}

/// La sessione non c'e' piu'. `text`: il messaggio che le era destinato.
pub fn gone(text: Option<&str>) -> Message {
    let message = Message::new()
        .text("La sessione è chiusa, o il suo agente è uscito: non ho inviato nulla. Scegline un'altra con /sessioni.");
    match text {
        Some(text) => quoting(message, text),
        None => message,
    }
}

pub fn interrupting(label: &SessionLabel) -> Message {
    about("⏹ Interruzione richiesta", label)
}

pub fn not_working(label: &SessionLabel) -> Message {
    about("L'agente non sta lavorando", label).text("Non c'è nulla da interrompere.")
}

pub fn cannot_interrupt(label: &SessionLabel) -> Message {
    about("⚠️ Non interrotto", label).text("Questo agente non si può interrompere da qui: fallo dal PC.")
}

pub fn interrupt_refused(label: &SessionLabel) -> Message {
    about("⚠️ Non interrotto", label).text("L'app non ci è riuscita: controlla dal PC.")
}

/// A chi va un testo che potrebbe rispondere alla domanda di un worker?
pub fn for_whom(task: &str, label: &SessionLabel, text: &str) -> Message {
    let message = Message::new()
        .line(&[Bold("A chi va questo messaggio?")])
        .line(&[Text("C'è una domanda aperta di un worker, per "), Bold(&title(task)), Text(",")])
        .line(&[Text("e hai scelto la sessione "), Bold(&title(&label.title)), Text(" · "), Text(&label.workspace)])
        .text("Non l'ho ancora inviato a nessuno.");
    quoting(message, text)
}

// --- risposte ---

pub fn reply(label: &SessionLabel, reply: &TurnReply) -> Message {
    let headline = match reply.outcome {
        TurnOutcome::Ok => "💬 Risposta",
        TurnOutcome::Interrupted => "⏹ Turno interrotto",
        TurnOutcome::Failed => "❌ Turno fallito",
    };
    let message = about(headline, label);
    let Some(text) = &reply.text else {
        return message.text("L'agente non ha scritto una risposta: i dettagli sono nell'app.");
    };
    let message = message.blank().paragraphs(text, REPLY_MAX);
    if text.trim().chars().count() > REPLY_MAX {
        return message.blank().text("(risposta accorciata: quella completa è nell'app)");
    }
    message
}

pub fn reply_lost(label: &SessionLabel) -> Message {
    about("❔ Risposta non arrivata", label).text("Ho perso il contatto con la sessione: guarda nell'app.")
}

/// In fondo a una risposta di una sessione che non e' piu' quella scelta.
pub fn choose_again(message: Message) -> Message {
    message.blank().text("Per continuare questa conversazione scegli di nuovo la sessione.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label() -> SessionLabel {
        SessionLabel { workspace: "Alfa".into(), title: "Menu <b>".into() }
    }

    fn plain(message: &Message) -> String {
        message.parts().into_iter().map(|part| part.plain).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_long_reply_is_split_and_stops_with_a_pointer_to_the_app() {
        let long = TurnReply { outcome: TurnOutcome::Ok, text: Some("riga di testo\n".repeat(3_000)) };
        let message = reply(&label(), &long);
        assert!(message.parts().len() > 1);
        let text = plain(&message);
        assert!(text.starts_with("💬 Risposta · Alfa\nMenu <b>\n\nriga di testo\n"));
        assert!(text.ends_with("(risposta accorciata: quella completa è nell'app)"));
        assert!(text.chars().count() < REPLY_MAX + 200);

        let short = TurnReply { outcome: TurnOutcome::Ok, text: Some("fatto".into()) };
        assert!(plain(&reply(&label(), &short)).ends_with("\n\nfatto"));
    }

    #[test]
    fn a_reply_cannot_inject_html() {
        let hostile = TurnReply { outcome: TurnOutcome::Failed, text: Some("<a href=\"x\">&</a>".into()) };
        assert!(reply(&label(), &hostile).parts().iter().all(|part| !part.html.contains("<a")));
    }
}
