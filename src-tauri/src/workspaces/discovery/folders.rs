//! Le cartelle in cui si cercano i progetti nuovi. Finche' l'utente non le sceglie vale
//! quella che contiene piu' workspace locali; una volta cambiate si salvano in
//! `search_folders.json`.

use crate::platform::{folder_key, TargetKind};
use crate::store::{adopt_envelope, JsonFile};
use crate::workspaces::model::Workspace;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use ts_rs::TS;

/// Numero massimo di cartelle di ricerca.
const MAX_SEARCH_FOLDERS: usize = 10;
/// Lunghezza massima del percorso di una cartella di ricerca.
const MAX_FOLDER_LEN: usize = 4096;
/// Radici (in forma di `folder_key`) con cui Windows mostra i file delle distro WSL.
const WSL_SHARES: [&str; 2] = ["//wsl$/", "//wsl.localhost/"];

pub(crate) static SEARCH_FOLDERS_FILE: JsonFile<SavedFolders> = JsonFile::new("search_folders.json", &[adopt_envelope]);

/// Le cartelle scelte dall'utente; nessuna = quella automatica.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedFolders {
    folders: Vec<String>,
}

/// Le cartelle di ricerca in vigore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SearchFolders {
    /// Vuoto: nessuna scelta e nessun workspace locale da cui ricavarla.
    pub folders: Vec<String>,
    /// `true` finche' l'utente non le cambia: la cartella e' ricavata dai workspace.
    pub automatic: bool,
}

impl SearchFolders {
    /// La cartella di ricerca `path`, com'e' salvata.
    pub(super) fn find(&self, path: &str) -> Option<&str> {
        let wanted = folder_key(path);
        self.folders.iter().find(|f| folder_key(f) == wanted).map(String::as_str)
    }
}

impl SavedFolders {
    pub(super) fn effective(&self, workspaces: &[Workspace]) -> SearchFolders {
        if self.folders.is_empty() {
            return SearchFolders { folders: automatic_folder(workspaces).into_iter().collect(), automatic: true };
        }
        SearchFolders { folders: self.folders.clone(), automatic: false }
    }

    /// Aggiunge `path`. Da qui le cartelle sono quelle dell'utente: quella automatica in
    /// vigore resta nell'elenco. Non legge il disco: una cartella assente lo dice la ricerca.
    pub(super) fn add(&mut self, path: &str, workspaces: &[Workspace]) -> Result<(), String> {
        let path = normalize_folder(path)?;
        let mut current = self.effective(workspaces);
        if current.find(&path).is_some() {
            return Err(format!("cartella già nell'elenco: {path}"));
        }
        if current.folders.len() >= MAX_SEARCH_FOLDERS {
            return Err(format!("troppe cartelle: al massimo {MAX_SEARCH_FOLDERS}"));
        }
        current.folders.push(path);
        self.folders = current.folders;
        Ok(())
    }

    /// Le cartelle di un export, che possono essere di un altro PC: chi le applica qui usa `extend_with`.
    pub(crate) fn exported(folders: Vec<String>) -> Result<Self, String> {
        if folders.len() > MAX_SEARCH_FOLDERS {
            return Err(format!("troppe cartelle di ricerca: al massimo {MAX_SEARCH_FOLDERS}"));
        }
        Ok(Self { folders })
    }

    /// Le cartelle scelte; vuoto = quella automatica.
    pub(crate) fn chosen(&self) -> &[String] {
        &self.folders
    }

    /// Aggiunge le cartelle di un altro PC, con le regole di `add`. Risponde con il motivo di
    /// quelle scartate; una gia' presente non e' un problema.
    pub(crate) fn extend_with(&mut self, folders: &[String]) -> Vec<String> {
        let mut refused = Vec::new();
        for folder in folders {
            match normalize_folder(folder) {
                Err(e) => refused.push(e),
                Ok(path) if self.folders.iter().any(|f| folder_key(f) == folder_key(&path)) => {}
                Ok(_) if self.folders.len() >= MAX_SEARCH_FOLDERS => {
                    refused.push(format!("{folder}: al massimo {MAX_SEARCH_FOLDERS} cartelle"));
                }
                Ok(path) => self.folders.push(path),
            }
        }
        refused
    }

    /// Toglie `path` (se c'e'); tolta l'ultima torna quella automatica.
    pub(super) fn remove(&mut self, path: &str) {
        let unwanted = folder_key(path);
        self.folders.retain(|f| folder_key(f) != unwanted);
    }
}

fn normalize_folder(path: &str) -> Result<String, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("percorso mancante".to_string());
    }
    if path.len() > MAX_FOLDER_LEN || path.contains('\0') {
        return Err("percorso non valido".to_string());
    }
    if !Path::new(path).is_absolute() {
        return Err(format!("il percorso deve essere assoluto: {path}"));
    }
    if is_wsl_share(path) {
        return Err("i progetti si cercano solo nelle cartelle locali, non in quelle di WSL".to_string());
    }
    Ok(path.to_string())
}

fn is_wsl_share(path: &str) -> bool {
    let key = folder_key(path);
    WSL_SHARES.iter().any(|share| key.starts_with(share))
}

