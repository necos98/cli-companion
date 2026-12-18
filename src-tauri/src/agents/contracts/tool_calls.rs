//! La chiamata a uno strumento per cui l'agente si ferma su un dialogo. Il core la segue
//! dagli hook per sapere quando QUEL dialogo e' finito: di una chiamata conosce solo un id
//! e un'impronta, mai lo strumento ne' il suo input.

use serde::{Deserialize, Serialize};

/// Cosa dice della chiamata l'hook che la porta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolCallStep {
    /// Sta per partire: puo' ancora chiedere qualcosa all'utente.
    Started,
    /// Aspetta una risposta dell'utente (un permesso, una domanda).
    Asks,
    /// Ha avuto un esito: se aspettava l'utente, non aspetta piu'.
    Ended,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallMark {
    pub step: ToolCallStep,
    /// Id della chiamata, opaco per il core e unico nella sessione. `None` = l'hook non lo porta.
    pub id: Option<String>,
    /// Impronta di cosa si chiede: lega a una chiamata l'hook che non ne porta l'id.
    pub print: String,
    /// La fa un lavoro che prosegue oltre il turno (un sotto-agente in background): la
    /// fine del turno non chiude il suo dialogo.
    pub detached: bool,
}
