use pitchee_desktop_rs::{
    core::{LivePitch, SpectrumFrame},
    live_history::{LiveStore, SaveAttempt},
    realtime::{Phase, Snapshot},
    recording::Recording,
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    sync::Arc,
};

fn fixture() -> (tempfile::TempDir, LiveStore, Snapshot) {
    let root = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp/opencode")
        .unwrap();
    let store = LiveStore::new(root.path().join("live"));
    let data = Snapshot {
        phase: Phase::Paused,
        elapsed: 1.,
        pitch: vec![
            LivePitch {
                seconds: 0.1,
                hz: Some(200.),
                confidence: 0.95,
            },
            LivePitch {
                seconds: 0.2,
                hz: None,
                confidence: 0.1,
            },
        ],
        spectra: vec![Arc::new(SpectrumFrame {
            seconds: 0.2,
            magnitudes: vec![-20., -40.],
            first_bin: 10,
            bin_hz: 3.90625,
            peak_hz: 200.,
            centroid_hz: 300.,
            rolloff_hz: 1000.,
            flatness: 0.2,
        })],
        audio: Some(Arc::new(Recording {
            samples: vec![0.25; 100],
            sample_rate: 100,
            channels: 1,
        })),
        error: None,
    };
    (root, store, data)
}

#[test]
fn private_round_trip_and_retry_preserve_native_frames_and_publish_once() {
    let (root, store, data) = fixture();
    let mut attempt = SaveAttempt::new(1234);
    let entry = store.save(&data, &mut attempt).unwrap();
    let reopened = LiveStore::new(root.path().join("live"));
    assert_eq!(reopened.list().unwrap().entries.len(), 1);
    let loaded = reopened.load(&entry.id).unwrap();
    assert_eq!(loaded.entry.mean_hz, Some(200.));
    assert_eq!(loaded.data.pitch, data.pitch);
    assert_eq!(loaded.data.spectra, data.spectra);
    assert_eq!(
        loaded.data.audio.unwrap().samples,
        data.audio.as_ref().unwrap().samples
    );
    assert_eq!(store.save(&data, &mut attempt).unwrap().id, entry.id);
    assert_eq!(store.list().unwrap().entries.len(), 1);
    let path = root.path().join("live").join(entry.id);
    assert_eq!(
        fs::metadata(path.join("session.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[test]
fn missing_audio_keeps_curves_and_symlinks_never_read_external_files() {
    let (root, store, data) = fixture();
    let entry = store.save(&data, &mut SaveAttempt::new(1234)).unwrap();
    let path = root.path().join("live").join(&entry.id);
    fs::remove_file(path.join("audio.wav")).unwrap();
    let loaded = store.load(&entry.id).unwrap();
    assert!(loaded.data.audio.is_none());
    assert!(loaded.audio_error.is_some());
    let outside = root.path().join("outside");
    fs::write(&outside, b"retained").unwrap();
    fs::remove_file(path.join("frames.json")).unwrap();
    symlink(&outside, path.join("frames.json")).unwrap();
    assert!(store.load(&entry.id).is_err());
    assert!(store.load("../outside").is_err());
    assert_eq!(fs::read(outside).unwrap(), b"retained");
    assert_eq!(store.list().unwrap().entries.len(), 1);
}

#[test]
fn failures_keep_attempt_retryable_and_malformed_frames_never_publish() {
    let (root, _store, mut data) = fixture();
    let blocked = root.path().join("blocked");
    fs::write(&blocked, b"untouched").unwrap();
    let store = LiveStore::new(blocked.clone());
    let mut attempt = SaveAttempt::new(2000);
    assert!(store.save(&data, &mut attempt).is_err());
    fs::rename(&blocked, root.path().join("retained")).unwrap();
    assert!(store.save(&data, &mut attempt).is_ok());
    data.pitch[0].hz = Some(f32::NAN);
    assert!(store.save(&data, &mut SaveAttempt::new(2001)).is_err());
    assert_eq!(store.list().unwrap().entries.len(), 1);
    assert_eq!(
        fs::read(root.path().join("retained")).unwrap(),
        b"untouched"
    );
}

#[test]
fn dashboard_baseline_includes_session_means_without_inventing_assessments() {
    use pitchee_desktop_rs::dashboard::{Range, Selection};
    let (_root, store, data) = fixture();
    store.save(&data, &mut SaveAttempt::new(1000)).unwrap();
    let mut future = data.clone();
    future.pitch[0].hz = Some(400.);
    store.save(&future, &mut SaveAttempt::new(5000)).unwrap();
    let entries = store.list().unwrap().entries;
    let selection = Selection::build_with_live(&[], &entries, Range::All, 3000).unwrap();
    assert_eq!(selection.pitch_average, Some(200.));
    assert!(selection.visible.is_empty() && selection.daily.is_empty());
    let analysis = pitchee_desktop_rs::history::HistoryEntry {
        id: "analysis".into(),
        timestamp_ms: 2000,
        pinned: false,
        profile: "feminization".into(),
        score: 60.,
        timbre: 50.,
        naturalness: 70.,
        mean_hz: Some(100.),
        variation_hz: None,
        duration_seconds: 1.,
    };
    let selection = Selection::build_with_live(&[analysis], &entries, Range::All, 3000).unwrap();
    assert_eq!(selection.pitch_average, Some(150.));
    assert_eq!(selection.visible.len(), 1);
}

#[test]
fn native_fractional_timestamps_and_float32_values_survive_disk_round_trip() {
    let (_root, store, mut data) = fixture();
    data.pitch = (1..100)
        .map(|index| LivePitch {
            seconds: index as f64 / 123.4567,
            hz: Some(100. + (index * 37 % 100) as f32 / 10.),
            confidence: 0.93,
        })
        .collect();
    let mut attempt = SaveAttempt::new(1234);
    let entry = store.save(&data, &mut attempt).unwrap();
    let loaded = store.load(&entry.id).unwrap();
    assert_eq!(loaded.data.pitch, data.pitch);
    assert!(store.save(&data, &mut attempt).is_ok());
}
