use pitchee_desktop_rs::preferences::{ConfigStore, Snapshot, VoicePreference, config_path};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

#[test]
fn exact_choices_fallback_and_version_gate() {
    for (raw, expected) in [
        (Some("masculine"), Some(VoicePreference::Masculine)),
        (Some("feminine"), Some(VoicePreference::Feminine)),
        (Some("Feminine"), None),
        (Some("other"), None),
        (None, None),
    ] {
        assert_eq!(VoicePreference::from_raw(raw), expected);
    }
    assert_eq!(VoicePreference::Masculine.raw_value(), "masculine");
    assert_eq!(VoicePreference::Feminine.raw_value(), "feminine");
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("pitchee-desktop/voice_preferences.json"));
    assert_eq!(store.load().unwrap(), Snapshot::default());
    assert!(!store.path().exists());
    assert_eq!(
        Snapshot::default().effective_preference(),
        VoicePreference::Feminine
    );
    for (version, completed) in [(0, false), (1, false), (2, true), (99, true)] {
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        fs::set_permissions(
            store.path().parent().unwrap(),
            fs::Permissions::from_mode(0o700),
        )
        .unwrap();
        fs::write(
            store.path(),
            format!(r#"{{"voice_preference":"unknown","onboarding_completed_version":{version}}}"#),
        )
        .unwrap();
        fs::set_permissions(store.path(), fs::Permissions::from_mode(0o600)).unwrap();
        let snapshot = store.load().unwrap();
        assert_eq!(snapshot.has_completed_onboarding(), completed);
        assert_eq!(snapshot.effective_preference(), VoicePreference::Feminine);
    }
}

#[test]
fn xdg_resolver_is_pure_and_retains_legacy_identity() {
    assert_eq!(
        config_path(Some(Path::new("/isolated")), None).unwrap(),
        Path::new("/isolated/pitchee-desktop/voice_preferences.json")
    );
    for xdg in [None, Some(Path::new("relative")), Some(Path::new(""))] {
        assert_eq!(
            config_path(xdg, Some(Path::new("/home/example"))).unwrap(),
            Path::new("/home/example/.config/pitchee-desktop/voice_preferences.json")
        );
    }
    for home in [None, Some(Path::new("")), Some(Path::new("relative"))] {
        assert!(config_path(None, home).is_err());
    }
}

#[test]
fn private_atomic_roundtrip_and_corruption_preservation() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("pitchee-desktop/voice_preferences.json"));
    for preference in [VoicePreference::Masculine, VoicePreference::Feminine] {
        store.complete(preference).unwrap();
        let snapshot = store.load().unwrap();
        assert!(snapshot.has_completed_onboarding());
        assert_eq!(snapshot.effective_preference(), preference);
        assert_eq!(
            fs::metadata(store.path()).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(store.path().parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    fs::write(store.path(), b"broken json").unwrap();
    assert!(store.load().is_err());
    assert!(store.complete(VoicePreference::Masculine).is_err());
    assert_eq!(fs::read(store.path()).unwrap(), b"broken json");
    assert_eq!(
        fs::read_dir(store.path().parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn unsafe_paths_and_unreadable_files_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let app = dir.path().join("pitchee-desktop");
    symlink(outside.path(), &app).unwrap();
    let store = ConfigStore::new(app.join("voice_preferences.json"));
    assert!(store.load().is_err());
    assert!(store.complete(VoicePreference::Feminine).is_err());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    fs::remove_file(&app).unwrap();
    store.complete(VoicePreference::Feminine).unwrap();
    fs::set_permissions(store.path(), fs::Permissions::from_mode(0o000)).unwrap();
    assert!(store.load().is_err());
    assert!(store.complete(VoicePreference::Masculine).is_err());
    fs::remove_file(store.path()).unwrap();
    symlink(outside.path().join("missing"), store.path()).unwrap();
    assert!(store.load().is_err());
    assert!(store.complete(VoicePreference::Masculine).is_err());
}

#[test]
fn failed_atomic_save_preserves_previous_bytes_and_ancestor_permissions() {
    let directory = tempfile::tempdir().unwrap();
    fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o755)).unwrap();
    let store = ConfigStore::new(
        directory
            .path()
            .join("pitchee-desktop/voice_preferences.json"),
    );
    store.complete(VoicePreference::Masculine).unwrap();
    let before = fs::read(store.path()).unwrap();
    fs::set_permissions(
        store.path().parent().unwrap(),
        fs::Permissions::from_mode(0o500),
    )
    .unwrap();
    assert!(store.complete(VoicePreference::Feminine).is_err());
    assert_eq!(fs::read(store.path()).unwrap(), before);
    assert_eq!(
        fs::metadata(directory.path()).unwrap().permissions().mode() & 0o777,
        0o755
    );
    fs::set_permissions(
        store.path().parent().unwrap(),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    assert_eq!(
        fs::read_dir(store.path().parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn invalid_json_shapes_are_recoverable_and_missing_fields_follow_source_defaults() {
    let directory = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(
        directory
            .path()
            .join("pitchee-desktop/voice_preferences.json"),
    );
    store.complete(VoicePreference::Masculine).unwrap();
    for bytes in [
        "[]",
        "null",
        r#"{"voice_preference":3}"#,
        r#"{"onboarding_completed_version":-1}"#,
        r#"{"onboarding_completed_version":"2"}"#,
    ] {
        fs::write(store.path(), bytes).unwrap();
        assert!(store.load().is_err());
        assert!(store.complete(VoicePreference::Feminine).is_err());
        assert_eq!(fs::read_to_string(store.path()).unwrap(), bytes);
    }
    fs::write(store.path(), "{}").unwrap();
    assert_eq!(store.load().unwrap(), Snapshot::default());
    fs::write(
        store.path(),
        r#"{"voice_preference":null,"onboarding_completed_version":2}"#,
    )
    .unwrap();
    let snapshot = store.load().unwrap();
    assert!(snapshot.has_completed_onboarding());
    assert_eq!(snapshot.effective_preference(), VoicePreference::Feminine);
    fs::hard_link(store.path(), directory.path().join("linked")).unwrap();
    assert!(store.load().is_err());
    assert!(store.complete(VoicePreference::Masculine).is_err());
}
