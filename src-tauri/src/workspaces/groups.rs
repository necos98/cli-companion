//! Gruppi di workspace: un nome scritto nei workspace che ne fanno parte, solo
//! per ordinarli in sidebar e Home. Un gruppo esiste finche' ha membri; due nomi
//! che differiscono per spazi o maiuscole sono lo stesso gruppo. Ogni comando
//! cambia tutti i workspace interessati con un solo salvataggio e restituisce
//! l'elenco completo.

use super::commands::apply_order;
use super::model::Workspace;
use super::store::{find_mut, WorkspaceStore, WORKSPACE_NOT_FOUND};
use super::validate::{clean_group_name, normalize_group_name};
use crate::store::data_dir;
use crate::validate::{ErrorCode, ValidationError};
use std::collections::HashSet;
use tauri::{AppHandle, Manager};

/// Errore di un nome che non corrisponde a nessun gruppo.
const GROUP_NOT_FOUND: &str = "gruppo non trovato";

/// Cio' che identifica un gruppo, comunque ne sia scritto il nome.
fn group_key(name: &str) -> String {
    clean_group_name(name).to_lowercase()
}

/// Un nome vuoto (file modificato a mano) non e' un gruppo.
fn is_in_group(ws: &Workspace, key: &str) -> bool {
    !key.is_empty() && ws.group.as_deref().is_some_and(|name| group_key(name) == key)
}

/// Il nome del gruppo `key` come lo scrive il suo primo membro, se il gruppo esiste.
fn current_name(list: &[Workspace], key: &str) -> Option<String> {
    list.iter().find(|ws| is_in_group(ws, key)).and_then(|ws| ws.group.as_deref()).map(clean_group_name)
}

/// Valida il gruppo scelto (`None` = nessuno). Se esiste gia' vale il nome che ha,
/// cosi' i suoi membri lo scrivono tutti allo stesso modo.
fn resolve_group(list: &[Workspace], group: Option<&str>) -> Result<Option<String>, String> {
    let Some(name) = group else { return Ok(None) };
    let name = normalize_group_name(name)?;
    Ok(Some(current_name(list, &group_key(&name)).unwrap_or(name)))
}

/// I workspace di uno stesso gruppo ne scrivono il nome come il primo dell'elenco: serve quando
/// arrivano da un altro PC, dove il gruppo poteva essere scritto in un altro modo.
pub(crate) fn unify_group_names(list: &mut [Workspace]) {
    for index in 0..list.len() {
        let Some(key) = list[index].group.as_deref().map(group_key) else { continue };
        list[index].group = current_name(list, &key);
    }
}

/// Mette i workspace `ids` nel gruppo, o li toglie dal loro con `None`.
fn assign(list: &mut [Workspace], ids: &[String], group: Option<&str>) -> Result<(), String> {
    let group = resolve_group(list, group)?;
    let chosen: HashSet<&str> = ids.iter().map(String::as_str).collect();
    if list.iter().filter(|ws| chosen.contains(ws.id.as_str())).count() != chosen.len() {
        return Err(WORKSPACE_NOT_FOUND.to_string());
    }
    for ws in list.iter_mut().filter(|ws| chosen.contains(ws.id.as_str())) {
        ws.group = group.clone();
    }
    Ok(())
}

/// Cambia il nome di un gruppo, anche nei membri archiviati. Con il nome di un
/// altro gruppo li unisce, ma solo se `merge`: la conferma la da' l'utente.
fn rename(list: &mut [Workspace], from: &str, to: &str, merge: bool) -> Result<(), String> {
    let to = normalize_group_name(to)?;
    let (from_key, to_key) = (group_key(from), group_key(&to));
    if current_name(list, &from_key).is_none() {
        return Err(GROUP_NOT_FOUND.to_string());
    }
    let existing = if from_key == to_key { None } else { current_name(list, &to_key) };
    let name = match existing {
        Some(existing) if !merge => return Err(ValidationError::new(ErrorCode::GroupExists).value(existing).into()),
        Some(existing) => existing,
        None => to,
    };
    for ws in list.iter_mut().filter(|ws| is_in_group(ws, &from_key)) {
        ws.group = Some(name.clone());
    }
    Ok(())
}

