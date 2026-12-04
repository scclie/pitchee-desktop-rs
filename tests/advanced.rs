use pitchee_desktop_rs::advanced::{
    AdvancedSettings, AdvancedUpdate, PitchChartStyle, gap_sensitivity, gap_threshold_ms,
};
use pitchee_desktop_rs::preferences::ConfigStore;
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt};

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/android_advanced.json")).unwrap()
}

#[test]
fn source_fixture_getters_and_native_thresholds_are_distinct() {
    for case in fixture()["cases"].as_array().unwrap() {
        let settings = AdvancedSettings::from_document(
            &case["raw"],
            case["processors"].as_u64().unwrap() as usize,
        )
        .unwrap();
        let core = settings.core;
        let expected = &case["core"];
        assert_eq!(core.threads(), expected[0].as_i64().unwrap() as i32);
        assert_eq!(core.min_f0_hz(), expected[1].as_f64().unwrap() as f32);
        assert_eq!(core.max_f0_hz(), expected[2].as_f64().unwrap() as f32);
        assert_eq!(core.min_confidence(), expected[3].as_f64().unwrap() as f32);
        let options = core.analyzer_options().unwrap();
        assert_eq!(options.threads(), core.threads());
        assert_eq!(options.min_f0_hz(), core.min_f0_hz());
        assert_eq!(
            options.max_f0_hz(),
            case["native_max"].as_f64().unwrap() as f32
        );
        assert_eq!(options.min_confidence(), core.min_confidence());
        assert_eq!(
            settings.pitch.chart_style().raw_value(),
            case["pitch"][0].as_str().unwrap()
        );
        assert_eq!(settings.pitch.gap_ms(), case["pitch"][1].as_i64().unwrap());
        assert_eq!(settings.pitch.f0_rate(), case["pitch"][2].as_i64().unwrap());
    }
}

#[test]
fn pure_processor_defaults_cover_zero_small_large_and_overflow() {
    for (processors, threads) in [
        (0, 1),
        (1, 1),
        (2, 1),
        (3, 2),
        (4, 3),
        (5, 3),
        (8, 6),
        (10, 7),
        (11, 8),
        (64, 8),
        (usize::MAX, 8),
    ] {
        let settings = AdvancedSettings::defaults_for_processors(processors);
        assert_eq!(settings.core.threads(), threads);
        assert_eq!(settings.core.min_f0_hz(), 75.0);
        assert_eq!(settings.core.max_f0_hz(), 350.0);
        assert_eq!(settings.core.min_confidence(), 0.9);
        assert_eq!(settings.pitch.chart_style(), PitchChartStyle::Curve);
        assert_eq!(
            (settings.pitch.gap_ms(), settings.pitch.f0_rate()),
            (200, 30)
        );
        settings.core.analyzer_options().unwrap();
    }
}

#[test]
fn sensitivity_matches_kotlin_rounding_and_clamped_inverse() {
    for case in fixture()["sensitivity_cases"].as_array().unwrap() {
        assert_eq!(
            gap_threshold_ms(case[0].as_f64().unwrap() as f32).unwrap(),
            case[1].as_i64().unwrap()
        );
    }
    for case in fixture()["inverse_cases"].as_array().unwrap() {
        assert_eq!(
            gap_sensitivity(case[0].as_i64().unwrap()),
            case[1].as_f64().unwrap() as f32
        );
    }
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(gap_threshold_ms(value).is_err());
    }
    for gap in 50..=1000 {
        assert_eq!(gap_threshold_ms(gap_sensitivity(gap)).unwrap(), gap);
    }
}

fn document(store: &ConfigStore) -> Value {
    serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap()
}

