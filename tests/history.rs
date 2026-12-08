use pitchee_desktop_rs::{history::HistoryStore, recording::Recording, result::AnalysisResult};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

fn root() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("pitchee-history-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp/opencode")
        .unwrap()
}
fn recording() -> Recording {
    Recording {
        samples: vec![0.25, -0.5, 1., -1.],
        sample_rate: 2,
        channels: 2,
    }
}
fn result() -> AnalysisResult {
    AnalysisResult::parse(include_str!("fixtures/native-feminization.json")).unwrap()
}

#[test]
fn saved_analysis_and_audio_survive_reopening_without_overwriting_same_timestamp() {
    let dir = root();
    let store = HistoryStore::new(dir.path().join("history"));
    let first = store.append(&result(), &recording(), 1000).unwrap();
    let second = store.append(&result(), &recording(), 1000).unwrap();
    assert_ne!(first.id, second.id);
    let store = HistoryStore::new(dir.path().join("history"));
    assert_eq!(store.list().unwrap().entries.len(), 2);
    let opened = store.load(&first.id).unwrap();
    assert_eq!(opened.result, result());
    assert_eq!(opened.audio.unwrap().samples, recording().samples);
    for entry in [&first, &second] {
        let path = dir.path().join("history").join(&entry.id);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o700
        );
        for file in ["entry.json", "result.json", "audio.wav"] {
            assert_eq!(
                fs::metadata(path.join(file)).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
}

#[test]
fn failed_append_and_corrupt_entry_do_not_remove_valid_history() {
    let dir = root();
    let store = HistoryStore::new(dir.path().join("history"));
    let saved = store.append(&result(), &recording(), 1000).unwrap();
    let mut invalid = recording();
    invalid.samples[0] = f32::NAN;
    assert!(store.append(&result(), &invalid, 2000).is_err());
    assert_eq!(store.list().unwrap().entries.len(), 1);
    fs::create_dir(dir.path().join("history/record-broken")).unwrap();
    fs::set_permissions(
        dir.path().join("history/record-broken"),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    fs::write(
        dir.path().join("history/record-broken/entry.json"),
        b"not json",
    )
    .unwrap();
    let listing = store.list().unwrap();
    assert_eq!(listing.entries[0].id, saved.id);
    assert_eq!(listing.warnings.len(), 1);
    assert!(store.load("../outside").is_err());
}

#[test]
fn missing_or_symlink_audio_does_not_hide_the_result_or_follow_external_paths() {
    let dir = root();
    let store = HistoryStore::new(dir.path().join("history"));
    let entry = store.append(&result(), &recording(), 1000).unwrap();
    let path = dir.path().join("history").join(&entry.id).join("audio.wav");
    fs::remove_file(&path).unwrap();
    assert!(store.load(&entry.id).unwrap().audio.is_none());
    let outside = dir.path().join("outside");
    fs::write(&outside, b"untouched").unwrap();
    symlink(&outside, &path).unwrap();
    assert!(store.load(&entry.id).unwrap().audio.is_none());
    assert_eq!(fs::read(outside).unwrap(), b"untouched");
}

#[test]
fn root_symlinks_and_nonprivate_directories_are_rejected_without_chmod() {
    let dir = root();
    let target = root();
    symlink(target.path(), dir.path().join("linked")).unwrap();
    assert!(
        HistoryStore::new(dir.path().join("linked"))
            .append(&result(), &recording(), 0)
            .is_err()
    );
    fs::create_dir(dir.path().join("public")).unwrap();
    fs::set_permissions(dir.path().join("public"), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        HistoryStore::new(dir.path().join("public"))
            .append(&result(), &recording(), 0)
            .is_err()
    );
    assert_eq!(
        fs::metadata(dir.path().join("public"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
}

#[test]
fn raw_native_fields_are_retained_and_dates_are_explicit_utc() {
    let dir = root();
    let store = HistoryStore::new(dir.path().join("history"));
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/native-feminization.json")).unwrap();
    value["future_native_field"] = serde_json::json!({"preserve":true});
    let text = value.to_string();
    let decoded = AnalysisResult::parse(&text).unwrap();
    let entry = store.append(&decoded, &recording(), 1709164800000).unwrap();
    assert_eq!(store.load(&entry.id).unwrap().result.raw_json, text);
    assert_eq!(
        pitchee_desktop_rs::history::format_timestamp_utc(0),
        "1970-01-01 00:00 UTC"
    );
    assert_eq!(
        pitchee_desktop_rs::history::format_timestamp_utc(1709164800000),
        "2024-02-29 00:00 UTC"
    );
}

#[test]
fn summary_mismatch_is_reported_without_rewriting_saved_result() {
    let dir = root();
    let store = HistoryStore::new(dir.path().join("history"));
    let entry = store.append(&result(), &recording(), 0).unwrap();
    let path = dir.path().join("history").join(&entry.id);
    let original = fs::read(path.join("result.json")).unwrap();
    let mut metadata: serde_json::Value =
        serde_json::from_slice(&fs::read(path.join("entry.json")).unwrap()).unwrap();
    metadata["score"] = serde_json::json!(1.);
    fs::write(path.join("entry.json"), metadata.to_string()).unwrap();
    assert!(store.load(&entry.id).is_err());
    assert_eq!(fs::read(path.join("result.json")).unwrap(), original);
}

#[test]
fn older_records_recover_variation_from_their_preserved_native_json() {
    let dir = root();
    let store = HistoryStore::new(dir.path().join("history"));
    let entry = store.append(&result(), &recording(), 0).unwrap();
    let path = dir
        .path()
        .join("history")
        .join(&entry.id)
        .join("entry.json");
    let mut metadata: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    metadata.as_object_mut().unwrap().remove("variation_hz");
    fs::write(path, metadata.to_string()).unwrap();
    assert_eq!(store.list().unwrap().entries[0].variation_hz, Some(10.));
    assert_eq!(store.load(&entry.id).unwrap().entry.variation_hz, Some(10.));
}
