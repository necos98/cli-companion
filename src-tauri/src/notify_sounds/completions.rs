use crate::store::{adopt_envelope, data_dir, JsonFile, JsonStore};
use std::collections::BTreeSet;
use std::path::Path;
use tauri::{AppHandle, Manager};

static FILE: JsonFile<BTreeSet<String>> = JsonFile::new("completion_notices.json", &[adopt_envelope]);

pub type CompletionNotices = JsonStore<BTreeSet<String>>;

pub fn new_store() -> CompletionNotices {
    JsonStore::new(&FILE)
}

pub fn load_from_disk(app: &tauri::App) {
    match data_dir(app.handle()) {
        Ok(dir) => app.state::<CompletionNotices>().load(&dir),
        Err(e) => log::error!("cartella dati non disponibile, notifiche di completamento non caricate: {e}"),
    }
}

/// Registra ogni completamento una sola volta prima di mostrarlo.
#[tauri::command]
pub async fn claim_completion_notices(app: AppHandle, keys: Vec<String>) -> Result<Vec<String>, String> {
    crate::blocking(move || claim(&data_dir(&app)?, &app.state::<CompletionNotices>(), keys)).await
}

fn claim(dir: &Path, store: &CompletionNotices, keys: Vec<String>) -> Result<Vec<String>, String> {
    if store.read(|seen| keys.iter().all(|key| seen.contains(key))) {
        return Ok(Vec::new());
    }
    let mut claimed = Vec::new();
    store.update(dir, |seen| {
        for key in keys {
            if seen.insert(key.clone()) {
                claimed.push(key);
            }
        }
        Ok(())
    })?;
    Ok(claimed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_completion_is_claimed_once_even_across_a_reload() {
        let dir = std::env::temp_dir().join(format!("cc-completion-notices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = new_store();
        let key = "workspace-a:group:p1".to_string();
        assert_eq!(claim(&dir, &store, vec![key.clone(), key.clone()]).unwrap(), vec![key.clone()]);
        let reloaded = new_store();
        reloaded.load(&dir);
        assert!(claim(&dir, &reloaded, vec![key]).unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
