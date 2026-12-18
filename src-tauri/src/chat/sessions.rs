//! Le sessioni aperte che si possono guidare dalla chat, con titolo e stato come li
//! mostra l'app. Li calcola il frontend, che li pubblica a ogni cambiamento; qui si
//! tengono solo in memoria, per chi li legge lontano dalla finestra.

use super::hub::ChatHub;
use crate::agents::registry;
use crate::validate::clip_with_ellipsis;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};
use ts_rs::TS;

/// Sessioni ricordate, al massimo.
const SESSIONS_MAX: usize = 256;
/// Caratteri di un titolo.
const TITLE_MAX: usize = 200;

/// Lo stato mostrato di una sessione.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SessionActivity {
    /// Al lavoro.
    Run,
    /// Aspetta l'utente.
    Wait,
    /// Ha finito.
    Ok,
    /// Fallita (solo i worker).
    Err,
    Idle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OpenSession {
    pub tab_id: String,
    pub agent_id: String,
    pub title: String,
    pub activity: SessionActivity,
    /// L'agente aspetta una risposta da dare nel terminale: la chat non deve scrivere.
    pub awaits_terminal: bool,
    /// Sessione di un task della coda.
    pub worker: bool,
}

#[derive(Default)]
pub struct SessionDirectory(Mutex<Vec<OpenSession>>);

impl SessionDirectory {
    /// Sostituisce l'elenco. Le voci non valide o ripetute si scartano.
    pub fn publish(&self, sessions: Vec<OpenSession>, has_chat: impl Fn(&str) -> bool) {
        let mut tabs = HashSet::new();
        let valid = sessions
            .into_iter()
            .filter(|s| crate::ipc::is_valid_tab_id(&s.tab_id) && has_chat(&s.agent_id))
            .filter(|s| tabs.insert(s.tab_id.clone()))
            .take(SESSIONS_MAX)
            .map(|s| OpenSession { title: clip_with_ellipsis(s.title.trim(), TITLE_MAX), ..s })
            .collect();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = valid;
    }

    pub fn list(&self) -> Vec<OpenSession> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Il frontend pubblica le sessioni aperte, nell'ordine in cui le mostra.
#[tauri::command]
pub fn chat_sessions_publish(app: AppHandle, sessions: Vec<OpenSession>) {
    let has_chat = |agent: &str| registry::find(agent).is_ok_and(|a| a.capabilities().chat_bridge.is_some());
    app.state::<ChatHub>().sessions.publish(sessions, has_chat);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(tab_id: &str, agent_id: &str) -> OpenSession {
        OpenSession {
            tab_id: tab_id.into(),
            agent_id: agent_id.into(),
            title: format!("  Titolo {tab_id} "),
            activity: SessionActivity::Idle,
            awaits_terminal: false,
            worker: false,
        }
    }

    #[test]
    fn only_valid_sessions_with_a_chat_are_listed_once() {
        let directory = SessionDirectory::default();
        let published =
            vec![session("t1", "fake"), session("a b", "fake"), session("t2", "altro"), session("t1", "fake")];
        directory.publish(published, |agent| agent == "fake");
        let listed = directory.list();
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].tab_id.as_str(), listed[0].title.as_str()), ("t1", "Titolo t1"));

        directory.publish(Vec::new(), |_| true);
        assert!(directory.list().is_empty(), "l'elenco nuovo prende il posto del vecchio");
    }

    #[test]
    fn the_directory_is_bounded() {
        let directory = SessionDirectory::default();
        let many = (0..SESSIONS_MAX + 5)
            .map(|n| OpenSession { title: "x".repeat(TITLE_MAX * 2), ..session(&format!("t{n}"), "fake") });
        directory.publish(many.collect(), |_| true);
        let listed = directory.list();
        assert_eq!(listed.len(), SESSIONS_MAX);
        assert!(listed[0].title.chars().count() <= TITLE_MAX + 1);
    }
}
