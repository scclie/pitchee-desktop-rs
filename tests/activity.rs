use pitchee_desktop_rs::calendar::{LocalDate, month_cells, shift_month};
use pitchee_desktop_rs::history::HistoryStore;
use std::{fs, os::unix::fs::PermissionsExt};

fn date(year: i32, month: u8, day: u8) -> LocalDate {
    LocalDate { year, month, day }
}

#[test]
fn month_grid_preserves_leap_days_week_start_and_complete_weeks() {
    let february = month_cells(date(2024, 2, 1), 0).unwrap();
    assert_eq!(february.len(), 35);
    assert_eq!(&february[..4], &[None; 4]);
    assert_eq!(february[4], Some(date(2024, 2, 1)));
    assert_eq!(february[32], Some(date(2024, 2, 29)));
    assert_eq!(
        month_cells(date(2024, 2, 1), 1).unwrap()[3],
        Some(date(2024, 2, 1))
    );
    assert_eq!(month_cells(date(2026, 2, 1), 0).unwrap().len(), 28);
    assert_eq!(month_cells(date(2023, 7, 1), 0).unwrap().len(), 42);
    assert!(month_cells(date(2026, 13, 1), 0).is_err());
    assert_eq!(date(2024, 2, 29).label(), "2024 February 29 Thursday");
}

#[test]
fn activity_keeps_all_assessments_for_a_day_instead_of_only_the_daily_best() {
    use pitchee_desktop_rs::{
        calendar::{local_date, range_start},
        dashboard::Activity,
        history::HistoryEntry,
    };
    let timestamp = 1798900000000;
    let start = range_start(timestamp, 1).unwrap() as u64;
    let entry = |time: u64, score: f64| HistoryEntry {
        pinned: false,
        id: time.to_string(),
        timestamp_ms: time,
        duration_seconds: 6.,
        score,
        timbre: 80.,
        naturalness: 80.,
        mean_hz: Some(200.),
        variation_hz: None,
        profile: "feminization".into(),
    };
    let entries = [entry(start + 1000, 90.), entry(start + 2000, 10.)];
    let selected = local_date(timestamp).unwrap();
    let opened = date(2020, 1, 1);
    let activity = Activity::build(&entries, &[opened], selected).unwrap();
    assert_eq!(activity.selected(selected), &[1, 0]);
    assert!(activity.recorded.contains(&selected));
    assert!(!activity.opened.contains(&selected));
    assert_eq!(activity.earliest_month, opened);
}

#[test]
fn corrupt_and_symlink_day_markers_do_not_overwrite_data_or_hide_valid_days() {
    use std::os::unix::fs::symlink;
    let root = tempfile::Builder::new()
        .prefix("pitchee-activity-errors-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp/opencode")
        .unwrap();
    let path = root.path().join("history");
    let store = HistoryStore::new(path.clone());
    let timestamp = 1798900000000;
    let day = store.record_opened_day(timestamp).unwrap();
    let broken = path.join("opened-2020-01-01.json");
    fs::write(&broken, b"broken").unwrap();
    let other = pitchee_desktop_rs::calendar::range_start(timestamp, 2).unwrap() as u64;
    let other_day = pitchee_desktop_rs::calendar::local_date(other).unwrap();
    let outside = root.path().join("outside");
    fs::write(&outside, b"retained").unwrap();
    let linked = path.join(format!(
        "opened-{:04}-{:02}-{:02}.json",
        other_day.year, other_day.month, other_day.day
    ));
    symlink(&outside, linked).unwrap();
    assert!(store.record_opened_day(other).is_err());
    let listing = store.opened_days().unwrap();
    assert_eq!(listing.days, vec![day]);
    assert_eq!(listing.warnings.len(), 2);
    assert_eq!(fs::read(outside).unwrap(), b"retained");
    assert_eq!(fs::read(broken).unwrap(), b"broken");
}

#[test]
fn month_navigation_handles_year_edges_without_changing_selected_dates() {
    assert_eq!(
        shift_month(date(2026, 1, 1), -1).unwrap(),
        date(2025, 12, 1)
    );
    assert_eq!(shift_month(date(2026, 12, 1), 1).unwrap(), date(2027, 1, 1));
    assert!(shift_month(date(1, 1, 1), -1).is_err());
}

#[test]
fn opened_days_are_private_idempotent_and_survive_reopening() {
    let root = tempfile::Builder::new()
        .prefix("pitchee-activity-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp/opencode")
        .unwrap();
    let path = root.path().join("history");
    let store = HistoryStore::new(path.clone());
    let now = 1798900000000;
    let day = store.record_opened_day(now).unwrap();
    store.record_opened_day(now + 1000).unwrap();
    let reopened = HistoryStore::new(path.clone());
    assert_eq!(reopened.opened_days().unwrap().days, vec![day]);
    assert!(reopened.list().unwrap().entries.is_empty());
    let files: Vec<_> = fs::read_dir(path).unwrap().map(Result::unwrap).collect();
    assert_eq!(files.len(), 1);
    assert_eq!(
        files[0].metadata().unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn simultaneous_visits_publish_one_complete_marker() {
    let root = tempfile::Builder::new()
        .prefix("pitchee-activity-race-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp/opencode")
        .unwrap();
    let store = HistoryStore::new(root.path().join("history"));
    let mut workers = Vec::new();
    for _ in 0..8 {
        let store = store.clone();
        workers.push(std::thread::spawn(move || {
            store.record_opened_day(1798900000000).unwrap()
        }));
    }
    let day = workers.remove(0).join().unwrap();
    for worker in workers {
        assert_eq!(worker.join().unwrap(), day);
    }
    let listing = store.opened_days().unwrap();
    assert_eq!(listing.days, vec![day]);
    assert!(listing.warnings.is_empty());
}
