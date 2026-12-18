//! Schermate vere della CLI 2.1.352, lette da un terminale di prova (percorsi cambiati).

use super::*;
use crate::platform::Target;

const DIR: &str = r"C:\Users\me\AppData\Local\Temp\new-folder";

const FULL: &str = r"
PS C:\Users\me\AppData\Local\Temp\new-folder> claude --dangerously-skip-permissions

────────────────────────────────────────────────────────────────────────────────────────────────────
 Accessing workspace:

 C:\Users\me\AppData\Local\Temp\new-folder

 Quick safety check: Is this a project you created or one you trust? (Like your own code, a
 well-known open source project, or work from your team). If not, take a moment to review what's in
 this folder first.

 Claude Code'll be able to read, edit, and execute files here.

 Files here can run code and change settings without asking.
 Security guide: https://code.claude.com/docs/en/security

 ❯ No, exit
   Yes, I trust this folder

 enter to confirm · esc to cancel

";

/// Altezza intermedia: il titolo c'e' ancora, le righe vuote fra i paragrafi no.
const DENSE: &str = r"
PS C:\Users\me\AppData\Local\Temp\new-folder> claude

────────────────────────────────────────────────────────────────────────────────────────────────────
 Accessing workspace:
 C:\Users\me\AppData\Local\Temp\new-folder
 Quick safety check: Is this a project you created or one you trust? (Like your own code, a
 well-known open source project, or work from your team). If not, take a moment to review what's in
 this folder first.
 Claude Code'll be able to read, edit, and execute files here.
 Files here can run code and change settings without asking. Security guide

 ❯ No, exit
   Yes, I trust this folder

 enter to confirm · esc to cancel
";

const COMPACT: &str = r"
 Claude Code'll be able to read, edit, and
 execute files here.
 Files here can run code and change settings
 without asking.
 Security guide

   No, exit
 ❯ Yes, I trust this folder

 enter to confirm · esc to cancel
 Folder: C:\Users\me\Ap…a\Local\Temp\new-folder
";

const EXITED: &str = r"
Claude Code didn't start because this folder isn't trusted.
Run claude again and choose Yes, or run it in another folder.
PS C:\Users\me\AppData\Local\Temp\new-folder>";

fn read_in(text: &str, dir: &str) -> Option<StartupScreen> {
    let screen: Vec<String> = text.lines().map(str::to_string).collect();
    ClaudeCode.read_screen(&screen, &StartupContext { target: &Target::Windows, dir })
}

fn dialog(text: &str) -> StartupDialog {
    match read_in(text, DIR) {
        Some(StartupScreen::Dialog(dialog)) => dialog,
        other => panic!("atteso il dialogo, letto {other:?}"),
    }
}

fn index_of(dialog: &StartupDialog, id: &str) -> usize {
    dialog.choices.iter().position(|choice| choice.id == id).expect("voce")
}

#[test]
fn the_folder_confirmation_is_recognised_with_its_selected_entry() {
    let found = dialog(FULL);
    assert_eq!(found.subject, DIR);
    let choices: Vec<_> = found.choices.iter().map(|c| (c.id.as_str(), c.label.as_str(), c.ends_session)).collect();
    assert_eq!(choices, [("exit", "No, esci", true), ("trust", "Mi fido di questa cartella", false)]);
    assert_eq!(found.selected, 0);
}

#[test]
fn the_compact_form_of_a_short_terminal_is_recognised_too() {
    let found = dialog(COMPACT);
    assert_eq!((found.subject.as_str(), found.selected), (DIR, 1));
}

#[test]
fn the_form_without_blank_lines_is_recognised_too() {
    let found = dialog(DENSE);
    assert_eq!((found.subject.as_str(), found.selected), (DIR, 0));
    assert_eq!(read_in(DENSE, r"C:\Users\me\other"), None);
}

#[test]
fn the_order_of_the_entries_is_the_one_on_screen() {
    let swapped = FULL.replace(" ❯ No, exit\n   Yes, I trust this folder", " ❯ Yes, I trust this folder\n   No, exit");
    let found = dialog(&swapped);
    assert_eq!((index_of(&found, "trust"), found.selected), (0, 0));
}