/// La cartella che contiene direttamente piu' workspace locali, archiviati compresi; a
/// parita' quella del workspace che viene prima nell'elenco.
fn automatic_folder(workspaces: &[Workspace]) -> Option<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut candidates: Vec<(String, &str)> = Vec::new();
    for ws in workspaces.iter().filter(|ws| ws.kind == TargetKind::Windows && !is_wsl_share(&ws.path)) {
        let Some(parent) = Path::new(&ws.path).parent().filter(|p| p.is_absolute()).and_then(Path::to_str) else {
            continue;
        };
        let key = folder_key(parent);
        let count = counts.entry(key.clone()).or_default();
        if *count == 0 {
            candidates.push((key, parent));
        }
        *count += 1;
    }
    // `max_by_key` sceglie l'ultimo dei massimi: al contrario, il primo dell'elenco.
    candidates.iter().rev().max_by_key(|(key, _)| counts[key]).map(|(_, parent)| parent.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::testing::TempDir;
    use crate::store::JsonStore;

    /// Percorso assoluto del sistema su cui girano i test.
    fn local(rel: &str) -> String {
        if cfg!(windows) {
            format!("C:\\{}", rel.replace('/', "\\"))
        } else {
            format!("/{rel}")
        }
    }

    fn ws(kind: TargetKind, path: String) -> Workspace {
        Workspace::new(path.clone(), path.clone(), kind, path)
    }

    fn locals(paths: &[&str]) -> Vec<Workspace> {
        paths.iter().map(|p| ws(TargetKind::Windows, local(p))).collect()
    }

    #[test]
    fn the_automatic_folder_holds_most_local_workspaces() {
        let mut list = locals(&["altro/x", "Projects/a", "Projects/b", "Projects/c/web"]);
        list[2].archived = true;
        // I workspace WSL non contano, per quanti siano.
        list.extend((0..5).map(|i| ws(TargetKind::Wsl, format!("/home/me/{i}"))));
        let found = SavedFolders::default().effective(&list);
        assert_eq!(found, SearchFolders { folders: vec![local("Projects")], automatic: true });
    }

    #[test]
    fn on_a_tie_the_first_workspace_decides() {
        let list = locals(&["uno/a", "due/a", "due/b", "uno/b"]);
        assert_eq!(automatic_folder(&list), Some(local("uno")));
    }

    #[test]
    fn without_local_workspaces_there_is_no_automatic_folder() {
        let wsl = [ws(TargetKind::Wsl, "/home/me/x".to_string())];
        for list in [&[][..], &wsl[..]] {
            let found = SavedFolders::default().effective(list);
            assert_eq!(found, SearchFolders { folders: vec![], automatic: true });
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_same_parent_written_differently_counts_once() {
        let paths = ["D:\\x\\a", "D:\\x\\b", "C:\\Projects\\a", "c:/projects/b", "C:\\PROJECTS\\c\\"];
        let list: Vec<_> = paths.iter().map(|p| ws(TargetKind::Windows, p.to_string())).collect();
        assert_eq!(automatic_folder(&list).as_deref(), Some("C:\\Projects"));
    }

    #[test]
    fn adding_keeps_the_automatic_folder_and_removing_the_last_brings_it_back() {
        let list = locals(&["Projects/a"]);
        let mut saved = SavedFolders::default();
        saved.add(&format!(" {} ", local("altro")), &list).unwrap();
        let both = SearchFolders { folders: vec![local("Projects"), local("altro")], automatic: false };
        assert_eq!(saved.effective(&list), both);
        saved.remove(&format!("{}/", local("Projects")));
        assert_eq!(saved.effective(&list).folders, [local("altro")]);
        saved.remove(&local("mai aggiunta"));
        saved.remove(&local("altro"));
        assert_eq!(saved.effective(&list), SearchFolders { folders: vec![local("Projects")], automatic: true });
    }

    #[test]
    fn invalid_or_repeated_folders_are_refused_without_changes() {
        let list = locals(&["Projects/a"]);
        let mut saved = SavedFolders::default();
        let too_long = local(&"a".repeat(MAX_FOLDER_LEN));
        let repeated = format!("{}/", local("Projects"));
        for bad in ["", "  ", "relativa/x", &local("a\0b"), &too_long, &repeated] {
            assert!(saved.add(bad, &list).is_err(), "{bad:?}");
        }
        assert_eq!(saved, SavedFolders::default());
        for i in 1..MAX_SEARCH_FOLDERS {
            saved.add(&local(&format!("c{i}")), &list).unwrap();
        }
        assert!(saved.add(&local("di-troppo"), &list).unwrap_err().contains("troppe"));
    }

    #[cfg(windows)]
    #[test]
    fn wsl_folders_are_not_searched() {
        for share in [r"\\wsl$\Ubuntu\home\me", r"\\WSL.localhost\Ubuntu\home"] {
            assert!(SavedFolders::default().add(share, &[]).unwrap_err().contains("WSL"), "{share}");
            assert_eq!(automatic_folder(&[ws(TargetKind::Windows, format!("{share}\\x"))]), None);
        }
    }

    #[test]
    fn chosen_folders_survive_a_restart() {
        let dir = TempDir::new("search-folders");
        let store = JsonStore::new(&SEARCH_FOLDERS_FILE);
        store.update(dir.path(), |saved: &mut SavedFolders| saved.add(&local("progetti"), &[])).unwrap();
        let reloaded = JsonStore::new(&SEARCH_FOLDERS_FILE);
        reloaded.load(dir.path());
        let expected = SearchFolders { folders: vec![local("progetti")], automatic: false };
        assert_eq!(reloaded.get().effective(&locals(&["Projects/a"])), expected);
    }
}