#[test]
fn field_updates_keep_raw_setter_values_and_return_getter_values() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::with_processors(dir.path().join("private/config.json"), 4);
    for (update, key, raw) in [
        (
            AdvancedUpdate::MinF0(2000.0),
            "core_min_f0_hz",
            json!(1000.0),
        ),
        (AdvancedUpdate::MaxF0(-10.0), "core_max_f0_hz", json!(50.0)),
        (
            AdvancedUpdate::Confidence(2.0),
            "core_min_confidence",
            json!(0.99f32),
        ),
        (AdvancedUpdate::Threads(99), "core_threads", json!(4)),
        (
            AdvancedUpdate::ChartStyle(PitchChartStyle::Dots),
            "pitch_chart_style",
            json!("DOTS"),
        ),
        (AdvancedUpdate::GapMs(-1), "pitch_gap_ms_v2", json!(50)),
        (
            AdvancedUpdate::F0Rate(100),
            "pitch_f0_sample_rate",
            json!(60),
        ),
    ] {
        let before = if store.path().exists() {
            document(&store)
        } else {
            json!({})
        };
        let saved = store.update_advanced(update).unwrap();
        let mut expected = before;
        expected[key] = raw;
        assert_eq!(document(&store), expected);
        assert_eq!(store.load().unwrap(), saved);
        saved.advanced.core.analyzer_options().unwrap();
    }
    let core = store.load().unwrap().advanced.core;
    assert_eq!((core.min_f0_hz(), core.max_f0_hz()), (980.0, 70.0));
    assert_eq!(core.analyzer_options().unwrap().max_f0_hz(), 1000.0);
    for (update, key, raw) in [
        (AdvancedUpdate::MinF0(-1.0), "core_min_f0_hz", json!(50.0)),
        (
            AdvancedUpdate::MaxF0(2000.0),
            "core_max_f0_hz",
            json!(1000.0),
        ),
        (
            AdvancedUpdate::Confidence(-1.0),
            "core_min_confidence",
            json!(0.3f32),
        ),
        (AdvancedUpdate::Threads(i64::MIN), "core_threads", json!(1)),
        (
            AdvancedUpdate::GapMs(i64::MAX),
            "pitch_gap_ms_v2",
            json!(1000),
        ),
        (
            AdvancedUpdate::F0Rate(i64::MIN),
            "pitch_f0_sample_rate",
            json!(20),
        ),
        (
            AdvancedUpdate::ChartStyle(PitchChartStyle::Curve),
            "pitch_chart_style",
            json!("CURVE"),
        ),
    ] {
        store.update_advanced(update).unwrap();
        assert_eq!(document(&store)[key], raw);
    }
}

#[test]
fn reset_and_updates_preserve_other_domains_unknown_fields_and_versions() {
    for version in [None, Some(0), Some(1), Some(2), Some(99)] {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::with_processors(dir.path().join("private/config.json"), 8);
        store.update_advanced(AdvancedUpdate::Threads(1)).unwrap();
        let mut initial = json!({"voice_preference":"masculine","theme_palette":"ocean","passage_source":"custom","passage_official_index":3,"passage_custom_text":"声 🎵","future":{"keep":true},"core_future":1,"pitch_gap_ms":1,"gap_ms":2,"pitch_chart_style":"DOTS","pitch_update_fps":58});
        if let Some(version) = version {
            initial["onboarding_completed_version"] = json!(version);
        }
        fs::write(store.path(), serde_json::to_vec(&initial).unwrap()).unwrap();
        let bytes = fs::read(store.path()).unwrap();
        let loaded = ConfigStore::with_processors(store.path().to_owned(), 8)
            .load()
            .unwrap();
        assert_eq!(loaded.advanced.pitch.f0_rate(), 58);
        assert_eq!(fs::read(store.path()).unwrap(), bytes);
        store.update_advanced(AdvancedUpdate::MinF0(400.0)).unwrap();
        let mut expected = initial.clone();
        expected["core_min_f0_hz"] = json!(400.0);
        assert_eq!(document(&store), expected);
        store.update_advanced(AdvancedUpdate::F0Rate(35)).unwrap();
        expected.as_object_mut().unwrap().remove("pitch_update_fps");
        expected["pitch_f0_sample_rate"] = json!(35);
        assert_eq!(document(&store), expected);
        store.update_advanced(AdvancedUpdate::GapMs(300)).unwrap();
        let saved = store.update_advanced(AdvancedUpdate::Reset).unwrap();
        initial.as_object_mut().unwrap().remove("pitch_update_fps");
        assert_eq!(document(&store), initial);
        assert_eq!(saved.onboarding_completed_version, version.unwrap_or(0));
        assert_eq!(saved.advanced.core.threads(), 6);
        assert_eq!(saved.advanced.core.min_f0_hz(), 75.0);
        assert_eq!(saved.advanced.pitch.chart_style(), PitchChartStyle::Dots);
        assert_eq!(
            (
                saved.advanced.pitch.gap_ms(),
                saved.advanced.pitch.f0_rate()
            ),
            (200, 30)
        );
        assert_eq!(store.load().unwrap(), saved);
    }
}