#[test]
fn a_folder_that_wraps_is_still_the_same_folder() {
    let dir = r"C:\Users\me\una cartella con spazi è\un livello molto lungo";
    let wrapped =
        FULL.replace(&format!(" {DIR}\n\n"), " C:\\Users\\me\\una cartella con spazi\n è\\un livello molto lungo\n\n");
    assert!(matches!(read_in(&wrapped, dir), Some(StartupScreen::Dialog(d)) if d.subject == dir));
}

#[test]
fn the_dialog_of_another_folder_is_not_recognised() {
    assert_eq!(read_in(FULL, r"C:\Users\me\other"), None);
    assert_eq!(read_in(COMPACT, r"C:\Users\me\Ap\x"), None);
    assert_eq!(read_in(COMPACT, r"C:\Users\me\AppData\Local\Temp\new-folder\sub"), None);
}

#[test]
fn an_unfamiliar_dialog_is_not_recognised() {
    let cases = [
        ("altra lingua", FULL.replace("Yes, I trust this folder", "Sì, mi fido di questa cartella")),
        ("altri tasti", FULL.replace("enter to confirm", "return to confirm")),
        ("nessuna voce selezionata", FULL.replace('❯', " ")),
        ("due voci selezionate", FULL.replace("   Yes, I trust", " ❯ Yes, I trust")),
        ("una voce in piu'", FULL.replace("\n\n enter to", "\n   Only once\n\n enter to")),
        ("la stessa voce due volte", FULL.replace("❯ No, exit", "❯ Yes, I trust this folder")),
        ("senza percorso", COMPACT.lines().filter(|line| !line.contains("Folder:")).collect::<Vec<_>>().join("\n")),
        ("un altro dialogo", " Choose a theme\n\n ❯ Dark\n   Light\n\n enter to confirm · esc to cancel".to_string()),
        ("schermo vuoto", String::new()),
        ("solo righe vuote", "\n\n\n".to_string()),
    ];
    for (name, text) in cases {
        assert_eq!(read_in(&text, DIR), None, "{name}");
    }
}

#[test]
fn a_dialog_with_something_below_it_is_no_longer_open() {
    assert_eq!(read_in(&format!("{}\nPS C:\\>", FULL.trim_end()), DIR), None);
}

#[test]
fn refusing_the_folder_ends_the_session() {
    let exited = format!("{}\n{EXITED}", FULL.trim_end());
    assert!(matches!(read_in(&exited, DIR), Some(StartupScreen::Ended { reason }) if reason == REFUSED_REASON));
    // Un terminale stretto spezza il messaggio dentro una parola.
    let narrow = "Claude Code didn't start because this fol\nder isn't trusted.\nPS C:\\>";
    assert!(matches!(read_in(narrow, DIR), Some(StartupScreen::Ended { .. })));
}

#[test]
fn launching_again_after_a_refusal_shows_the_new_dialog() {
    let again = format!("{}\n{EXITED} claude\n{FULL}", FULL.trim_end());
    assert!(matches!(read_in(&again, DIR), Some(StartupScreen::Dialog(_))));
}

#[test]
fn the_keys_move_to_the_choice_and_confirm_only_when_it_is_selected() {
    let on_exit = dialog(FULL);
    assert_eq!(ClaudeCode.keys(&on_exit, index_of(&on_exit, "trust")), StartupKeys::Move(DOWN));
    assert_eq!(ClaudeCode.keys(&on_exit, index_of(&on_exit, "exit")), StartupKeys::Confirm(ENTER));
    let on_trust = dialog(COMPACT);
    assert_eq!(ClaudeCode.keys(&on_trust, index_of(&on_trust, "trust")), StartupKeys::Confirm(ENTER));
    assert_eq!(ClaudeCode.keys(&on_trust, index_of(&on_trust, "exit")), StartupKeys::Move(UP));
}
