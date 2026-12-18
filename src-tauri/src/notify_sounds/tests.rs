//! Test delle operazioni sui suoni di notifica, su una cartella temporanea.

use super::*;
use crate::wav::tests::wav;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cc-sounds-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const HALF_SECOND: CustomSound = CustomSound { duration_ms: 500 };

#[test]
fn defaults_have_no_custom_sound() {
    assert_eq!(new_store().get(), NotifySounds::default());
    let parsed: NotifySounds = serde_json::from_str("{}").unwrap();
    assert_eq!(parsed, NotifySounds::default());
    assert_eq!(NotifySoundKind::parse("ding").unwrap(), NotifySoundKind::Ding);
    assert_eq!(NotifySoundKind::parse("attention").unwrap(), NotifySoundKind::Attention);
    assert_eq!(NotifySoundKind::parse("completion").unwrap(), NotifySoundKind::Completion);
    assert_eq!(
        parsed.completion_notifications,
        CompletionNotifications { group: true, goal: false, milestone: true, sound: true }
    );
    assert!(NotifySoundKind::parse("../ding").is_err());
}

#[test]
fn save_writes_the_file_and_survives_a_reload() {
    let dir = temp_dir("save");
    let store = new_store();
    let bytes = wav(8_000, 4_000);
    let sounds = save(&dir, &store, NotifySoundKind::Attention, &bytes).unwrap();
    assert_eq!(sounds, NotifySounds { attention: Some(HALF_SECOND), ..NotifySounds::default() });
    assert_eq!(std::fs::read(dir.join("sounds").join("attention.wav")).unwrap(), bytes);
    let reloaded = new_store();
    reloaded.load(&dir);
    assert_eq!(effective(&dir, &reloaded), sounds);
    assert_eq!(read(&dir, &reloaded, NotifySoundKind::Attention).unwrap(), bytes);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sounds_are_independent() {
    let dir = temp_dir("independent");
    let store = new_store();
    save(&dir, &store, NotifySoundKind::Ding, &wav(8_000, 4_000)).unwrap();
    save(&dir, &store, NotifySoundKind::Attention, &wav(8_000, 8_000)).unwrap();
    let all = save(&dir, &store, NotifySoundKind::Completion, &wav(8_000, 4_000)).unwrap();
    assert_eq!(all.ding, Some(HALF_SECOND));
    assert_eq!(all.attention, Some(CustomSound { duration_ms: 1000 }));
    assert_eq!(all.completion, Some(HALF_SECOND));
    let after = reset(&dir, &store, NotifySoundKind::Ding).unwrap();
    assert_eq!(
        after,
        NotifySounds {
            attention: Some(CustomSound { duration_ms: 1000 }),
            completion: Some(HALF_SECOND),
            ..NotifySounds::default()
        }
    );
    assert!(dir.join("sounds").join("attention.wav").is_file());
    assert!(dir.join("sounds").join("completion.wav").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_invalid_file_keeps_the_previous_sound() {
    let dir = temp_dir("invalid");
    let store = new_store();
    let good = wav(8_000, 4_000);
    save(&dir, &store, NotifySoundKind::Ding, &good).unwrap();
    for bad in [b"ID3 non e' un wav".to_vec(), wav(8_000, 8_000 * 9)] {
        assert!(save(&dir, &store, NotifySoundKind::Ding, &bad).is_err());
    }
    assert_eq!(store.get().ding, Some(HALF_SECOND));
    assert_eq!(std::fs::read(dir.join("sounds").join("ding.wav")).unwrap(), good);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reset_deletes_the_file_and_tolerates_a_missing_one() {
    let dir = temp_dir("reset");
    let store = new_store();
    save(&dir, &store, NotifySoundKind::Ding, &wav(8_000, 4_000)).unwrap();
    assert_eq!(reset(&dir, &store, NotifySoundKind::Ding).unwrap(), NotifySounds::default());
    assert!(!dir.join("sounds").join("ding.wav").exists());
    assert!(read(&dir, &store, NotifySoundKind::Ding).is_err());
    assert_eq!(reset(&dir, &store, NotifySoundKind::Ding).unwrap(), NotifySounds::default());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_or_corrupt_files_fall_back_to_the_default() {
    let dir = temp_dir("fallback");
    let store = new_store();
    save(&dir, &store, NotifySoundKind::Ding, &wav(8_000, 4_000)).unwrap();
    save(&dir, &store, NotifySoundKind::Attention, &wav(8_000, 4_000)).unwrap();
    std::fs::remove_file(dir.join("sounds").join("ding.wav")).unwrap();
    std::fs::write(dir.join("sounds").join("attention.wav"), b"RIFF rovinato").unwrap();
    assert_eq!(effective(&dir, &store), NotifySounds::default());
    assert!(read(&dir, &store, NotifySoundKind::Ding).is_err());
    assert!(read(&dir, &store, NotifySoundKind::Attention).is_err());
    // Le impostazioni non cambiano: un nuovo salvataggio ripristina il suono.
    assert_eq!(store.get().ding, Some(HALF_SECOND));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_default_sound_has_no_bytes_to_read() {
    let dir = temp_dir("default-read");
    let store = new_store();
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::write(dir.join("sounds").join("ding.wav"), wav(8_000, 10)).unwrap();
    assert!(read(&dir, &store, NotifySoundKind::Ding).unwrap_err().contains("non è personalizzato"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saving_leaves_no_temporary_file_behind() {
    let dir = temp_dir("no-tmp");
    let store = new_store();
    save(&dir, &store, NotifySoundKind::Ding, &wav(8_000, 4_000)).unwrap();
    save(&dir, &store, NotifySoundKind::Ding, &wav(8_000, 2_000)).unwrap();
    let names: Vec<String> = std::fs::read_dir(dir.join("sounds"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["ding.wav".to_string()]);
    assert_eq!(store.get().ding, Some(CustomSound { duration_ms: 250 }));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_write_keeps_the_previous_settings() {
    let dir = temp_dir("write-fails");
    let store = new_store();
    // Al posto della cartella dei suoni c'e' un file: la scrittura non puo' riuscire.
    std::fs::write(dir.join("sounds"), b"").unwrap();
    assert!(save(&dir, &store, NotifySoundKind::Attention, &wav(8_000, 4_000)).is_err());
    assert_eq!(store.get(), NotifySounds::default());
    assert!(!dir.join("notify_sounds.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