#[test]
fn invalid_document_types_and_nonfinite_updates_are_recoverable_without_writes() {
    for key in [
        "core_threads",
        "core_min_f0_hz",
        "core_max_f0_hz",
        "core_min_confidence",
        "pitch_chart_style",
        "pitch_gap_ms_v2",
        "pitch_f0_sample_rate",
        "pitch_update_fps",
    ] {
        for invalid in [Value::Null, json!(true), json!([]), json!({}), json!("bad")] {
            if key == "pitch_chart_style" && invalid.is_string() {
                continue;
            }
            let mut value = json!({});
            value[key] = invalid;
            assert!(
                AdvancedSettings::from_document(&value, 4).is_err(),
                "{value}"
            );
        }
    }
    for key in [
        "core_threads",
        "pitch_gap_ms_v2",
        "pitch_f0_sample_rate",
        "pitch_update_fps",
    ] {
        let mut value = json!({});
        value[key] = json!(1.5);
        assert!(AdvancedSettings::from_document(&value, 4).is_err());
    }
    assert!(AdvancedSettings::from_document(&json!({"core_min_f0_hz":1e300}), 4).is_err());
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::with_processors(dir.path().join("private/config.json"), 4);
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for update in [
            AdvancedUpdate::MinF0(value),
            AdvancedUpdate::MaxF0(value),
            AdvancedUpdate::Confidence(value),
        ] {
            assert!(store.update_advanced(update).is_err());
            assert!(!store.path().parent().unwrap().exists());
        }
    }
    store.update_advanced(AdvancedUpdate::Threads(2)).unwrap();
    for bytes in [
        b"broken".as_slice(),
        br#"{"core_threads":false}"#,
        br#"{"pitch_gap_ms_v2":null}"#,
    ] {
        fs::write(store.path(), bytes).unwrap();
        assert!(store.load().is_err());
        assert!(store.update_advanced(AdvancedUpdate::Reset).is_err());
        assert_eq!(fs::read(store.path()).unwrap(), bytes);
    }
    fs::write(store.path(), b"{}").unwrap();
    fs::set_permissions(store.path(), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(store.update_advanced(AdvancedUpdate::Threads(1)).is_err());
    assert_eq!(fs::read(store.path()).unwrap(), b"{}");
}

#[test]
fn independent_options_snapshots_need_no_worker_or_native_instance() {
    let first =
        AdvancedSettings::from_document(&json!({"core_min_f0_hz":80,"core_max_f0_hz":400}), 4)
            .unwrap()
            .core
            .analyzer_options()
            .unwrap();
    let second = AdvancedSettings::from_document(
        &json!({"core_threads":1,"core_min_f0_hz":300,"core_max_f0_hz":100}),
        4,
    )
    .unwrap()
    .core
    .analyzer_options()
    .unwrap();
    assert_eq!(
        (first.threads(), first.min_f0_hz(), first.max_f0_hz()),
        (3, 80.0, 400.0)
    );
    assert_eq!(
        (second.threads(), second.min_f0_hz(), second.max_f0_hz()),
        (1, 300.0, 320.0)
    );
}

#[test]
fn all_normalized_frequency_cases_convert_without_adjusting_source_values() {
    for min in [
        -100.0, 49.0, 50.0, 50.000_004, 75.0, 300.125, 979.999_94, 980.0, 1000.0, 2000.0,
    ] {
        for max in [-100.0, 50.0, 69.0, 70.0, 350.0, 999.0, 1000.0, 2000.0] {
            for confidence in [-1.0, 0.3, 0.75, 0.99, 2.0] {
                let settings = AdvancedSettings::from_document(&json!({"core_threads":u64::MAX,"core_min_f0_hz":min,"core_max_f0_hz":max,"core_min_confidence":confidence}),usize::MAX).unwrap();
                let options = settings.core.analyzer_options().unwrap();
                assert_eq!(options.threads(), 8);
                assert_eq!(options.min_f0_hz(), (min as f32).clamp(50.0, 980.0));
                assert_eq!(settings.core.max_f0_hz(), (max as f32).clamp(70.0, 1000.0));
                assert_eq!(
                    options.max_f0_hz(),
                    ((max as f32).clamp(70.0, 1000.0)).max((min as f32).clamp(50.0, 980.0) + 20.0)
                );
                assert_eq!(
                    options.min_confidence(),
                    (confidence as f32).clamp(0.3, 0.99)
                );
            }
        }
    }
}

