//! Regole dei dialoghi di avvio: senza un dialogo non si riconosce nulla, e un tasto che
//! conferma arriva solo con la voce chiesta gia' selezionata.

use super::{conformance_targets, StartupChoice, StartupContext, StartupDialog, StartupDialogs, StartupKeys};

const DIR: &str = "C:/work";
const PROMPT: &str = "PS C:/work> ";

fn dialog(selected: usize) -> StartupDialog {
    let choice = |id: &str| StartupChoice { id: id.to_string(), label: id.to_string(), ends_session: false };
    StartupDialog {
        title: "?".to_string(),
        subject: DIR.to_string(),
        explanation: String::new(),
        choices: vec![choice("a"), choice("b")],
        selected,
    }
}

pub(super) fn startup_dialogs(dialogs: &dyn StartupDialogs) -> Vec<String> {
    let mut v = Vec::new();
    for target in &conformance_targets() {
        let ctx = StartupContext { target, dir: DIR };
        for screen in [vec![], vec![String::new()], vec![PROMPT.to_string()]] {
            if dialogs.read_screen(&screen, &ctx).is_some() {
                v.push(format!("startup_dialogs: riconosce qualcosa in {screen:?} per {}", target.key()));
            }
        }
    }
    for (selected, wanted) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let sound = match dialogs.keys(&dialog(selected), wanted) {
            StartupKeys::Confirm(keys) => selected == wanted && !keys.is_empty(),
            StartupKeys::Move(keys) => selected != wanted && !keys.is_empty() && !keys.contains(&b'\r'),
        };
        if !sound {
            v.push(format!("startup_dialogs: tasti sbagliati per la voce {wanted} con {selected} selezionata"));
        }
    }
    v
}