/// Scioglie un gruppo: i membri, archiviati compresi, restano senza gruppo.
fn dissolve(list: &mut [Workspace], name: &str) -> Result<(), String> {
    let key = group_key(name);
    if current_name(list, &key).is_none() {
        return Err(GROUP_NOT_FOUND.to_string());
    }
    for ws in list.iter_mut().filter(|ws| is_in_group(ws, &key)) {
        ws.group = None;
    }
    Ok(())
}

/// Sposta un workspace: nuovo gruppo e nuovo ordine dell'elenco, insieme.
fn relocate(list: &mut Vec<Workspace>, id: &str, group: Option<&str>, ids: &[String]) -> Result<(), String> {
    let group = resolve_group(list, group)?;
    find_mut(list, id)?.group = group;
    apply_order(list, ids)
}

/// Applica `f` a tutto l'elenco con un solo salvataggio; se fallisce non cambia nulla.
async fn edit_all(
    app: AppHandle,
    f: impl FnOnce(&mut Vec<Workspace>) -> Result<(), String> + Send + 'static,
) -> Result<Vec<Workspace>, String> {
    crate::blocking(move || {
        let dir = data_dir(&app)?;
        app.state::<WorkspaceStore>().update(&dir, |list| {
            f(list)?;
            Ok(list.clone())
        })
    })
    .await
}

/// Mette piu' workspace in un gruppo (nuovo o esistente); `None` li toglie dal loro.
#[tauri::command]
pub async fn set_workspaces_group(
    app: AppHandle,
    ids: Vec<String>,
    group: Option<String>,
) -> Result<Vec<Workspace>, String> {
    edit_all(app, move |list| assign(list, &ids, group.as_deref())).await
}

/// Rinomina un gruppo. Se il nome nuovo e' di un altro gruppo serve `merge`, che li unisce.
#[tauri::command]
pub async fn rename_workspace_group(
    app: AppHandle,
    from: String,
    to: String,
    merge: bool,
) -> Result<Vec<Workspace>, String> {
    edit_all(app, move |list| rename(list, &from, &to, merge)).await
}

/// Scioglie un gruppo; i workspace restano.
#[tauri::command]
pub async fn dissolve_workspace_group(app: AppHandle, name: String) -> Result<Vec<Workspace>, String> {
    edit_all(app, move |list| dissolve(list, &name)).await
}

