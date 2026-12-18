use super::*;
use crate::secrets::MemorySecrets;
use crate::telegram::TOKEN_ACCOUNT;
use chrono::TimeZone;
use std::sync::Mutex;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cc-legacy-cleanup-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 9, 30, 0).unwrap()
}

/// I nomi dei file della cartella, ordinati.
fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = match fs::read_dir(dir) {
        Ok(entries) => entries.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

const CONNECTORS_FILE: &str = r#"{"schema_version":1,"data":{"instances":[
{"id":"con-1700000000000-1","connector":"gmail"},
{"id":"con-1700000000000-2","connector":"telegram"},
{"id":"../escape","connector":"gmail"}
],"routes":[],"links":[]}}"#;

/// Una cartella dati di un utente 0.31 con HUB e connettori usati.
fn user_031(dir: &Path) {
    write(&dir.join(HUB_SETTINGS), r#"{"schema_version":1,"data":{"enabled":true}}"#);
    write(&dir.join(THREADS_DIR).join("general.json"), "general");
    write(&dir.join(THREADS_DIR).join("ws-1.json"), "ws-1");
    write(&dir.join(HUB_ATTACHMENTS_DIR).join("channels/ws-1/thr-1/att-1/a.txt"), "a");
    write(&dir.join(CONNECTORS), CONNECTORS_FILE);
    write(&dir.join(CONNECTOR_STATE_DIR).join("con-1700000000000-1.json"), "state");
    // Dati che non c'entrano: restano come sono.
    write(&dir.join("bots.json"), "bots");
    write(&dir.join("workspaces.json"), "workspaces");
}

/// I conti che un utente 0.31 con `CONNECTORS_FILE` deve togliere.
fn accounts_031() -> Vec<String> {
    let mut expected = vec![HUB_API_KEY_ACCOUNT.to_string()];
    for id in ["con-1700000000000-1", "con-1700000000000-2"] {
        for slot in ["client_secret", "refresh_token", "bot_token"] {
            expected.push(format!("connector-{id}-{slot}"));
        }
    }
    expected
}

#[test]
fn the_files_are_backed_up_and_removed_and_the_rest_is_left_to_the_background() {
    let dir = temp_dir("full");
    user_031(&dir);
    let pending = retire(&dir, now());

    let stamp = "bak-20261216-093000000";
    assert_eq!(
        files(&dir),
        [
            "bots.json".to_string(),
            CONNECTOR_STATE_DIR.into(),
            format!("connectors.json.{stamp}"),
            HUB_ATTACHMENTS_DIR.into(),
            format!("hub_settings.json.{stamp}"),
            THREADS_DIR.into(),
            "workspaces.json".into(),
        ],
        "the attachments are not removed on the main thread"
    );
    assert_eq!(fs::read_to_string(dir.join(format!("connectors.json.{stamp}"))).unwrap(), CONNECTORS_FILE);
    assert_eq!(files(&dir.join(THREADS_DIR)), [format!("general.json.{stamp}"), format!("ws-1.json.{stamp}")]);
    assert_eq!(fs::read_to_string(dir.join(THREADS_DIR).join(format!("ws-1.json.{stamp}"))).unwrap(), "ws-1");
    assert_eq!(files(&dir.join(CONNECTOR_STATE_DIR)), [format!("con-1700000000000-1.json.{stamp}")]);
    assert_eq!(fs::read_to_string(dir.join("bots.json")).unwrap(), "bots");
    assert_eq!(pending.attachments, Some(dir.join(HUB_ATTACHMENTS_DIR)));
    assert_eq!(pending.accounts, accounts_031(), "the instance with an invalid id is skipped");

    let store = MemorySecrets::default();
    store.set(HUB_API_KEY_ACCOUNT, "sk-1").unwrap();
    finish(&dir, pending, &store);
    assert!(!dir.join(HUB_ATTACHMENTS_DIR).exists());
    assert_eq!(store.get(HUB_API_KEY_ACCOUNT).unwrap(), None);
    assert!(dir.join(SECRETS_DONE).is_file());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_second_start_finds_nothing_to_do() {
    let dir = temp_dir("twice");
    user_031(&dir);
    finish(&dir, retire(&dir, now()), &MemorySecrets::default());
    let before = (files(&dir), files(&dir.join(THREADS_DIR)), files(&dir.join(CONNECTOR_STATE_DIR)));
    assert_eq!(retire(&dir, now()), Pending::default(), "nothing left, the keyring is not touched");
    let after = (files(&dir), files(&dir.join(THREADS_DIR)), files(&dir.join(CONNECTOR_STATE_DIR)));
    assert_eq!(after, before);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_fresh_install_never_touches_the_keyring() {
    let missing = std::env::temp_dir().join(format!("cc-legacy-cleanup-fresh-{}", std::process::id()));
    let _ = fs::remove_dir_all(&missing);
    assert_eq!(retire(&missing, now()), Pending::default());
    assert_eq!(files(&missing), [SECRETS_DONE], "only the marker is created");

    let empty = temp_dir("empty");
    assert_eq!(retire(&empty, now()), Pending::default());
    assert_eq!(files(&empty), [SECRETS_DONE]);
    fs::remove_dir_all(&missing).unwrap();
    fs::remove_dir_all(&empty).unwrap();
}

#[test]
fn the_hub_key_is_removed_even_without_other_hub_data() {
    let dir = temp_dir("key-only");
    write(&dir.join("bots.json"), "bots");
    let pending = retire(&dir, now());
    assert_eq!(pending, Pending { attachments: None, accounts: vec![HUB_API_KEY_ACCOUNT.to_string()] });
    assert_eq!(files(&dir), ["bots.json"], "no data file touched");

    let store = MemorySecrets::default();
    store.set(HUB_API_KEY_ACCOUNT, "sk-1").unwrap();
    finish(&dir, pending, &store);
    assert_eq!(store.get(HUB_API_KEY_ACCOUNT).unwrap(), None);
    assert_eq!(files(&dir), ["bots.json", SECRETS_DONE]);
    assert_eq!(retire(&dir, now()), Pending::default(), "the marker stops a second removal");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_the_attachments_left_are_removed_in_the_background() {
    let dir = temp_dir("attachments");
    write(&dir.join(HUB_ATTACHMENTS_DIR).join("staging/att-1/a.txt"), "a");
    let pending = retire(&dir, now());
    assert!(dir.join(HUB_ATTACHMENTS_DIR).exists(), "only checked on the main thread");
    assert_eq!(pending.attachments, Some(dir.join(HUB_ATTACHMENTS_DIR)));
    assert_eq!(pending.accounts, [HUB_API_KEY_ACCOUNT]);
    finish(&dir, pending, &MemorySecrets::default());
    assert_eq!(files(&dir), [SECRETS_DONE]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_keyring_error_leaves_no_marker_and_the_next_start_tries_again() {
    let dir = temp_dir("retry-keyring");
    user_031(&dir);
    finish(&dir, retire(&dir, now()), &MissingKeyring::default());
    assert!(!dir.join(SECRETS_DONE).exists());
    assert!(!dir.join(HUB_ATTACHMENTS_DIR).exists(), "the attachments go anyway");

    // `connectors.json` ormai e' solo nel backup: le istanze si leggono da li'.
    let pending = retire(&dir, now());
    assert_eq!(pending, Pending { attachments: None, accounts: accounts_031() });
    finish(&dir, pending, &MemorySecrets::default());
    assert!(dir.join(SECRETS_DONE).is_file());
    assert_eq!(retire(&dir, now()), Pending::default());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failed_backup_keeps_the_original_and_is_retried_at_the_next_start() {
    let dir = temp_dir("backup-fails");
    write(&dir.join(SECRETS_DONE), "");
    // Una cartella al posto del file: la copia del backup fallisce.
    fs::create_dir_all(dir.join(HUB_SETTINGS).join("dentro")).unwrap();
    retire(&dir, now());
    assert_eq!(files(&dir), [HUB_SETTINGS, SECRETS_DONE], "nothing removed, no backup");
    retire(&dir, now());
    assert_eq!(files(&dir), [HUB_SETTINGS, SECRETS_DONE], "the next start tries again");

    // Quando la copia torna possibile, il backup riesce.
    fs::remove_dir_all(dir.join(HUB_SETTINGS)).unwrap();
    write(&dir.join(HUB_SETTINGS), "hub");
    retire(&dir, now());
    assert_eq!(files(&dir), ["hub_settings.json.bak-20261216-093000000", SECRETS_DONE]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failed_removal_makes_a_new_backup_at_each_start_up_to_five() {
    let dir = temp_dir("remove-fails");
    write(&dir.join(HUB_SETTINGS), "hub");
    let in_use = |_: &Path| -> io::Result<()> { Err(io::Error::new(ErrorKind::PermissionDenied, "in uso")) };
    for start in 0..7 {
        retire_with(&dir, now() + chrono::Duration::seconds(start), &in_use);
    }
    let backups: Vec<String> = files(&dir).into_iter().filter(|n| n.starts_with("hub_settings.json.bak-")).collect();
    assert_eq!(backups.len(), 5, "preserve keeps the last five: {backups:?}");
    assert_eq!(backups[0], "hub_settings.json.bak-20261216-093002000");
    assert_eq!(fs::read_to_string(dir.join(HUB_SETTINGS)).unwrap(), "hub", "the original stays");

    // Quando la cancellazione riesce, l'originale sparisce e i backup restano.
    retire(&dir, now() + chrono::Duration::seconds(7));
    assert!(!dir.join(HUB_SETTINGS).exists());
    assert_eq!(files(&dir).iter().filter(|n| n.starts_with("hub_settings.json.bak-")).count(), 5);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn connectors_without_the_envelope_or_unreadable_are_still_retired() {
    let dir = temp_dir("connectors");
    write(&dir.join(CONNECTORS), r#"{"instances":[{"id":"con-1-1"}]}"#);
    let accounts = retire(&dir, now()).accounts;
    assert_eq!(accounts.len(), 1 + CONNECTOR_SLOTS.len());
    assert!(accounts[1..].iter().all(|a| a.starts_with("connector-con-1-1-")));

    let corrupt = temp_dir("connectors-corrupt");
    write(&corrupt.join(CONNECTORS), "{ non json");
    assert_eq!(retire(&corrupt, now()).accounts, [HUB_API_KEY_ACCOUNT], "no instance to read");
    assert_eq!(files(&corrupt), ["connectors.json.bak-20261216-093000000"], "the file is backed up anyway");
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&corrupt).unwrap();
}

#[test]
fn the_secrets_are_removed_and_the_others_kept() {
    let store = MemorySecrets::default();
    store.set(HUB_API_KEY_ACCOUNT, "sk-1").unwrap();
    store.set("connector-con-1-1-bot_token", "tok").unwrap();
    store.set("unrelated", "keep").unwrap();
    let accounts =
        [HUB_API_KEY_ACCOUNT, "connector-con-1-1-bot_token", "connector-con-1-1-client_secret"].map(String::from);
    assert!(forget_secrets(&store, &accounts), "a missing account is not an error");
    assert_eq!(store.get(HUB_API_KEY_ACCOUNT).unwrap(), None);
    assert_eq!(store.get("connector-con-1-1-bot_token").unwrap(), None);
    assert_eq!(store.get("unrelated").unwrap().as_deref(), Some("keep"));
}

#[test]
fn the_token_of_the_telegram_link_survives_the_cleanup() {
    let dir = temp_dir("telegram-token");
    user_031(&dir);
    let store = MemorySecrets::default();
    store.set(TOKEN_ACCOUNT, "tok").unwrap();
    for account in accounts_031() {
        store.set(&account, "old").unwrap();
    }
    let pending = retire(&dir, now());
    assert!(!pending.accounts.iter().any(|account| account == TOKEN_ACCOUNT));
    finish(&dir, pending, &store);
    assert!(accounts_031().iter().all(|account| store.get(account).unwrap().is_none()));
    assert_eq!(store.get(TOKEN_ACCOUNT).unwrap().as_deref(), Some("tok"));
    fs::remove_dir_all(&dir).unwrap();
}

/// Un portachiavi che manca (Linux senza Secret Service): ogni chiamata fallisce.
#[derive(Default)]
struct MissingKeyring(Mutex<usize>);

impl MissingKeyring {
    fn refuse<T>(&self) -> Result<T, String> {
        *self.0.lock().unwrap() += 1;
        Err("portachiavi del sistema: portachiavi non disponibile su questo sistema".to_string())
    }
}

impl SecretStore for MissingKeyring {
    fn get(&self, _account: &str) -> Result<Option<String>, String> {
        self.refuse()
    }

    fn set(&self, _account: &str, _secret: &str) -> Result<(), String> {
        self.refuse()
    }

    fn delete(&self, _account: &str) -> Result<(), String> {
        self.refuse()
    }
}

#[test]
fn a_missing_keyring_stops_at_the_first_error_without_failing() {
    let store = MissingKeyring::default();
    assert!(!forget_secrets(&store, &[HUB_API_KEY_ACCOUNT.to_string(), "connector-con-1-1-bot_token".to_string()]));
    assert_eq!(*store.0.lock().unwrap(), 1);
}
