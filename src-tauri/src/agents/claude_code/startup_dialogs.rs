//! Contratto `StartupDialogs` di Claude Code: la conferma di una cartella mai usata,
//! chiesta prima che parta qualunque hook. La forma e' quella della CLI 2.1.352 in
//! inglese; con un testo diverso non si riconosce nulla e si risponde nel terminale.
//!
//! Con meno righe la CLI toglie prima le righe vuote, poi usa un formato compatto: il
//! titolo sparisce e il percorso, abbreviato, va sotto i tasti. Dopo un rifiuto il dialogo resta scritto sopra il
//! messaggio di uscita: per questo e' aperto solo se e' l'ultima cosa sullo schermo.

use super::trust::is_confirmed;
use super::ClaudeCode;
use crate::agents::{StartupChoice, StartupContext, StartupDialog, StartupDialogs, StartupKeys, StartupScreen};
use crate::platform::folder_key;

const FOOTER: &str = "enter to confirm · esc to cancel";
const TITLE: &str = "Accessing workspace:";
/// Cio' che segue il percorso, anche senza una riga vuota in mezzo.
const QUESTION: &str = "Quick safety check:";
const COMPACT_FOLDER: &str = "Folder:";
const TRUST: &str = "Yes, I trust this folder";
const EXIT: &str = "No, exit";
/// Senza spazi: in un terminale stretto il messaggio va a capo anche dentro una parola.
const REFUSED: &str = "ClaudeCodedidn'tstartbecausethisfolderisn'ttrusted.";
const CURSOR: char = '❯';
const ELLIPSIS: char = '…';

const UP: &[u8] = b"\x1b[A";
const DOWN: &[u8] = b"\x1b[B";
const ENTER: &[u8] = b"\r";

const DIALOG_TITLE: &str = "Ti fidi di questa cartella?";
const EXPLANATION: &str = "Claude Code potrà leggere, modificare ed eseguire i file di questa cartella e delle sue \
    sottocartelle. I file che contiene possono avviare comandi e cambiare le impostazioni senza chiedere: conferma solo \
    se è tua o conosci chi l'ha scritta.";
const REFUSED_REASON: &str = "Claude Code non è partito perché la cartella non è stata confermata.";

impl StartupDialogs for ClaudeCode {
    fn read_screen(&self, screen: &[String], ctx: &StartupContext) -> Option<StartupScreen> {
        if let Some(dialog) = open_dialog(screen, ctx.dir) {
            return Some(StartupScreen::Dialog(dialog));
        }
        let text = squeeze(&screen.concat()).replace('’', "'");
        text.contains(REFUSED).then(|| StartupScreen::Ended { reason: REFUSED_REASON.to_string() })
    }

    fn already_accepted(&self, _dialog: &StartupDialog, ctx: &StartupContext) -> Option<bool> {
        is_confirmed(ctx.target, ctx.dir)
    }

    fn keys(&self, dialog: &StartupDialog, choice: usize) -> StartupKeys {
        match dialog.selected.cmp(&choice) {
            std::cmp::Ordering::Equal => StartupKeys::Confirm(ENTER),
            std::cmp::Ordering::Less => StartupKeys::Move(DOWN),
            std::cmp::Ordering::Greater => StartupKeys::Move(UP),
        }
    }
}

/// Il testo senza spazi: non dipende da dove il terminale e' andato a capo.
fn squeeze(text: &str) -> String {
    text.split_whitespace().collect()
}

/// Il dialogo aperto per la cartella `dir`. Legge dal basso: percorso compatto (se
/// c'e'), tasti, le due voci, il resto.
fn open_dialog(screen: &[String], dir: &str) -> Option<StartupDialog> {
    let lines: Vec<&str> = screen.iter().map(|line| line.trim()).collect();
    let mut rest = without_blank_tail(&lines);
    let compact = rest.last()?.strip_prefix(COMPACT_FOLDER);
    if compact.is_some() {
        rest = without_blank_tail(&rest[..rest.len() - 1]);
    }
    let (footer, above) = rest.split_last()?;
    if *footer != FOOTER {
        return None;
    }
    let (above, options) = without_blank_tail(above).split_last_chunk::<2>()?;
    let (choices, selected) = choices(options)?;
    let same_folder = match full_folder(above) {
        Some(shown) => shown == squeeze(&folder_key(dir)),
        None => is_abbreviation(compact?, dir),
    };
    same_folder.then(|| StartupDialog {
        title: DIALOG_TITLE.to_string(),
        subject: dir.to_string(),
        explanation: EXPLANATION.to_string(),
        choices,
        selected,
    })
}

fn without_blank_tail<'a, 'b>(lines: &'b [&'a str]) -> &'b [&'a str] {
    let end = lines.iter().rposition(|line| !line.is_empty()).map_or(0, |last| last + 1);
    &lines[..end]
}

/// Le due voci nell'ordine dello schermo e quella selezionata, che dev'essere una sola.
fn choices(options: &[&str; 2]) -> Option<(Vec<StartupChoice>, usize)> {
    let is_selected = |line: &&str| line.starts_with(CURSOR);
    let selected = options.iter().position(is_selected)?;
    if options.iter().filter(|line| is_selected(line)).count() != 1 {
        return None;
    }
    let found: Vec<StartupChoice> =
        options.iter().filter_map(|line| choice(line.trim_start_matches(CURSOR).trim())).collect();
    (found.len() == options.len() && found[0] != found[1]).then_some((found, selected))
}

fn choice(text: &str) -> Option<StartupChoice> {
    let (id, label, ends_session) = match text {
        TRUST => ("trust", "Mi fido di questa cartella", false),
        EXIT => ("exit", "No, esci", true),
        _ => return None,
    };
    Some(StartupChoice { id: id.to_string(), label: label.to_string(), ends_session })
}

/// Il percorso per intero (senza spazi), fra l'ultimo titolo e la domanda.
fn full_folder(above: &[&str]) -> Option<String> {
    let title = above.iter().rposition(|line| *line == TITLE)?;
    let folder: String = above[title + 1..]
        .iter()
        .skip_while(|line| line.is_empty())
        .take_while(|line| !line.is_empty() && !line.starts_with(QUESTION))
        .copied()
        .collect();
    Some(squeeze(&folder_key(&folder)))
}

/// `shown` e' `dir`, per intero o con la parte centrale sostituita dai puntini.
fn is_abbreviation(shown: &str, dir: &str) -> bool {
    let (shown, dir) = (folder_key(shown), folder_key(dir));
    match shown.split_once(ELLIPSIS) {
        Some((start, end)) => {
            !start.is_empty()
                && !end.is_empty()
                && shown.chars().count() <= dir.chars().count()
                && dir.starts_with(start)
                && dir.ends_with(end)
        }
        None => shown == dir,
    }
}

#[cfg(test)]
mod tests;