/// Trascinamento di un workspace dentro o fuori da un gruppo: `ids` e' il nuovo
/// ordine, con le regole di `reorder_workspaces`.
#[tauri::command]
pub async fn move_workspace(
    app: AppHandle,
    id: String,
    group: Option<String>,
    ids: Vec<String>,
) -> Result<Vec<Workspace>, String> {
    edit_all(app, move |list| relocate(list, &id, group.as_deref(), &ids)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::TargetKind;
    use crate::workspaces::commands::apply_archived;
    use crate::workspaces::validate::MAX_GROUP_NAME_LEN;
    use std::path::{Path, PathBuf};

    fn ws(id: &str, group: Option<&str>) -> Workspace {
        let mut ws = Workspace::new(id.into(), id.into(), TargetKind::Windows, format!("C:\\{id}"));
        ws.group = group.map(str::to_string);
        ws
    }

    fn archived(id: &str, group: Option<&str>) -> Workspace {
        Workspace { archived: true, ..ws(id, group) }
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// Ordine e gruppi dell'elenco, in una forma che si confronta a colpo d'occhio.
    fn shape(list: &[Workspace]) -> Vec<(&str, Option<&str>)> {
        list.iter().map(|w| (w.id.as_str(), w.group.as_deref())).collect()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cc-groups-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn assign_changes_only_the_chosen_workspaces_and_cleans_the_name() {
        let mut list = vec![ws("a", None), ws("b", Some("Beta")), ws("c", None)];
        assign(&mut list, &ids(&["a", "b"]), Some("  Alfa   Uno ")).unwrap();
        assert_eq!(shape(&list), [("a", Some("Alfa Uno")), ("b", Some("Alfa Uno")), ("c", None)]);
        assign(&mut list, &ids(&["b"]), None).unwrap();
        assert_eq!(shape(&list), [("a", Some("Alfa Uno")), ("b", None), ("c", None)]);
    }

    #[test]
    fn assign_to_an_existing_group_keeps_the_name_it_has() {
        let mut list = vec![ws("a", Some("Alfa")), ws("b", None)];
        assign(&mut list, &ids(&["b"]), Some(" ALFA ")).unwrap();
        assert_eq!(shape(&list), [("a", Some("Alfa")), ("b", Some("Alfa"))]);
    }

    #[test]
    fn assign_rejects_unknown_ids_and_bad_names_without_changes() {
        let mut list = vec![ws("a", None)];
        assert_eq!(assign(&mut list, &ids(&["a", "x"]), Some("Alfa")).unwrap_err(), WORKSPACE_NOT_FOUND);
        assert!(assign(&mut list, &ids(&["a"]), Some("  ")).unwrap_err().contains("mancante"));
        let long = "n".repeat(MAX_GROUP_NAME_LEN + 1);
        assert!(assign(&mut list, &ids(&["a"]), Some(&long)).unwrap_err().contains("troppo lungo"));
        assert_eq!(shape(&list), [("a", None)]);
    }

    #[test]
    fn rename_reaches_every_member_archived_ones_too() {
        let mut list = vec![ws("a", Some("Alfa")), ws("b", Some("Beta")), archived("c", Some("alfa"))];
        rename(&mut list, "ALFA", " Gamma ", false).unwrap();
        assert_eq!(shape(&list), [("a", Some("Gamma")), ("b", Some("Beta")), ("c", Some("Gamma"))]);
    }

    #[test]
    fn rename_can_change_only_the_case_without_a_confirmation() {
        let mut list = vec![ws("a", Some("alfa")), ws("b", Some("alfa"))];
        rename(&mut list, "alfa", "ALFA", false).unwrap();
        assert_eq!(shape(&list), [("a", Some("ALFA")), ("b", Some("ALFA"))]);
    }

    #[test]
    fn rename_onto_another_group_merges_only_when_confirmed() {
        let mut list = vec![ws("a", Some("Alfa")), ws("b", Some("Beta"))];
        let error = rename(&mut list, "Alfa", "beta", false).unwrap_err();
        assert_eq!(error, "esiste gia' un gruppo \"Beta\"");
        assert_eq!(shape(&list), [("a", Some("Alfa")), ("b", Some("Beta"))]);
        rename(&mut list, "Alfa", "beta", true).unwrap();
        assert_eq!(shape(&list), [("a", Some("Beta")), ("b", Some("Beta"))]);
    }

    #[test]
    fn dissolve_keeps_the_workspaces_and_frees_the_archived_members() {
        let mut list = vec![ws("a", Some("Alfa")), ws("b", Some("Beta")), archived("c", Some("Alfa"))];
        dissolve(&mut list, "alfa").unwrap();
        assert_eq!(shape(&list), [("a", None), ("b", Some("Beta")), ("c", None)]);
    }

    #[test]
    fn a_missing_group_cannot_be_renamed_or_dissolved() {
        let mut list = vec![ws("a", None), ws("b", Some(" "))];
        assert_eq!(rename(&mut list, "Alfa", "Beta", true).unwrap_err(), GROUP_NOT_FOUND);
        assert_eq!(dissolve(&mut list, "Alfa").unwrap_err(), GROUP_NOT_FOUND);
        assert_eq!(dissolve(&mut list, "").unwrap_err(), GROUP_NOT_FOUND, "un nome vuoto nel file non e' un gruppo");
    }

    #[test]
    fn relocate_changes_group_and_order_together() {
        let mut list = vec![ws("a", Some("Alfa")), ws("b", Some("Alfa")), ws("c", None), archived("z", Some("Alfa"))];
        relocate(&mut list, "c", Some("alfa"), &ids(&["a", "c", "b"])).unwrap();
        assert_eq!(
            shape(&list),
            [("a", Some("Alfa")), ("c", Some("Alfa")), ("b", Some("Alfa")), ("z", Some("Alfa"))],
            "gli archiviati, non elencati, seguono con il loro gruppo"
        );
        relocate(&mut list, "a", None, &ids(&["c", "b", "a"])).unwrap();
        assert_eq!(shape(&list), [("c", Some("Alfa")), ("b", Some("Alfa")), ("a", None), ("z", Some("Alfa"))]);
    }

    /// Il gruppo si cambia prima dell'ordine: se l'ordine non e' valido non deve restare a meta'.
    #[test]
    fn a_move_with_an_invalid_order_changes_neither_memory_nor_disk() {
        let dir = temp_dir("atomic");
        let store = WorkspaceStore::default();
        store
            .update(&dir, |list| {
                list.extend([ws("a", Some("Alfa")), ws("b", None)]);
                Ok(())
            })
            .unwrap();
        let file = dir.join("workspaces.json");
        let before = std::fs::read_to_string(&file).unwrap();

        let error = store.update(&dir, |list| relocate(list, "b", Some("Alfa"), &ids(&["b", "ghost"]))).unwrap_err();

        assert_eq!(error, WORKSPACE_NOT_FOUND);
        assert_eq!(shape(&store.all()), [("a", Some("Alfa")), ("b", None)]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Uno store con questi workspace gia' salvati in `dir`.
    fn saved_store(dir: &Path, workspaces: Vec<Workspace>) -> WorkspaceStore {
        let store = WorkspaceStore::default();
        store
            .update(dir, |list| {
                *list = workspaces;
                Ok(())
            })
            .unwrap();
        store
    }

    /// Archivia o ripristina come il comando, poi rilegge tutto da disco come a un riavvio.
    fn set_archived_and_reload(store: &WorkspaceStore, dir: &Path, id: &str, archived: bool) -> WorkspaceStore {
        let saved = store
            .modify(dir, id, |ws| {
                apply_archived(ws, archived);
                Ok(())
            })
            .unwrap();
        assert_eq!(saved.archived, archived);
        let reloaded = WorkspaceStore::default();
        reloaded.load(dir);
        assert_eq!(reloaded.find(id).unwrap().archived, archived);
        reloaded
    }

    #[test]
    fn a_restored_workspace_goes_back_to_its_group() {
        let dir = temp_dir("restore");
        let store = saved_store(&dir, vec![ws("a", Some("Alfa")), ws("b", Some("Alfa")), ws("c", None)]);
        let expected = [("a", Some("Alfa")), ("b", Some("Alfa")), ("c", None)];

        let store = set_archived_and_reload(&store, &dir, "a", true);
        assert_eq!(shape(&store.all()), expected);
        let store = set_archived_and_reload(&store, &dir, "a", false);
        assert_eq!(shape(&store.all()), expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_restored_workspace_follows_a_group_renamed_while_it_was_archived() {
        let dir = temp_dir("restore-renamed");
        let store = saved_store(&dir, vec![ws("a", Some("Alfa")), ws("b", Some("Alfa"))]);

        let store = set_archived_and_reload(&store, &dir, "a", true);
        store.update(&dir, |list| rename(list, "Alfa", "Beta", false)).unwrap();
        let store = set_archived_and_reload(&store, &dir, "a", false);
        assert_eq!(shape(&store.all()), [("a", Some("Beta")), ("b", Some("Beta"))]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_only_member_of_a_group_brings_it_back_when_restored() {
        let dir = temp_dir("restore-only-member");
        let store = saved_store(&dir, vec![ws("a", Some("Alfa")), ws("b", None)]);

        let store = set_archived_and_reload(&store, &dir, "a", true);
        let store = set_archived_and_reload(&store, &dir, "a", false);
        assert_eq!(shape(&store.all()), [("a", Some("Alfa")), ("b", None)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_group_survives_a_reload_and_old_files_have_none() {
        let dir = temp_dir("reload");
        let old = r#"[{"id":"a","name":"a","kind":"windows","path":"C:\\a","created_at":1},
                      {"id":"b","name":"b","kind":"windows","path":"C:\\b","created_at":1}]"#;
        std::fs::write(dir.join("workspaces.json"), old).unwrap();
        let store = WorkspaceStore::default();
        store.load(&dir);
        assert_eq!(shape(&store.all()), [("a", None), ("b", None)]);

        store.update(&dir, |list| assign(list, &ids(&["b"]), Some("Alfa"))).unwrap();
        let reloaded = WorkspaceStore::default();
        reloaded.load(&dir);
        assert_eq!(shape(&reloaded.all()), [("a", None), ("b", Some("Alfa"))]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
