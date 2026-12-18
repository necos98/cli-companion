//! Il registro locale delle azioni eseguite da Telegram, in `telegram-actions.json`:
//! quando, quale azione e com'e' andata. Mai cosa riguardavano: niente titoli, testi o comandi.

use crate::store::{adopt_envelope, JsonFile, JsonStore};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Azioni ricordate; oltre si dimenticano le piu' vecchie.
const ENTRIES_MAX: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    AllowPermission,
    DenyPermission,
    AnswerQuestion,
    AcceptProposal,
    AcceptProposalStandby,
    DiscardProposal,
    AcceptSettings,
    DiscardSettings,
    RetryTask,
    StopTask,
    PauseQueue,
    ResumeQueue,
    WriteToSession,
    InterruptSession,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionOutcome {
    Done,
    /// Nel frattempo era gia' deciso o cambiato: non si e' fatto nulla.
    Outdated,
    /// L'app l'ha rifiutata.
    Refused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Quando (ms).
    pub at: i64,
    pub action: ActionKind,
    pub outcome: ActionOutcome,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct LogFile {
    entries: Vec<LogEntry>,
}

static LOG_FILE: JsonFile<LogFile> = JsonFile::new("telegram-actions.json", &[adopt_envelope]);

pub struct ActionLog {
    store: JsonStore<LogFile>,
    dir: PathBuf,
}

impl ActionLog {
    /// Il registro salvato nella cartella dati `dir`.
    pub fn load(dir: PathBuf) -> Self {
        let store = JsonStore::new(&LOG_FILE);
        store.load(&dir);
        Self { store, dir }
    }

    /// Aggiunge una riga. L'azione e' gia' avvenuta: se il disco rifiuta, resta solo nel log dell'app.
    pub fn add(&self, entry: LogEntry) {
        let saved = self.store.update(&self.dir, |file| {
            let excess = (file.entries.len() + 1).saturating_sub(ENTRIES_MAX);
            file.entries.drain(..excess);
            file.entries.push(entry);
            Ok(())
        });
        if let Err(error) = saved {
            log::error!("telegram: azione {:?} ({:?}) non registrata: {error}", entry.action, entry.outcome);
        }
    }

    #[cfg(test)]
    pub fn entries(&self) -> Vec<LogEntry> {
        self.store.get().entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::testing::TempDir;

    fn entry(at: i64) -> LogEntry {
        LogEntry { at, action: ActionKind::RetryTask, outcome: ActionOutcome::Done }
    }

    #[test]
    fn the_log_survives_a_reload_and_is_bounded() {
        let dir = TempDir::new("action-log");
        let log = ActionLog::load(dir.path().to_path_buf());
        (0..ENTRIES_MAX as i64 + 3).for_each(|at| log.add(entry(at)));
        let reloaded = ActionLog::load(dir.path().to_path_buf()).entries();
        assert_eq!(reloaded.len(), ENTRIES_MAX);
        assert_eq!((reloaded[0], reloaded[ENTRIES_MAX - 1]), (entry(3), entry(ENTRIES_MAX as i64 + 2)));
    }
}
