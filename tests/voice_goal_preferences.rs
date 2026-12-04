use pitchee_desktop_rs::preferences::{ConfigStore, VoicePreference};
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
#[ignore = "explicit isolated screenshot setup"]
fn prepare_isolated_screenshot_preferences() {
    let directory = tempfile::Builder::new()
        .prefix("pitchee-more-screens-")
        .tempdir_in("/tmp/opencode")
        .unwrap()
        .keep();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let store = ConfigStore::new(directory.join("pitchee-desktop/voice_preferences.json"));
    store.complete(VoicePreference::Feminine).unwrap();
    eprintln!(
        "isolated screenshot XDG_CONFIG_HOME={}",
        directory.display()
    );
}

#[test]
fn preference_only_updates_retain_version_and_extra_keys_for_both_choices() {
    for version in [0, 1, 2, 9] {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Feminine).unwrap();
        fs::write(store.path(), format!(r#"{{"voice_preference":"feminine","onboarding_completed_version":{version},"extra":{{"keep":[1,true]}}}}"#)).unwrap();
        for preference in [VoicePreference::Masculine, VoicePreference::Feminine] {
            let snapshot = store.update_preference(preference).unwrap();
            assert_eq!(snapshot.voice_preference, Some(preference));
            assert_eq!(snapshot.onboarding_completed_version, version);
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap();
            assert_eq!(value["extra"], serde_json::json!({"keep":[1,true]}));
            assert_eq!(
                ConfigStore::new(store.path().to_owned()).load().unwrap(),
                snapshot
            );
            assert_eq!(
                fs::metadata(store.path()).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
}

#[test]
fn missing_store_update_does_not_complete_onboarding() {
    let directory = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(
        directory
            .path()
            .join("new/nested/pitchee-desktop/voice_preferences.json"),
    );
    assert!(
        !store
            .update_preference(VoicePreference::Masculine)
            .unwrap()
            .has_completed_onboarding()
    );
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap();
    assert!(value.get("onboarding_completed_version").is_none());
}

#[test]
fn preference_update_refuses_malformed_readonly_and_unsafe_existing_files() {
    let directory = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(
        directory
            .path()
            .join("pitchee-desktop/voice_preferences.json"),
    );
    store.complete(VoicePreference::Feminine).unwrap();
    for bytes in [
        b"broken".as_slice(),
        b"[]",
        br#"{"onboarding_completed_version":-1}"#,
        br#"{"voice_preference":true}"#,
    ] {
        fs::write(store.path(), bytes).unwrap();
        assert!(store.update_preference(VoicePreference::Masculine).is_err());
        assert_eq!(fs::read(store.path()).unwrap(), bytes);
    }
    let bytes = br#"{"voice_preference":"feminine","onboarding_completed_version":7}"#;
    fs::write(store.path(), bytes).unwrap();
    for mode in [0o400, 0o644] {
        fs::set_permissions(store.path(), fs::Permissions::from_mode(mode)).unwrap();
        assert!(store.update_preference(VoicePreference::Masculine).is_err());
        assert_eq!(fs::read(store.path()).unwrap(), bytes);
    }
    fs::set_permissions(store.path(), fs::Permissions::from_mode(0o600)).unwrap();
    let retained = directory.path().join("retained");
    fs::rename(store.path(), &retained).unwrap();
    std::os::unix::fs::symlink(&retained, store.path()).unwrap();
    assert!(store.update_preference(VoicePreference::Masculine).is_err());
    assert_eq!(fs::read(retained).unwrap(), bytes);
}

#[test]
fn unsafe_directory_hardlink_and_failed_update_preserve_bytes_and_permissions() {
    let directory = tempfile::tempdir().unwrap();
    fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let store = ConfigStore::new(
        directory
            .path()
            .join("pitchee-desktop/voice_preferences.json"),
    );
    store.complete(VoicePreference::Feminine).unwrap();
    let before = fs::read(store.path()).unwrap();
    let parent = store.path().parent().unwrap();
    fs::set_permissions(parent, fs::Permissions::from_mode(0o500)).unwrap();
    assert!(store.update_preference(VoicePreference::Masculine).is_err());
    assert_eq!(fs::read(store.path()).unwrap(), before);
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).unwrap();
    let linked = directory.path().join("linked");
    fs::hard_link(store.path(), &linked).unwrap();
    assert!(store.update_preference(VoicePreference::Masculine).is_err());
    assert_eq!(fs::read(store.path()).unwrap(), before);
    assert_eq!(fs::read_dir(parent).unwrap().count(), 1);
    fs::remove_file(linked).unwrap();
    let real = directory.path().join("real");
    fs::rename(parent, &real).unwrap();
    std::os::unix::fs::symlink(&real, parent).unwrap();
    assert!(store.update_preference(VoicePreference::Masculine).is_err());
    assert_eq!(
        fs::read(real.join("voice_preferences.json")).unwrap(),
        before
    );
    assert_eq!(
        fs::metadata(directory.path()).unwrap().permissions().mode() & 0o777,
        0o700
    );
}
