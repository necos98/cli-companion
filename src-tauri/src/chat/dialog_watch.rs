//! Dopo un tasto dell'utente nel terminale di un tab con un dialogo aperto si cerca, per
//! poco, se la risposta e' arrivata: un rifiuto non fa scattare nessun hook, e senza
//! cercarlo la chat resterebbe bloccata fino alla fine del turno.

use super::hub::ChatHub;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Pausa prima di ogni ricerca: l'agente scrive l'esito poco dopo la risposta.
const CHECK_DELAY: Duration = Duration::from_millis(700);

/// Nel terminale del tab e' stato scritto qualcosa, dall'utente o dalla chat. Non blocca.
pub fn on_terminal_input(app: &AppHandle, tab_id: &str) {
    if app.state::<ChatHub>().typed_in_terminal(tab_id) {
        check_later(app.clone(), tab_id.to_string());
    }
}

fn check_later(app: AppHandle, tab_id: String) {
    let check = move || {
        if app.state::<ChatHub>().check_outcomes(&tab_id) {
            check_later(app, tab_id);
        }
    };
    crate::automation::defer(CHECK_DELAY, Box::new(check));
}
