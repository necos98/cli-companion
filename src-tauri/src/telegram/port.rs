//! Cio' che il collegamento chiede al resto dell'app. L'app vera e' `app::TauriApp`,
//! i test usano un finto.

use super::overview::WorkspaceOverview;
use super::status::TelegramStatus;

pub trait AppPort: Send + Sync {
    /// I workspace non archiviati con la loro coda, nell'ordine della sidebar.
    fn overview(&self) -> Vec<WorkspaceOverview>;
    /// Lo stato del collegamento e' cambiato: l'interfaccia va aggiornata.
    fn publish(&self, status: &TelegramStatus);
}
