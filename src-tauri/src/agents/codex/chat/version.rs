//! Versione di Codex per la chat. `app-server` si dichiara `[experimental]` e
//! il suo protocollo puo' cambiare fra una versione e l'altra (siamo alla 0.x):
//! il formato dei messaggi si legge con tolleranza, quindi la chat si prova con
//! ogni 0.x a partire da quella su cui e' stata scritta (`MIN_MINOR`). Il
//! controllo qui e' solo un filtro grossolano (versioni precedenti, altra
//! major): se una versione piu' nuova cambia il protocollo davvero, a decidere
//! sono `initialize` e l'apertura del thread (`session`), che se falliscono
//! lasciano il tab con il solo terminale e il motivo.

use crate::agents::AgentIntegration;
use crate::platform::Target;
use crate::ttl_cache::TtlCache;
use std::sync::OnceLock;
use std::time::Duration;

/// La major di Codex con cui la chat e' stata provata (la 0.x sperimentale).
const MAJOR: u32 = 0;
/// La prima minor su cui il protocollo e' stato provato; le successive si accettano.
const MIN_MINOR: u32 = 178;
/// Per quanto si ricorda la versione rilevata (`codex --version` e' lento).
const VERSION_TTL: Duration = Duration::from_secs(60);

/// (maggiore, minore) di `0.178.0`, anche con un suffisso (`0.178.0-alpha.3`).
fn parse(version: &str) -> Option<(u32, u32)> {
    let numbers = version.split(['-', '+']).next()?;
    let mut parts = numbers.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// La versione rilevata e' la 0.`minor` o una successiva con la stessa major.
pub(in crate::agents::codex) fn is_at_least(version: Option<&str>, minor: u32) -> bool {
    version.and_then(parse).is_some_and(|(major, found)| major == MAJOR && found >= minor)
}

/// `true` se la versione rilevata e' la 0.178 o una successiva con la stessa major.
pub(super) fn is_supported(version: Option<&str>) -> bool {
    is_at_least(version, MIN_MINOR)
}

/// Il motivo per cui la versione non va bene; `None` se e' supportata.
pub(super) fn error_for(version: Option<&str>) -> Option<String> {
    if is_supported(version) {
        return None;
    }
    Some(format!(
        "La chat richiede Codex {MAJOR}.{MIN_MINOR} o successivo (versione trovata: {})",
        version.unwrap_or("sconosciuta")
    ))
}

/// La versione di Codex installata (in memoria per un minuto). Nei test `None`:
/// il server e' finto e la versione del PC non conta.
pub(super) fn detected() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    static CACHE: OnceLock<TtlCache<(), Option<String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| TtlCache::new(VERSION_TTL));
    cache.get(&()).unwrap_or_else(|| {
        let found = super::super::Codex.detect(&Target::Windows).version;
        cache.put((), found.clone());
        found
    })
}

/// La versione installata e' supportata?
pub(super) fn check() -> Result<(), String> {
    // Nei test il server e' finto (`error_for` ha i suoi test).
    if cfg!(test) {
        return Ok(());
    }
    error_for(detected().as_deref()).map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tested_minor_and_the_following_ones_are_supported() {
        for good in ["0.178.0", "0.178.12", "0.178.0-alpha.3", "0.179.0", "0.200.1", "0.178"] {
            assert!(is_supported(Some(good)), "{good}");
        }
    }

    #[test]
    fn older_versions_other_majors_and_unreadable_ones_are_not() {
        for bad in ["0.177.9", "0.1.0", "1.178.0", "1.0.0", "0", "x.y.z", ""] {
            assert!(!is_supported(Some(bad)), "{bad}");
        }
        assert!(!is_supported(None));
    }

    #[test]
    fn the_reason_names_the_minimum_and_the_version_found() {
        assert_eq!(error_for(Some("0.178.0")), None);
        assert_eq!(error_for(Some("0.250.3")), None);
        let message = error_for(Some("0.177.1")).expect("versione non supportata");
        assert!(message.contains("0.178") && message.contains("0.177.1"), "{message}");
        assert!(error_for(None).is_some_and(|m| m.contains("sconosciuta")));
    }
}
