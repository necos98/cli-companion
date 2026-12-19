//! Dove un clone non deve finire, anche quando il percorso scritto non lo fa capire: nella configurazione
//! dei programmi o in una cartella di servizio, dove i file del repository diventerebbero comandi, e fuori
//! da un repository attraverso un suo collegamento simbolico. Sola lettura.

use super::env::LinkEnv;
use crate::files::FileSystem;
use crate::platform::folder_key;
use crate::validate::{reaches_config_folder, reaches_service_folder};
use std::path::Path;

const GIT_ENTRY: &str = ".git";

/// Errore se un clone in `dir` (assoluta, senza `..`) finirebbe dove non deve. Vale per il percorso scritto e
/// per quello vero, cioe' con i collegamenti della parte che esiste gia' risolti.
pub(super) fn check_destination(env: &dyn LinkEnv, dir: &str) -> Result<(), String> {
    check_names(dir)?;
    let disk = env.disk()?;
    let existing = deepest_existing(&*disk, dir)?;
    let (real, _) = real_paths(&*disk, existing, existing)?;
    check_names(&real)?;
    if disk.has_unresolved_link(&real)? {
        return Err("il percorso passa da un collegamento simbolico di WSL, che da Windows non si può seguire: \
                    scegli prima un'altra cartella"
            .to_string());
    }
    // Percorso scritto e vero coincidono: nessun collegamento da cercare.
    if folder_key(&real) != folder_key(&existing.to_string_lossy()) && crosses_repository_link(env, &*disk, existing)? {
        return Err("il percorso passa da un collegamento simbolico contenuto in un repository, che porta il \
                    progetto altrove: scegli prima un'altra cartella"
            .to_string());
    }
    Ok(())
}

fn check_names(path: &str) -> Result<(), String> {
    if reaches_service_folder(path) {
        return Err("il progetto andrebbe in una cartella di servizio (.git o .worktrees): \
                    scegli prima un'altra cartella"
            .to_string());
    }
    if reaches_config_folder(path) {
        return Err("il progetto andrebbe nella cartella .config, da cui Git e altri programmi leggono la loro \
                    configurazione: scegli prima un'altra cartella"
            .to_string());
    }
    Ok(())
}

/// La parte piu' lunga di `dir` che esiste gia'. Un collegamento rotto esiste: risolverlo sara' un errore.
fn deepest_existing<'a>(disk: &dyn FileSystem, dir: &'a str) -> Result<&'a Path, String> {
    for path in Path::new(dir).ancestors() {
        if disk.exists(&path.to_string_lossy()).map_err(|e| unverified(&e))? {
            return Ok(path);
        }
    }
    Err(format!("la cartella {dir} non è raggiungibile"))
}

fn real_paths(disk: &dyn FileSystem, first: &Path, second: &Path) -> Result<(String, String), String> {
    disk.canonicalize(&first.to_string_lossy(), &second.to_string_lossy()).map_err(|e| unverified(&e))
}

/// Dove porta il percorso non si sa: nel dubbio non si clona.
fn unverified(cause: &str) -> String {
    format!("non si può verificare dove porta la cartella del progetto, scegline un'altra ({cause})")
}

/// Uno dei passi di `path` (che esiste) e' un collegamento che sta in un repository?
fn crosses_repository_link(env: &dyn LinkEnv, disk: &dyn FileSystem, path: &Path) -> Result<bool, String> {
    for step in path.ancestors() {
        let (Some(parent), Some(name)) = (step.parent(), step.file_name()) else { break };
        let (parent, real) = real_paths(disk, parent, step)?;
        // Una cartella vera sta in quella che la contiene, con il suo nome.
        let is_link = folder_key(&real) != folder_key(&env.join(&parent, &name.to_string_lossy()));
        if is_link && is_in_repository(env, disk, &parent)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `dir` (reale) e' la radice di un repository o sta dentro uno?
fn is_in_repository(env: &dyn LinkEnv, disk: &dyn FileSystem, dir: &str) -> Result<bool, String> {
    for folder in Path::new(dir).ancestors() {
        if disk.exists(&env.join(&folder.to_string_lossy(), GIT_ENTRY))? {
            return Ok(true);
        }
    }
    Ok(false)
}
