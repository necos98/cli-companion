//! Cio' che l'app tiene nella cartella dati: cosa fa parte dell'export e cosa no, con il motivo.
//! Un file nuovo va dichiarato qui: lo pretende un test.

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// Configurazione: si esporta, si importa e si copia nel backup.
    Included,
    /// Resta su questo PC.
    Excluded,
}

pub(super) struct DataEntry {
    pub name: &'static str,
    pub role: Role,
}

const fn included(name: &'static str) -> DataEntry {
    DataEntry { name, role: Role::Included }
}

const fn excluded(name: &'static str) -> DataEntry {
    DataEntry { name, role: Role::Excluded }
}

pub(super) const PENDING_FILE: &str = "pending_workspaces.json";

/// File e cartelle della cartella dati.
pub(super) static DATA_ENTRIES: [DataEntry; 40] = [
    included("workspaces.json"),
    // Nell'export i workspace in attesa stanno con gli altri.
    included(PENDING_FILE),
    included("workspace_defaults.json"),
    included("launch_settings.json"),
    included("bots.json"),
    included("integrations.json"),
    included("schedule.json"),
    included("notify_sounds.json"),
    included(crate::notify_sounds::SOUNDS_DIR),
    included("dictation.json"),
    included("voice.json"),
    included("headroom.json"),
    included("search_folders.json"),
    included(crate::user_skills::STORE_DIR_NAME),
    // Identificativi del bot e dell'account: se ne esportano solo gli avvisi scelti.
    excluded("telegram.json"),
    excluded("telegram-actions.json"),
    // Il consenso all'assistente si da' su ogni PC; i file della sua sessione si riscrivono.
    excluded("assistant.json"),
    excluded("assistant"),
    // Code di task, dati del Progetto e storia.
    excluded("boards"),
    excluded("projects"),
    excluded("threads"),
    excluded("attachments"),
    excluded("hub_attachments"),
    excluded("completion_notices.json"),
    // Terminali.
    excluded("session.json"),
    excluded("scrollback"),
    // Motori e modelli della dettatura e della conversazione a voce: si riscaricano.
    excluded("dictation"),
    excluded("voice"),
    // Generati dall'app o copie.
    excluded("agent-plugins"),
    excluded("worker-settings"),
    excluded("worker-permissions"),
    excluded("bot-instructions"),
    excluded("favicons"),
    excluded("logs"),
    excluded(super::backup::BACKUPS_DIR),
    // Residui di funzioni tolte.
    excluded("workflows"),
    excluded("legacy_secrets_removed"),
    excluded("hub_settings.json"),
    excluded("connectors.json"),
    excluded("connector_state"),
];

pub(super) fn included_names() -> impl Iterator<Item = &'static str> {
    DATA_ENTRIES.iter().filter(|e| e.role == Role::Included).map(|e| e.name)
}

/// Cio' che l'export non contiene, per l'interfaccia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, rename = "TransferExclusion")]
pub struct Exclusion {
    pub what: &'static str,
    pub why: &'static str,
}

const fn exclusion(what: &'static str, why: &'static str) -> Exclusion {
    Exclusion { what, why }
}

pub(super) const EXCLUSIONS: [Exclusion; 8] = [
    exclusion("Token e password", "restano nel portachiavi di questo PC"),
    exclusion("Collegamento Telegram", "si rifà sul nuovo PC; gli avvisi scelti sono inclusi"),
    exclusion("Componenti di dettatura e voce", "si riscaricano dalle impostazioni"),
    exclusion("Assistente", "il consenso a usarlo si dà su ogni PC"),
    exclusion("Terminali", "sessioni aperte e cronologia non si trasferiscono"),
    exclusion("Task e dati del Progetto", "code, roadmap e obiettivi restano qui"),
    exclusion("Codice dei progetti", "quelli con Git si possono clonare, gli altri vanno copiati"),
    exclusion("Claude Code, Git e gh", "la loro configurazione e i loro accessi si impostano sul nuovo PC"),
];
