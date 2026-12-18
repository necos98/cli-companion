//! Comandi Tauri dell'avvio di una sessione. Lo schermo arriva dal frontend, che ha il
//! terminale: si limita, si passa all'agente del tab e non si conserva.

use super::hub::{ChatHub, StartupAnswer};
use super::startup::{ChatStartup, StartupProbe};
use super::terminal::TabTerminal;
use crate::agents::{registry, StartupContext};
use crate::validate::clip_chars;
use crate::workspaces::WorkspaceStore;
use std::time::Instant;
use tauri::{AppHandle, Manager};

/// Righe dello schermo lette, dal basso: un dialogo aperto e' li'.
const MAX_SCREEN_LINES: usize = 200;
/// Caratteri di una riga.
const MAX_LINE_CHARS: usize = 1000;

fn bounded(mut screen: Vec<String>) -> Vec<String> {
    let excess = screen.len().saturating_sub(MAX_SCREEN_LINES);
    screen.drain(..excess);
    screen.into_iter().map(|line| clip_chars(&line, MAX_LINE_CHARS)).collect()
}

/// Osserva adesso il terminale del tab, in cui gira `agent_id`.
fn with_probe<T>(
    app: &AppHandle,
    tab_id: &str,
    agent_id: &str,
    screen: Vec<String>,
    run: impl FnOnce(&ChatHub, &StartupProbe) -> T,
) -> Result<T, String> {
    let dialogs = registry::find(agent_id)?.capabilities().startup_dialogs;
    let place = crate::pty::place_of_tab(app, tab_id).ok_or("Il terminale di questo tab non e' attivo")?;
    let workspace = app.state::<WorkspaceStore>().find(&place.workspace_id).ok_or("workspace non trovato")?;
    let target = workspace.target()?;
    let screen = bounded(screen);
    let ctx = StartupContext { target: &target, dir: &place.dir };
    Ok(run(&app.state::<ChatHub>(), &StartupProbe { screen: &screen, dialogs, ctx, now: Instant::now() }))
}

/// A che punto e' l'avvio dell'agente nel tab, dalle righe dello schermo del suo terminale.
#[tauri::command]
pub async fn chat_startup(
    app: AppHandle,
    tab_id: String,
    agent_id: String,
    screen: Vec<String>,
) -> Result<ChatStartup, String> {
    super::commands::validate_tab(&tab_id)?;
    crate::blocking(move || with_probe(&app, &tab_id, &agent_id, screen, |hub, probe| hub.startup(&tab_id, probe)))
        .await
}

/// Un passo della risposta `choice` al dialogo di avvio sullo schermo del tab.
#[tauri::command]
pub async fn chat_startup_answer(
    app: AppHandle,
    tab_id: String,
    agent_id: String,
    choice: String,
    screen: Vec<String>,
) -> Result<StartupAnswer, String> {
    super::commands::validate_tab(&tab_id)?;
    crate::blocking(move || {
        let terminal = TabTerminal { app: app.clone(), tab_id: tab_id.clone() };
        with_probe(&app, &tab_id, &agent_id, screen, |hub, probe| {
            hub.answer_startup(&tab_id, probe, &choice, &terminal)
        })?
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_huge_screen_keeps_its_last_lines_and_the_start_of_each() {
        let lines = (0..MAX_SCREEN_LINES + 5).map(|n| format!("{n} {}", "è".repeat(MAX_LINE_CHARS))).collect();
        let kept = bounded(lines);
        assert_eq!(kept.len(), MAX_SCREEN_LINES);
        assert!(kept[0].starts_with("5 "));
        assert!(kept.iter().all(|line| line.chars().count() == MAX_LINE_CHARS));
    }
}
