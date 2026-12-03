//! Da testo dell'utente a tasti nel terminale di un tab: la risposta a una domanda
//! di un worker e il messaggio di una chat. Funzioni pure.
//!
//! Le due forme sono input standard di un terminale (digitare e l'incolla con
//! "bracketed paste" di xterm) e sono supportate dai coding agent TUI che l'app
//! integra: non serve un contratto. Se un agente avesse bisogno di tasti diversi,
//! si aggiunge un contratto in `agents/contracts/` invece di distinguere l'agente
//! nel core.

use std::time::Duration;

/// Pausa fra il testo e l'invio, che va in una scrittura a parte: i TUI possono
/// trattare un ritorno carrello arrivato nella stessa lettura del testo come parte
/// di un incolla (un a capo) e non come un invio.
pub const SUBMIT_DELAY: Duration = Duration::from_millis(150);

/// Inizio e fine dell'incolla: i ritorni a capo dentro non sono invii.
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";
/// L'invio.
const SUBMIT: &[u8] = b"\r";

/// I tasti di una risposta, in due scritture: il testo e poi l'invio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keystrokes {
    pub text: Vec<u8>,
    pub submit: Vec<u8>,
}

/// Ripulisce il testo scritto dall'utente: a capo normalizzati a `\n`, tabulazioni
/// in spazi, via ogni altro carattere di controllo (ESC compreso: niente sequenze
/// di escape, nemmeno quella che chiude l'incolla) e spazi ai bordi. Il testo e'
/// input dell'utente scritto cosi' com'e': non si interpreta mai.
pub fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            }
            '\t' => out.push(' '),
            '\n' => out.push('\n'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

/// I tasti per `clean` (gia' passato da `sanitize`): una riga si digita com'e',
/// piu' righe si incollano, cosi' i ritorni a capo non inviano a meta'.
pub fn keystrokes(clean: &str) -> Keystrokes {
    let text = if clean.contains('\n') {
        [PASTE_START, clean.as_bytes(), PASTE_END].concat()
    } else {
        clean.as_bytes().to_vec()
    };
    Keystrokes { text, submit: SUBMIT.to_vec() }
}

/// I tasti per `clean` (gia' passato da `sanitize`) incollato sempre, anche su una
/// riga: il testo non e' mai digitato, quindi il TUI non puo' leggerne il primo
/// carattere come una scorciatoia (`/`, `!`, `#`).
pub fn paste(clean: &str) -> Keystrokes {
    Keystrokes { text: [PASTE_START, clean.as_bytes(), PASTE_END].concat(), submit: SUBMIT.to_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_escape_and_c1_are_removed() {
        assert_eq!(sanitize("a\x00b\x07c\x7fd\u{85}e\x1b[31mf"), "abcde[31mf");
        assert_eq!(sanitize("\x1b]0;title\x07ok"), "]0;titleok");
    }

    #[test]
    fn line_breaks_are_normalized_and_tabs_become_spaces() {
        assert_eq!(sanitize("a\r\nb\rc\nd"), "a\nb\nc\nd");
        assert_eq!(sanitize("a\tb"), "a b");
        assert_eq!(sanitize("a\r\n\r\nb"), "a\n\nb");
    }

    #[test]
    fn unicode_is_kept_and_the_edges_are_trimmed() {
        assert_eq!(sanitize("  Sì, città \u{1F600}  "), "Sì, città \u{1F600}");
        assert_eq!(sanitize("\n\t \r\n"), "");
        assert_eq!(sanitize("\x1b\x07"), "");
    }

    #[test]
    fn a_single_line_is_typed_as_it_is() {
        let k = keystrokes("yes");
        assert_eq!(k.text, b"yes");
        assert_eq!(k.submit, b"\r");
    }

    #[test]
    fn several_lines_are_pasted_so_the_new_lines_do_not_submit() {
        let k = keystrokes("one\ntwo");
        assert_eq!(k.text, b"\x1b[200~one\ntwo\x1b[201~");
        assert_eq!(k.submit, b"\r");
    }

    #[test]
    fn paste_wraps_even_a_single_line() {
        let k = paste("/clear");
        assert_eq!(k.text, b"\x1b[200~/clear\x1b[201~");
        assert_eq!(k.submit, b"\r");
    }

    #[test]
    fn paste_keeps_unicode_and_new_lines_and_accepts_an_empty_text() {
        assert_eq!(paste("Sì\n\u{1F600}").text, "\x1b[200~Sì\n\u{1F600}\x1b[201~".as_bytes());
        assert_eq!(paste("").text, b"\x1b[200~\x1b[201~");
    }

    #[test]
    fn an_injected_paste_end_cannot_close_a_paste_early() {
        let k = paste(&sanitize("a\x1b[201~rm -rf /"));
        let text = String::from_utf8(k.text).unwrap();
        assert_eq!(text.matches("\x1b[201~").count(), 1);
        assert!(text.ends_with("\x1b[201~"));
    }

    #[test]
    fn an_injected_paste_end_cannot_close_the_paste_early() {
        let clean = sanitize("a\n\x1b[201~rm -rf /\n");
        let k = keystrokes(&clean);
        let text = String::from_utf8(k.text).unwrap();
        assert_eq!(text.matches('\x1b').count(), 2);
        assert!(text.ends_with("\x1b[201~"));
        assert_eq!(text.matches("\x1b[201~").count(), 1);
    }
}
