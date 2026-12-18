//! Un messaggio per Telegram, costruito riga per riga in HTML e in testo semplice.
//! Ogni testo passa da `Span`, che ne fa l'escape: chi compone un messaggio non puo'
//! inserire HTML. Le righe sono ben formate da sole, quindi un messaggio lungo si
//! divide fra una riga e l'altra senza spezzare i tag.

use crate::validate::clip_with_ellipsis;

/// Limite di una parte, in unita' UTF-16: sotto i 4096 di Telegram lascia posto a `TRUNCATED`.
const PART_UNITS_MAX: usize = 4000;
/// Caratteri di una riga, prima dell'escape: anche con ogni carattere trasformato
/// in `&amp;` la riga sta in una parte.
const LINE_CHARS_MAX: usize = 700;
/// Parti di un messaggio, al massimo.
const PARTS_MAX: usize = 8;
const TRUNCATED: &str = "\n… elenco interrotto: il resto è nell'app.";

/// Un pezzo di riga.
#[derive(Debug, Clone, Copy)]
pub enum Span<'a> {
    Text(&'a str),
    Bold(&'a str),
}

/// Una parte pronta da inviare, con il suo equivalente senza formattazione.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    pub html: String,
    pub plain: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    lines: Vec<Part>,
}

impl Message {
    pub fn new() -> Self {
        Self::default()
    }

    /// Aggiunge una riga.
    pub fn line(mut self, spans: &[Span]) -> Self {
        let mut line = Part::default();
        let mut room = LINE_CHARS_MAX;
        for span in spans {
            let (text, bold) = match span {
                Span::Text(text) => (text, false),
                Span::Bold(text) => (text, true),
            };
            let text = clip_with_ellipsis(&single_line(text), room);
            room = room.saturating_sub(text.chars().count());
            let escaped = escape(&text);
            line.html.push_str(&if bold { format!("<b>{escaped}</b>") } else { escaped });
            line.plain.push_str(&text);
        }
        self.lines.push(line);
        self
    }

    pub fn text(self, text: &str) -> Self {
        self.line(&[Span::Text(text)])
    }

    pub fn blank(self) -> Self {
        self.line(&[])
    }

    /// Le parti da inviare, in ordine, ognuna entro il limite di Telegram.
    pub fn parts(&self) -> Vec<Part> {
        let mut parts: Vec<Part> = Vec::new();
        for line in &self.lines {
            match parts.last_mut() {
                Some(part) if utf16_len(&part.html) + 1 + utf16_len(&line.html) <= PART_UNITS_MAX => {
                    part.html.push('\n');
                    part.html.push_str(&line.html);
                    part.plain.push('\n');
                    part.plain.push_str(&line.plain);
                }
                _ => parts.push(line.clone()),
            }
        }
        // Telegram rifiuta un messaggio di soli spazi.
        parts.retain(|part| !part.plain.trim().is_empty());
        if parts.len() > PARTS_MAX {
            parts.truncate(PARTS_MAX);
            if let Some(last) = parts.last_mut() {
                last.html.push_str(TRUNCATED);
                last.plain.push_str(TRUNCATED);
            }
        }
        parts
    }
}

/// I tre caratteri che l'HTML di Telegram interpreta nel testo.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Il testo su una riga: a capo, tabulazioni e caratteri di controllo diventano uno spazio.
fn single_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    for c in text.chars() {
        let c = if c.is_whitespace() || c.is_control() { ' ' } else { c };
        if c != ' ' || !line.ends_with(' ') {
            line.push(c);
        }
    }
    line
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_escaped_and_kept_on_one_line() {
        let message = Message::new().line(&[Span::Bold("<i>a</i> & b"), Span::Text(": x\n\t<b>y\u{7}z")]);
        let part = &message.parts()[0];
        assert_eq!(part.html, "<b>&lt;i&gt;a&lt;/i&gt; &amp; b</b>: x &lt;b&gt;y z");
        assert_eq!(part.plain, "<i>a</i> & b: x <b>y z");
    }

    #[test]
    fn a_long_list_is_split_between_lines_within_the_limit() {
        let long = "<&>🚀".repeat(400);
        let message = (0..6).fold(Message::new(), |m, i| m.line(&[Span::Bold(&format!("{i}")), Span::Text(&long)]));
        let parts = message.parts();
        assert!(parts.len() > 1);
        for part in &parts {
            assert!(utf16_len(&part.html) <= PART_UNITS_MAX);
            assert_eq!(part.html.matches("<b>").count(), part.html.matches("</b>").count());
        }
        let lines: Vec<&str> = parts.iter().flat_map(|p| p.plain.lines()).collect();
        assert_eq!(lines.len(), 6, "nessuna riga persa o spezzata");
        assert!(lines.iter().enumerate().all(|(i, line)| line.starts_with(&i.to_string())));
    }

    #[test]
    fn an_endless_list_stops_and_says_so() {
        let message = (0..2000).fold(Message::new(), |m, _| m.text(&"a".repeat(100)));
        let parts = message.parts();
        assert_eq!(parts.len(), PARTS_MAX);
        assert!(parts[PARTS_MAX - 1].html.ends_with(TRUNCATED));
        assert!(utf16_len(&parts[PARTS_MAX - 1].html) <= 4096);
    }

    #[test]
    fn a_message_without_visible_text_has_no_parts() {
        assert!(Message::new().parts().is_empty());
        assert!(Message::new().blank().text("  ").parts().is_empty());
    }
}
