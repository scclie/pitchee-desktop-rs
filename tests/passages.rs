use pitchee_desktop_rs::{
    passages::{OFFICIAL, PassageSettings, PassageSource},
    preferences::{ConfigStore, VoicePreference},
};
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn kotlin_control_whitespace_drives_fallback_and_durable_trim() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("private/preferences.json"));
    store.update_passage_source(PassageSource::Custom).unwrap();
    for (blank, trimmed) in [
        ("\u{1c}\u{1d}\u{1e}\u{1f}", ""),
        ("\u{85}", "\u{85}"),
        ("\u{2003}", ""),
    ] {
        let settings = PassageSettings {
            source: PassageSource::Custom,
            official_index: 2,
            custom_text: blank.into(),
        };
        assert_eq!(
            settings.active(Some(5)).text,
            if trimmed.is_empty() {
                OFFICIAL[2].text
            } else {
                blank
            }
        );
        let saved = store.update_passage_custom(blank).unwrap();
        assert_eq!(saved.passages.custom_text, trimmed);
        assert_eq!(store.load().unwrap().passages.custom_text, trimmed);
        let text = format!("{blank}声{blank}");
        let saved = store.update_passage_custom(&text).unwrap();
        assert_eq!(
            saved.passages.custom_text,
            if trimmed.is_empty() {
                "声".to_owned()
            } else {
                text
            }
        );
    }
}

#[test]
fn active_passage_keeps_custom_title_and_stored_fallback_index() {
    let mut settings = PassageSettings::default();
    assert_eq!(settings.active(Some(5)).title, "Sunk Cost");
    settings.official_index = 1;
    settings.source = PassageSource::Custom;
    settings.custom_text = "\u{2003}\n".into();
    assert_eq!(settings.active(Some(5)).title, "Custom passage");
    assert_eq!(settings.active(Some(5)).text, OFFICIAL[1].text);
    settings.custom_text = "声 🎵\nsecond".into();
    assert_eq!(settings.active(None).text, "声 🎵\nsecond");
}

#[test]
fn source_fixture_checks_all_complete_passages() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/android_passages.json")).unwrap();
    assert_eq!(OFFICIAL.len(), 6);
    for (passage, expected) in OFFICIAL.iter().zip(fixture["passages"].as_array().unwrap()) {
        assert_eq!(passage.title, expected["title"].as_str().unwrap());
        assert_eq!(passage.text, expected["text"].as_str().unwrap());
    }
}

#[test]
fn passage_field_writes_preserve_future_keys_and_restart_unicode() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("private/preferences.json"));
    store.complete(VoicePreference::Feminine).unwrap();
    fs::write(store.path(), br#"{"voice_preference":"masculine","onboarding_completed_version":99,"theme_palette":"ocean","future":{"keep":true}}"#).unwrap();
    store.update_passage_source(PassageSource::Custom).unwrap();
    store.update_passage_index(99).unwrap();
    store
        .update_passage_custom("\u{2003}声 e\u{301} 🎵\nnext\u{2003}")
        .unwrap();
    let restarted = ConfigStore::new(store.path().to_owned());
    let snapshot = restarted.load().unwrap();
    assert_eq!(snapshot.passages.source, PassageSource::Custom);
    assert_eq!(snapshot.passages.official_index, 5);
    assert_eq!(snapshot.passages.custom_text, "声 e\u{301} 🎵\nnext");
    assert_eq!(snapshot.onboarding_completed_version, 99);
    assert_eq!(snapshot.voice_preference, Some(VoicePreference::Masculine));
    let document: serde_json::Value =
        serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap();
    assert_eq!(document["future"]["keep"], true);
    assert_eq!(document["theme_palette"], "ocean");
    std::thread::scope(|scope| {
        scope.spawn(|| store.update_preference(VoicePreference::Feminine).unwrap());
        scope.spawn(|| {
            store
                .update_palette(pitchee_desktop_rs::design::palette::Palette::Rose)
                .unwrap()
        });
        scope.spawn(|| store.clone().update_passage_index(2).unwrap());
    });
    let updated = store.load().unwrap();
    assert_eq!(updated.passages.custom_text, "声 e\u{301} 🎵\nnext");
    assert_eq!(updated.passages.source, PassageSource::Custom);
    assert_eq!(updated.passages.official_index, 2);
    assert_eq!(updated.onboarding_completed_version, 99);
    assert_eq!(updated.voice_preference, Some(VoicePreference::Feminine));
    assert_eq!(
        updated.theme_palette,
        pitchee_desktop_rs::design::palette::Palette::Rose
    );
    fs::write(store.path(), b"broken").unwrap();
    assert!(store.update_passage_index(0).is_err());
    assert_eq!(fs::read(store.path()).unwrap(), b"broken");
    fs::set_permissions(store.path(), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        store
            .update_passage_source(PassageSource::Official)
            .is_err()
    );
}

#[test]
fn passage_raw_defaults_clamping_and_wrong_types_never_write_on_load() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().join("private/preferences.json"));
    store.complete(VoicePreference::Feminine).unwrap();
    for (raw, index) in [
        ("-9", 0),
        ("999999", 5),
        ("18446744073709551615", 5),
        ("0", 0),
    ] {
        let bytes = format!("{{\"passage_source\":\"unknown\",\"passage_official_index\":{raw}}}");
        fs::write(store.path(), &bytes).unwrap();
        let settings = store.load().unwrap().passages;
        assert_eq!(settings.source, PassageSource::Official);
        assert_eq!(settings.official_index, index);
        assert_eq!(settings.custom_text, "");
        assert_eq!(fs::read_to_string(store.path()).unwrap(), bytes);
    }
    for raw in [
        r#"{"passage_source":42}"#,
        r#"{"passage_official_index":"1"}"#,
        r#"{"passage_custom_text":false}"#,
        r#"{"passage_source":null}"#,
        r#"{"passage_official_index":null}"#,
        r#"{"passage_custom_text":null}"#,
    ] {
        fs::write(store.path(), raw).unwrap();
        assert!(store.load().is_err());
        assert!(store.update_passage_custom("safe").is_err());
        assert_eq!(fs::read_to_string(store.path()).unwrap(), raw);
    }
}