#[test]
fn reset_removes_all_recognized_keys_including_unmigrated_alias_only() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::with_processors(dir.path().join("private/config.json"), 0);
    assert_eq!(store.load().unwrap().advanced.core.threads(), 1);
    assert!(!store.path().parent().unwrap().exists());
    store.update_advanced(AdvancedUpdate::Threads(1)).unwrap();
    for rate in [
        json!({"pitch_update_fps":57}),
        json!({"pitch_f0_sample_rate":22,"pitch_update_fps":57}),
    ] {
        let mut initial = json!({"core_threads":8,"core_min_f0_hz":500,"core_max_f0_hz":70,"core_min_confidence":0.4,"pitch_gap_ms_v2":100,"pitch_chart_style":"future","pitch_gap_ms":null,"future":[1,2]});
        initial
            .as_object_mut()
            .unwrap()
            .extend(rate.as_object().unwrap().clone());
        fs::write(store.path(), serde_json::to_vec(&initial).unwrap()).unwrap();
        let saved = store.update_advanced(AdvancedUpdate::Reset).unwrap();
        assert_eq!(saved.advanced, AdvancedSettings::defaults_for_processors(0));
        assert_eq!(
            document(&store),
            json!({"pitch_chart_style":"future","pitch_gap_ms":null,"future":[1,2]})
        );
    }
}

#[test]
fn existing_domain_updates_and_concurrent_clones_preserve_advanced_raw_and_alias() {
    use pitchee_desktop_rs::{
        design::palette::Palette, passages::PassageSource, preferences::VoicePreference,
    };
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::with_processors(dir.path().join("private/config.json"), 4);
    store.update_advanced(AdvancedUpdate::Threads(2)).unwrap();
    let advanced = json!({"core_min_f0_hz":1000,"core_max_f0_hz":50,"pitch_update_fps":59,"pitch_chart_style":"DOTS"});
    fs::write(store.path(), serde_json::to_vec(&advanced).unwrap()).unwrap();
    store.complete(VoicePreference::Feminine).unwrap();
    store.update_passage_source(PassageSource::Custom).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            store
                .update_advanced(AdvancedUpdate::Confidence(0.7))
                .unwrap()
        });
        scope.spawn(|| store.clone().update_palette(Palette::Ocean).unwrap());
        scope.spawn(|| store.update_preference(VoicePreference::Masculine).unwrap());
        scope.spawn(|| store.update_passage_custom("声 🎵").unwrap());
    });
    let raw = document(&store);
    for (key, value) in advanced.as_object().unwrap() {
        assert_eq!(&raw[key], value);
    }
    let saved = store.load().unwrap();
    assert_eq!(saved.voice_preference, Some(VoicePreference::Masculine));
    assert_eq!(saved.theme_palette, Palette::Ocean);
    assert_eq!(saved.passages.custom_text, "声 🎵");
    assert_eq!(saved.advanced.core.min_confidence(), 0.7);
    assert_eq!(saved.advanced.pitch.f0_rate(), 59);
    assert!(
        !raw.as_object()
            .unwrap()
            .contains_key("pitch_f0_sample_rate")
    );
}

#[test]
fn advanced_updates_refuse_symlinks_hardlinks_and_unsafe_directories() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target.json");
    fs::write(&target, b"{}").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    let store = ConfigStore::with_processors(dir.path().join("private/config.json"), 4);
    fs::create_dir(store.path().parent().unwrap()).unwrap();
    fs::set_permissions(
        store.path().parent().unwrap(),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    symlink(&target, store.path()).unwrap();
    assert!(store.update_advanced(AdvancedUpdate::Threads(1)).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"{}");
    fs::remove_file(store.path()).unwrap();
    fs::hard_link(&target, store.path()).unwrap();
    assert!(store.update_advanced(AdvancedUpdate::Reset).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"{}");
    fs::remove_file(store.path()).unwrap();
    fs::set_permissions(
        store.path().parent().unwrap(),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert!(store.update_advanced(AdvancedUpdate::Threads(1)).is_err());
    assert!(!store.path().exists());
}
