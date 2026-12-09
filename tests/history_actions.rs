use pitchee_desktop_rs::{history::HistoryStore, recording::Recording, result::AnalysisResult};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

fn fixture() -> (tempfile::TempDir, HistoryStore) {
    let root = tempfile::Builder::new()
        .prefix("pitchee-history-actions-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp/opencode")
        .unwrap();
    let store = HistoryStore::new(root.path().join("history"));
    (root, store)
}
fn add(store: &HistoryStore, timestamp: u64) -> String {
    let result = AnalysisResult::parse(include_str!("fixtures/native-feminization.json")).unwrap();
    store
        .append(
            &result,
            &Recording {
                samples: vec![0.25; 100],
                sample_rate: 100,
                channels: 1,
            },
            timestamp,
        )
        .unwrap()
        .id
}

#[test]
fn pin_persists_sorts_before_newer_records_and_never_changes_native_data() {
    let (root, store) = fixture();
    let older = add(&store, 1000);
    let newer = add(&store, 2000);
    let path = root.path().join("history").join(&older);
    let result = fs::read(path.join("result.json")).unwrap();
    let audio = fs::read(path.join("audio.wav")).unwrap();
    store.set_pinned(&older, true).unwrap();
    let reopened = HistoryStore::new(root.path().join("history"));
    let entries = reopened.list().unwrap().entries;
    assert_eq!(entries[0].id, older);
    assert!(entries[0].pinned);
    assert!(reopened.load(&older).unwrap().entry.pinned);
    reopened.set_pinned(&older, false).unwrap();
    assert_eq!(reopened.list().unwrap().entries[0].id, newer);
    assert_eq!(fs::read(path.join("result.json")).unwrap(), result);
    assert_eq!(fs::read(path.join("audio.wav")).unwrap(), audio);
}

#[test]
fn deletion_removes_only_selected_known_files_and_keeps_visit_markers() {
    let (root, store) = fixture();
    let first = add(&store, 1000);
    let second = add(&store, 2000);
    let day = store.record_opened_day(1798900000000).unwrap();
    let path = root.path().join("history").join(&first);
    fs::write(path.join("notes.txt"), b"not managed by the app").unwrap();
    store.set_pinned(&first, true).unwrap();
    store.delete(&first).unwrap();
    store.delete(&first).unwrap();
    assert!(store.load(&first).is_err());
    assert_eq!(store.list().unwrap().entries[0].id, second);
    assert_eq!(store.opened_days().unwrap().days, vec![day]);
    for file in ["entry.json", "result.json", "audio.wav", "pin.json"] {
        assert!(!path.join(file).exists());
    }
    assert_eq!(
        fs::read(path.join("notes.txt")).unwrap(),
        b"not managed by the app"
    );
    assert!(store.set_pinned(&first, true).is_err());
}

#[test]
fn deletion_rejects_traversal_and_symlinks_before_hiding_the_record() {
    let (root, store) = fixture();
    let id = add(&store, 1000);
    let outside = root.path().join("outside");
    fs::write(&outside, b"retained").unwrap();
    let audio = root.path().join("history").join(&id).join("audio.wav");
    fs::remove_file(&audio).unwrap();
    symlink(&outside, &audio).unwrap();
    assert!(store.delete(&id).is_err());
    assert_eq!(store.list().unwrap().entries.len(), 1);
    assert!(store.delete("../outside").is_err());
    assert!(store.set_pinned("../outside", true).is_err());
    symlink(root.path(), root.path().join("history/record-linked")).unwrap();
    assert!(store.delete("record-linked").is_err());
    assert_eq!(fs::read(outside).unwrap(), b"retained");
}

#[test]
fn deletion_finishes_a_previously_committed_partial_cleanup() {
    let (root, store) = fixture();
    let id = add(&store, 1000);
    let path = root.path().join("history").join(&id);
    fs::write(
        path.join("deleted.json"),
        br#"{"version":1,"deleted":true}"#,
    )
    .unwrap();
    fs::set_permissions(path.join("deleted.json"), fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_file(path.join("result.json")).unwrap();
    assert!(store.list().unwrap().entries.is_empty());
    assert!(
        !path.join("audio.wav").exists(),
        "listing resumes only the committed deletion"
    );
    store.delete(&id).unwrap();
    assert!(!path.join("audio.wav").exists());
    assert!(store.list().unwrap().entries.is_empty());
}

#[test]
fn pin_delete_interleaving_cannot_resurrect_a_record() {
    let (_root, store) = fixture();
    let id = add(&store, 1000);
    let writer = store.clone();
    let writer_id = id.clone();
    let thread = std::thread::spawn(move || {
        for pinned in [true, false, true] {
            let _ = writer.set_pinned(&writer_id, pinned);
        }
    });
    let _ = store.delete(&id);
    thread.join().unwrap();
    store.delete(&id).unwrap();
    assert!(store.list().unwrap().entries.is_empty());
    assert!(store.load(&id).is_err());
    assert!(store.set_pinned(&id, true).is_err());
}

#[test]
fn corrupt_pin_state_does_not_hide_results_or_get_overwritten() {
    let (root, store) = fixture();
    let id = add(&store, 1000);
    let path = root.path().join("history").join(&id).join("pin.json");
    fs::write(&path, b"broken pin").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let listing = store.list().unwrap();
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.warnings.len(), 1);
    assert!(store.load(&id).is_ok());
    assert!(store.set_pinned(&id, true).is_err());
    assert_eq!(fs::read(path).unwrap(), b"broken pin");
}
