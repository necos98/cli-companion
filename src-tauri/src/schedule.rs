//! Fasce orarie (contratto: `docs/BOARD.MD`, "Fasce orarie"). Servono solo
//! come gate dello scheduler dei workspace che le usano. Nello stesso file
//! (`schedule.json`) le altre impostazioni globali dell'esecuzione: standby e
//! modalita' della coda (per progetto o globale, "Coda globale").
//!
//! Parte PURA: tipi, validazione, `window_open`, `next_change`; niente I/O ne'
//! orologio (il chiamante passa i minuti locali). Aritmetica sui minuti del
//! giorno, indifferente al cambio dell'ora legale: il thread dei timer rilegge
//! l'ora locale a ogni giro. Persistenza (`schedule.json`) in fondo;
//! l'integrazione con il `Registry` e' in `automation/auto.rs`.

use crate::board::{Bounds, MAX_PARALLEL_LIMIT, MIN_PARALLEL_LIMIT};
use crate::store::{adopt_envelope, JsonFile};
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

pub const MAX_WINDOWS: usize = 12;
pub const MINUTES_PER_DAY: u16 = 1440;

/// Finestra `[start, end)` in ora locale, `HH:MM`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "ScheduleWindow")]
pub struct Window {
    pub start: String,
    pub end: String,
}

/// Come lo scheduler legge le code dei task (contratto: `docs/BOARD.MD`, "Coda globale").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QueueMode {
    /// Ogni progetto esegue la sua coda, con il suo `max_parallel`.
    #[default]
    PerProject,
    /// I task in coda di tutti i progetti formano una coda sola, nell'ordine
    /// scelto dall'utente, con un limite di task in corso per tutta l'app.
    Global,
}

/// Limite predefinito dei task in corso con la coda globale.
pub const DEFAULT_GLOBAL_MAX_PARALLEL: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Schedule {
    pub enabled: bool,
    pub windows: Vec<Window>,
    /// Impedisce lo standby del sistema finche' un task e' in corso.
    pub keep_awake: bool,
    /// Coda per progetto (predefinita) o globale.
    pub queue_mode: QueueMode,
    /// Task in corso al massimo, in tutti i progetti insieme, con la coda
    /// globale (`MIN_PARALLEL_LIMIT..=MAX_PARALLEL_LIMIT`); con la coda per
    /// progetto non conta.
    pub global_max_parallel: u8,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule {
            enabled: false,
            windows: Vec::new(),
            keep_awake: true,
            queue_mode: QueueMode::PerProject,
            global_max_parallel: DEFAULT_GLOBAL_MAX_PARALLEL,
        }
    }
}

impl Schedule {
    /// Il limite globale dei task in corso, se la coda e' globale.
    pub fn global_limit(&self) -> Option<usize> {
        (self.queue_mode == QueueMode::Global).then_some(self.global_max_parallel as usize)
    }
}

/// Stato esposto al frontend (comandi e evento `schedule-state`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ScheduleState {
    pub schedule: Schedule,
    pub window_open: bool,
    /// Unix ms del prossimo cambio (apertura o chiusura), se esiste.
    pub next_change_at: Option<i64>,
    /// Estremi di `global_max_parallel`: la UI li legge da qui.
    pub global_max_parallel_limits: Bounds,
}

