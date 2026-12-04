use pitchee_desktop_rs::{
    design::palette::Palette,
    preferences::{ConfigStore, VoicePreference},
};
use std::{fs, os::unix::fs::PermissionsExt};

fn store() -> (tempfile::TempDir, ConfigStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("pitchee-desktop/voice_preferences.json"));
    store.complete(VoicePreference::Feminine).unwrap();
    (dir, store)
}

#[test]
fn palette_legacy_defaults_and_exact_ids_restart_without_rewriting_fallbacks() {
    let (_dir, store) = store();
    for (raw, expected) in [
        (None, Palette::Coral),
        (Some("other"), Palette::Coral),
        (Some("Ocean"), Palette::Coral),
        (Some("coral"), Palette::Coral),
        (Some("rose"), Palette::Rose),
        (Some("ocean"), Palette::Ocean),
        (Some("forest"), Palette::Forest),
        (Some("indigo"), Palette::Indigo),
        (Some("amber"), Palette::Amber),
    ] {
        let value = match raw {
            Some(raw) => serde_json::json!({"theme_palette":raw}),
            None => serde_json::json!({}),
        };
        fs::write(store.path(), value.to_string()).unwrap();
        let before = fs::read(store.path()).unwrap();
        assert_eq!(
            ConfigStore::new(store.path().into())
                .load()
                .unwrap()
                .theme_palette,
            expected
        );
        assert_eq!(fs::read(store.path()).unwrap(), before);
    }
}

#[test]
fn palette_roundtrip_preserves_goal_versions_and_unknown_keys_in_both_directions() {
    let (_dir, store) = store();
    for version in [None, Some(0), Some(2), Some(99)] {
        let mut document =
            serde_json::json!({"voice_preference":"masculine","extra":{"future":[1,true]}});
        if let Some(version) = version {
            document["onboarding_completed_version"] = version.into();
        }
        fs::write(store.path(), document.to_string()).unwrap();
        for palette in Palette::ALL {
            let saved = store.update_palette(palette).unwrap();
            assert_eq!(saved.theme_palette, palette);
            assert_eq!(saved.effective_preference(), VoicePreference::Masculine);
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap();
            assert_eq!(
                value["onboarding_completed_version"],
                document["onboarding_completed_version"]
            );
            assert_eq!(value["extra"], document["extra"]);
            assert_eq!(value["theme_palette"], palette.storage_id());
            assert_eq!(ConfigStore::new(store.path().into()).load().unwrap(), saved);
            assert_eq!(
                store
                    .update_preference(VoicePreference::Feminine)
                    .unwrap()
                    .theme_palette,
                palette
            );
            assert_eq!(
                store
                    .complete(VoicePreference::Masculine)
                    .unwrap()
                    .theme_palette,
                palette
            );
            // restore the version for the next palette update
            fs::write(store.path(), document.to_string()).unwrap();
        }
    }
}

#[test]
fn palette_invalid_fields_and_private_paths_never_overwrite_existing_bytes() {
    let (_dir, store) = store();
    for raw in ["null", "3", "true", "[]", "{}"] {
        let bytes = format!(r#"{{"theme_palette":{raw}}}"#);
        fs::write(store.path(), &bytes).unwrap();
        assert!(store.load().is_err());
        assert!(store.update_palette(Palette::Ocean).is_err());
        assert!(store.update_preference(VoicePreference::Masculine).is_err());
        assert!(store.complete(VoicePreference::Masculine).is_err());
        assert_eq!(fs::read_to_string(store.path()).unwrap(), bytes);
    }
    fs::write(store.path(), "{}").unwrap();
    fs::set_permissions(store.path(), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(store.update_palette(Palette::Ocean).is_err());
    assert_eq!(fs::read_to_string(store.path()).unwrap(), "{}");
}

#[test]
fn palette_refuses_corruption_symlinks_hardlinks_and_unsafe_directories() {
    use std::os::unix::fs::symlink;
    let (_dir, store) = store();
    fs::write(store.path(), b"broken").unwrap();
    assert!(store.update_palette(Palette::Ocean).is_err());
    assert_eq!(fs::read(store.path()).unwrap(), b"broken");
    fs::write(store.path(), b"{}").unwrap();
    let outside = tempfile::tempdir().unwrap();
    let linked = outside.path().join("linked");
    fs::hard_link(store.path(), &linked).unwrap();
    assert!(store.update_palette(Palette::Ocean).is_err());
    assert_eq!(fs::read(&linked).unwrap(), b"{}");
    fs::remove_file(store.path()).unwrap();
    symlink(&linked, store.path()).unwrap();
    assert!(store.update_palette(Palette::Ocean).is_err());
    fs::remove_file(store.path()).unwrap();
    let parent = store.path().parent().unwrap();
    fs::remove_dir(parent).unwrap();
    symlink(outside.path(), parent).unwrap();
    assert!(store.update_palette(Palette::Ocean).is_err());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    fs::remove_file(parent).unwrap();
    fs::create_dir(parent).unwrap();
    fs::set_permissions(parent, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(store.update_palette(Palette::Ocean).is_err());
    assert!(!store.path().exists());
}
