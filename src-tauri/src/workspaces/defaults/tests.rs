use super::*;
use crate::workspaces::delivery::{DeliveryMode, MergeMethod};
use serde_json::{json, Value};
use std::path::PathBuf;

const FILE_NAME: &str = "workspace_defaults.json";

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cc-wsdefaults-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn new_workspace(defaults: WorkspaceDefaults) -> Workspace {
    defaults.new_workspace("ws-1".into(), "p".into(), TargetKind::Windows, "C:\\p".into())
}

/// Carica `raw` come file su disco con la static vera.
fn load_fixture(name: &str, raw: &str) -> (PathBuf, WorkspaceDefaultsStore) {
    let dir = temp_dir(name);
    std::fs::write(dir.join(FILE_NAME), raw).unwrap();
    let store = new_defaults_store();
    store.load(&dir);
    (dir, store)
}

#[test]
fn factory_defaults_leave_a_new_workspace_as_before() {
    let factory = WorkspaceDefaults::default();
    assert_eq!(factory.worker_permission, PermissionMode::AcceptEdits);
    assert_eq!(factory.delivery, Delivery::default());
    let ws = new_workspace(factory);
    assert_eq!(ws, Workspace::new("ws-1".into(), "p".into(), TargetKind::Windows, "C:\\p".into()));
}

#[test]
fn a_new_workspace_gets_a_copy_of_the_defaults() {
    let delivery = Delivery { mode: DeliveryMode::Pr, parallel: true, merge_method: MergeMethod::Rebase };
    let ws = new_workspace(WorkspaceDefaults { worker_permission: PermissionMode::Bypass, delivery });
    assert_eq!(ws.worker.permission, PermissionMode::Bypass);
    assert_eq!(ws.delivery, delivery);
    assert_eq!((ws.id.as_str(), ws.name.as_str(), ws.path.as_str()), ("ws-1", "p", "C:\\p"));
}

#[test]
fn parallel_without_branches_is_not_copied() {
    let delivery = Delivery { mode: DeliveryMode::Push, parallel: true, ..Default::default() };
    let ws = new_workspace(WorkspaceDefaults { delivery, ..Default::default() });
    assert_eq!(ws.delivery, Delivery { parallel: false, ..delivery });
}

#[test]
fn saved_defaults_survive_a_reload() {
    let dir = temp_dir("roundtrip");
    let store = new_defaults_store();
    let saved = store
        .update(&dir, |d| {
            d.worker_permission = PermissionMode::Plan;
            d.delivery.mode = DeliveryMode::LocalMerge;
            Ok(())
        })
        .unwrap();
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(FILE_NAME)).unwrap()).unwrap();
    assert_eq!(raw["schema_version"], 1);
    assert_eq!(raw["data"]["worker_permission"], "plan");
    assert_eq!(raw["data"]["delivery"]["mode"], "local_merge");
    let reloaded = new_defaults_store();
    reloaded.load(&dir);
    assert_eq!(reloaded.get(), saved);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_file_means_factory_values() {
    let dir = temp_dir("missing");
    let store = new_defaults_store();
    store.load(&dir);
    assert_eq!(store.get(), WorkspaceDefaults::default());
    assert!(!dir.join(FILE_NAME).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_corrupt_file_means_factory_values() {
    for (i, raw) in ["???", r#"{"delivery":{"mode":"yolo"}}"#, "[1]"].into_iter().enumerate() {
        let (dir, store) = load_fixture(&format!("corrupt-{i}"), raw);
        assert_eq!(store.get(), WorkspaceDefaults::default(), "{raw}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn an_unreadable_file_means_factory_values() {
    // Istanza locale: il blocco delle scritture e' appiccicoso per istanza.
    static LOCAL_FILE: JsonFile<WorkspaceDefaults> = JsonFile::new("workspace_defaults.json", &[adopt_envelope]);
    let dir = temp_dir("unreadable");
    std::fs::create_dir_all(dir.join(FILE_NAME)).unwrap();
    let store = JsonStore::new(&LOCAL_FILE);
    store.load(&dir);
    assert_eq!(store.get(), WorkspaceDefaults::default());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unknown_permission_in_the_file_is_never_more_permissive() {
    let raw = json!({"worker_permission": "root", "delivery": {"mode": "push"}}).to_string();
    let (dir, store) = load_fixture("unknown-permission", &raw);
    assert_eq!(store.get().worker_permission, PermissionMode::AcceptEdits);
    assert_eq!(store.get().delivery.mode, DeliveryMode::Push);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_values_from_the_frontend_are_refused() {
    for mode in ["", "root", "Bypass", "bypassPermissions"] {
        assert!(parse_worker_permission(mode).is_err(), "{mode}");
    }
    for delivery in [json!({"mode": "yolo"}), json!({"merge_method": "octopus"}), json!({"parallel": "si"})] {
        assert!(serde_json::from_value::<Delivery>(delivery.clone()).is_err(), "{delivery}");
    }
}

#[test]
fn applying_to_all_changes_only_permission_and_delivery() {
    let dir = temp_dir("apply-all");
    let store = WorkspaceStore::default();
    let mut custom = new_workspace(WorkspaceDefaults::default());
    custom.worker.rules = "niente test".into();
    custom.use_schedule = true;
    let mut archived = Workspace::new("ws-2".into(), "q".into(), TargetKind::Windows, "C:\\q".into());
    archived.archived = true;
    let before = vec![custom, archived];
    store
        .update(&dir, |list| {
            *list = before.clone();
            Ok(())
        })
        .unwrap();

    // `parallel` con il solo push non ha senso: si normalizza anche qui.
    let delivery = Delivery { mode: DeliveryMode::Push, parallel: true, ..Default::default() };
    let defaults = WorkspaceDefaults { worker_permission: PermissionMode::Bypass, delivery };
    let after = apply_to_all(&store, &dir, &defaults).unwrap();

    let mut expected = before;
    for ws in &mut expected {
        ws.worker.permission = PermissionMode::Bypass;
        ws.delivery = Delivery { parallel: false, ..delivery };
    }
    assert_eq!(after, expected);
    let reloaded = WorkspaceStore::default();
    reloaded.load(&dir);
    assert_eq!(reloaded.all(), expected);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_save_changes_no_workspace() {
    let dir = temp_dir("apply-all-failed");
    let store = WorkspaceStore::default();
    store
        .update(&dir, |list| {
            list.push(new_workspace(WorkspaceDefaults::default()));
            Ok(())
        })
        .unwrap();
    let before = store.all();
    // Un file al posto della cartella dei dati: il salvataggio non puo' riuscire.
    let not_a_dir = dir.join("occupato");
    std::fs::write(&not_a_dir, "").unwrap();
    let bypass = WorkspaceDefaults { worker_permission: PermissionMode::Bypass, ..Default::default() };
    assert!(apply_to_all(&store, &not_a_dir, &bypass).is_err());
    assert_eq!(store.all(), before);
    let _ = std::fs::remove_dir_all(&dir);
}