/// `HH:MM` -> minuti dal mezzanotte (strict: due cifre, 00..23 e 00..59).
pub fn parse_hhmm(s: &str) -> Option<u16> {
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' {
        return None;
    }
    let digit = |c: u8| c.is_ascii_digit().then(|| (c - b'0') as u16);
    let h = digit(b[0])? * 10 + digit(b[1])?;
    let m = digit(b[3])? * 10 + digit(b[4])?;
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Validazione del comando `schedule_set` (errori per l'utente: italiano).
pub fn validate(s: &Schedule) -> Result<(), String> {
    if !(MIN_PARALLEL_LIMIT..=MAX_PARALLEL_LIMIT).contains(&s.global_max_parallel) {
        return Err(format!(
            "il limite dei task in corso della coda globale deve essere tra {MIN_PARALLEL_LIMIT} e {MAX_PARALLEL_LIMIT}"
        ));
    }
    if s.windows.len() > MAX_WINDOWS {
        return Err(format!("troppe fasce orarie (massimo {MAX_WINDOWS})"));
    }
    for w in &s.windows {
        let (Some(a), Some(b)) = (parse_hhmm(&w.start), parse_hhmm(&w.end)) else {
            return Err(format!("orario non valido ({} - {}): usa il formato HH:MM", w.start, w.end));
        };
        if a == b {
            return Err(format!("la fascia {} - {} ha inizio e fine uguali", w.start, w.end));
        }
    }
    Ok(())
}

/// Finestre gia' parsate; quelle illeggibili (file modificato a mano) si
/// ignorano.
fn spans(s: &Schedule) -> Vec<(u16, u16)> {
    s.windows
        .iter()
        .filter_map(|w| Some((parse_hhmm(&w.start)?, parse_hhmm(&w.end)?)))
        .filter(|(a, b)| a != b)
        .collect()
}

fn covers((start, end): (u16, u16), minute: u16) -> bool {
    if start < end {
        minute >= start && minute < end
    } else {
        // Attraversa la mezzanotte: [start, 24:00) + [00:00, end).
        minute >= start || minute < end
    }
}

fn open_in(spans: &[(u16, u16)], minute: u16) -> bool {
    spans.iter().any(|s| covers(*s, minute))
}

/// Con lo schedule abilitato, `minute` (minuti locali del giorno) e' dentro
/// una finestra? Disabilitato = sempre `false`: nessun effetto.
pub fn window_open(s: &Schedule, minute: u16) -> bool {
    s.enabled && open_in(&spans(s), minute % MINUTES_PER_DAY)
}

/// Fra quanti minuti (1..=1440) cambia lo stato (apre o chiude). `None` se
/// disabilitato o se non cambia mai (nessuna finestra, o l'unione copre
/// tutto il giorno). Scansione minuto per minuto: robusta a sovrapposizioni
/// e confini.
pub fn next_change(s: &Schedule, minute: u16) -> Option<u16> {
    if !s.enabled {
        return None;
    }
    let sp = spans(s);
    let minute = minute % MINUTES_PER_DAY;
    let now = open_in(&sp, minute);
    (1..=MINUTES_PER_DAY).find(|d| open_in(&sp, (minute + d) % MINUTES_PER_DAY) != now)
}

/// Unix ms del prossimo cambio: inizio del minuto corrente + minuti mancanti.
pub fn next_change_at(s: &Schedule, minute: u16, now_ms: i64) -> Option<i64> {
    let d = next_change(s, minute)?;
    Some(now_ms - now_ms.rem_euclid(60_000) + d as i64 * 60_000)
}

pub fn state(s: &Schedule, minute: u16, now_ms: i64) -> ScheduleState {
    ScheduleState {
        schedule: s.clone(),
        window_open: window_open(s, minute),
        next_change_at: next_change_at(s, minute, now_ms),
        global_max_parallel_limits: Bounds { min: MIN_PARALLEL_LIMIT, max: MAX_PARALLEL_LIMIT },
    }
}

// ---------------------------------------------------------------------------
// Persistenza dello schedule
// ---------------------------------------------------------------------------

pub(crate) static SCHEDULE_FILE: JsonFile<Schedule> =
    JsonFile::new("schedule.json", &[adopt_envelope]).validated(validate);

/// Carica lo schedule; file assente = default; corrotto o non valido va in un
/// backup datato (`schedule.json.bak-...`) e vale il default.
pub fn load_schedule(dir: &Path) -> Schedule {
    SCHEDULE_FILE.load(dir).value
}

pub fn save_schedule(dir: &Path, s: &Schedule) -> Result<(), String> {
    SCHEDULE_FILE.save(dir, s)
}

#[cfg(test)]
mod tests;
