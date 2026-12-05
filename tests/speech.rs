use pitchee_desktop_rs::speech::{
    AssessmentPolicy, FrameWindow, SOURCE_CHUNK_FRAMES, SOURCE_SAMPLE_RATE, SpeechInterval,
    SpeechIntervalTracker, TimingError, VadWindowPlanner,
};
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/android_speech_policy.json")).unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
}

fn bounds(value: &Value) -> Option<FrameWindow> {
    (!value.is_null()).then(|| FrameWindow {
        start_frame: value[0].as_u64().unwrap(),
        end_frame: value[1].as_u64().unwrap(),
    })
}

#[test]
fn source_union_fixture_counts_bridged_gaps_and_preserves_negative_spans() {
    for case in fixture()["unions"].as_array().unwrap() {
        let mut tracker = SpeechIntervalTracker::default();
        for pair in case["input"].as_array().unwrap() {
            tracker.add(pair[0].as_f64().unwrap(), pair[1].as_f64().unwrap());
        }
        let expected: Vec<_> = case["merged"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| SpeechInterval {
                start_seconds: pair[0].as_f64().unwrap(),
                end_seconds: pair[1].as_f64().unwrap(),
            })
            .collect();
        assert_eq!(tracker.intervals(), expected, "{}", case["name"]);
        close(tracker.total_seconds(), case["total"].as_f64().unwrap());
    }
}

#[test]
fn invalid_additions_leave_prior_state_unchanged_and_clear_resets() {
    let mut tracker = SpeechIntervalTracker::default();
    close(tracker.add(1.0, 3.0), 2.0);
    for (start, end) in [
        (0.0, 0.0),
        (3.0, 2.0),
        (f64::NAN, 4.0),
        (0.0, f64::NAN),
        (f64::NEG_INFINITY, 0.0),
        (0.0, f64::INFINITY),
        (f64::INFINITY, 4.0),
        (0.0, f64::NEG_INFINITY),
    ] {
        close(tracker.add(start, end), 2.0);
        assert_eq!(
            tracker.intervals(),
            [SpeechInterval {
                start_seconds: 1.0,
                end_seconds: 3.0
            }]
        );
    }
    tracker.clear();
    assert!(tracker.intervals().is_empty());
    close(tracker.total_seconds(), 0.0);
    close(tracker.add(-1.0, 1.0), 2.0);
}

#[test]
fn every_permutation_and_duplicate_has_the_same_sorted_union() {
    let input = [(4.0, 5.0), (0.0, 1.0), (0.5, 2.0), (2.001, 3.0)];
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let order = [a, b, c, d];
                    if (0..4).any(|i| (i + 1..4).any(|j| order[i] == order[j])) {
                        continue;
                    }
                    let mut tracker = SpeechIntervalTracker::default();
                    for index in order.into_iter().chain(order) {
                        tracker.add(input[index].0, input[index].1);
                    }
                    assert_eq!(
                        tracker.intervals(),
                        [
                            SpeechInterval {
                                start_seconds: 0.0,
                                end_seconds: 3.0
                            },
                            SpeechInterval {
                                start_seconds: 4.0,
                                end_seconds: 5.0
                            },
                        ]
                    );
                    close(tracker.total_seconds(), 4.0);
                }
            }
        }
    }
}

#[test]
fn adjacent_float_values_at_epsilon_keep_the_source_comparison() {
    let boundary = 1.0_f64 + 0.001;
    for (start, count) in [
        (boundary.next_down(), 1),
        (boundary, 1),
        (boundary.next_up(), 2),
    ] {
        let mut tracker = SpeechIntervalTracker::default();
        tracker.add(0.0, 1.0);
        tracker.add(start, 2.0);
        assert_eq!(tracker.intervals().len(), count);
        close(
            tracker.total_seconds(),
            if count == 1 { 2.0 } else { 3.0 - start },
        );
    }
}

#[test]
fn source_window_fixture_uses_chunk_ends_and_retains_step_remainders() {
    for case in fixture()["windows"].as_array().unwrap() {
        let mut planner = VadWindowPlanner::new(16000).unwrap();
        for (chunk, event) in case["chunks"]
            .as_array()
            .unwrap()
            .iter()
            .zip(case["events"].as_array().unwrap())
        {
            assert_eq!(
                planner.ingest_frames(chunk.as_u64().unwrap()).unwrap(),
                bounds(event)
            );
        }
        assert_eq!(planner.force_snapshot(), bounds(&case["force"]));
        assert_eq!(planner.force_snapshot(), bounds(&case["force"]));
    }
}

#[test]
fn source_400_frame_chunks_emit_partial_then_rolling_windows() {
    let mut planner = VadWindowPlanner::new(SOURCE_SAMPLE_RATE).unwrap();
    for chunk in 1..=48 {
        let expected = match chunk {
            12 => Some(FrameWindow {
                start_frame: 0,
                end_frame: 4800,
            }),
            24 => Some(FrameWindow {
                start_frame: 0,
                end_frame: 9600,
            }),
            36 => Some(FrameWindow {
                start_frame: 0,
                end_frame: 14400,
            }),
            48 => Some(FrameWindow {
                start_frame: 4800,
                end_frame: 19200,
            }),
            _ => None,
        };
        assert_eq!(
            planner.ingest_frames(SOURCE_CHUNK_FRAMES).unwrap(),
            expected
        );
    }
    assert_eq!(planner.snapshot_seconds(), Some((0.3, 1.2)));
}

#[test]
fn zero_force_reset_and_overflow_do_not_invent_frames_or_corrupt_remainder() {
    let mut planner = VadWindowPlanner::new(16000).unwrap();
    assert_eq!(planner.force_snapshot(), None);
    assert_eq!(planner.snapshot_seconds(), None);
    assert_eq!(planner.ingest_frames(0), Ok(None));
    planner.ingest_frames(u64::MAX - 1).unwrap();
    let before = planner.force_snapshot();
    assert_eq!(planner.ingest_frames(2), Err(TimingError::FrameOverflow));
    assert_eq!(planner.force_snapshot(), before);
    assert_eq!(planner.captured_frames(), u64::MAX - 1);
    assert_eq!(planner.ingest_frames(1), Ok(None));
    assert_eq!(planner.captured_frames(), u64::MAX);
    planner.reset();
    assert_eq!(planner.captured_frames(), 0);
    assert_eq!(planner.force_snapshot(), None);
    assert_eq!(planner.ingest_frames(4799), Ok(None));
    assert_eq!(
        planner.ingest_frames(u64::MAX),
        Err(TimingError::FrameOverflow)
    );
    assert_eq!(planner.ingest_frames(0), Ok(None));
    assert_eq!(
        planner.force_snapshot(),
        Some(FrameWindow {
            start_frame: 0,
            end_frame: 4799
        })
    );
    assert_eq!(
        planner.force_snapshot(),
        Some(FrameWindow {
            start_frame: 0,
            end_frame: 4799
        })
    );
    assert_eq!(
        planner.ingest_frames(1),
        Ok(Some(FrameWindow {
            start_frame: 0,
            end_frame: 4800
        }))
    );
}

#[test]
fn frame_clock_supports_44100_and_does_not_count_stereo_samples_as_frames() {
    let mut planner = VadWindowPlanner::new(44100).unwrap();
    // a stereo chunk of 26460 interleaved samples has 13230 complete frames
    assert_eq!(
        planner.ingest_frames(13230),
        Ok(Some(FrameWindow {
            start_frame: 0,
            end_frame: 13230
        }))
    );
    assert_eq!(planner.snapshot_seconds(), Some((0.0, 0.3)));
    planner.ingest_frames(39690).unwrap();
    assert_eq!(
        planner.force_snapshot(),
        Some(FrameWindow {
            start_frame: 13230,
            end_frame: 52920
        })
    );
    assert_eq!(planner.snapshot_seconds(), Some((0.3, 1.2)));
}

#[test]
fn invalid_and_unrepresentable_rates_are_explicit_and_minimum_rate_uses_truncation() {
    for rate in [0, 1, 2, 3, u64::MAX / 900 + 1, u64::MAX] {
        assert_eq!(
            VadWindowPlanner::new(rate).unwrap_err(),
            TimingError::InvalidSampleRate
        );
    }
    let mut planner = VadWindowPlanner::new(4).unwrap();
    assert_eq!(
        planner.ingest_frames(1),
        Ok(Some(FrameWindow {
            start_frame: 0,
            end_frame: 1
        }))
    );
    planner.ingest_frames(3).unwrap();
    assert_eq!(
        planner.force_snapshot(),
        Some(FrameWindow {
            start_frame: 1,
            end_frame: 4
        })
    );
    assert_eq!(planner.snapshot_seconds(), Some((0.25, 1.0)));
    for rate in [0, u64::MAX, u64::MAX / 60 + 1] {
        assert_eq!(
            AssessmentPolicy::new(rate).unwrap_err(),
            TimingError::InvalidSampleRate
        );
    }
}

#[test]
fn finish_truth_table_requires_both_minima_and_auto_stop_only_uses_sixty_seconds() {
    let policy = AssessmentPolicy::new(16000).unwrap();
    for case in fixture()["finish"].as_array().unwrap() {
        let frames = case["frames"].as_u64().unwrap();
        assert_eq!(
            policy.finish_eligible(frames, case["speech"].as_f64().unwrap()),
            Ok(case["eligible"].as_bool().unwrap())
        );
        assert_eq!(
            policy.should_auto_stop(frames),
            case["auto_stop"].as_bool().unwrap()
        );
    }
    close(policy.elapsed_seconds(960400), 60.025);
    for frames in [79999, 80000, 80001] {
        for speech in [5.0_f64.next_down(), 5.0, 5.0_f64.next_up()] {
            assert_eq!(
                policy.finish_eligible(frames, speech),
                Ok(frames >= 80000 && speech >= 5.0)
            );
        }
    }
    assert!(policy.should_auto_stop(960001));
    let policy = AssessmentPolicy::new(44100).unwrap();
    assert!(!policy.should_auto_stop(2645999));
    assert!(policy.should_auto_stop(2646000));
    assert_eq!(policy.finish_eligible(220499, 5.0), Ok(false));
    assert_eq!(policy.finish_eligible(220500, 5.0), Ok(true));
    let policy = AssessmentPolicy::new(1).unwrap();
    assert_eq!(policy.finish_eligible(5, 5.0), Ok(true));
}

#[test]
fn nonfinite_or_negative_speech_never_yields_false_eligibility() {
    let policy = AssessmentPolicy::new(16000).unwrap();
    for speech in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.001] {
        for frames in [0, 80000, 960000] {
            assert_eq!(
                policy.finish_eligible(frames, speech),
                Err(TimingError::InvalidSpeechSeconds)
            );
        }
    }
    let mut tracker = SpeechIntervalTracker::default();
    tracker.add(-f64::MAX, f64::MAX);
    assert_eq!(tracker.total_seconds(), f64::INFINITY);
    assert_eq!(
        policy.finish_eligible(960000, tracker.total_seconds()),
        Err(TimingError::InvalidSpeechSeconds)
    );
    tracker.clear();
    tracker.add(-f64::MAX, -1.0);
    tracker.add(1.0, f64::MAX);
    assert_eq!(tracker.intervals().len(), 2);
    assert_eq!(tracker.total_seconds(), f64::INFINITY);
    assert_eq!(
        policy.finish_eligible(960000, tracker.total_seconds()),
        Err(TimingError::InvalidSpeechSeconds)
    );
}

#[test]
fn translated_overlapping_windows_and_final_force_can_change_eligibility() {
    let mut planner = VadWindowPlanner::new(16000).unwrap();
    let mut tracker = SpeechIntervalTracker::default();
    let policy = AssessmentPolicy::new(16000).unwrap();
    for _ in 0..16 {
        planner.ingest_frames(4800).unwrap();
        let (start, end) = planner.snapshot_seconds().unwrap();
        tracker.add(start, end);
    }
    close(tracker.total_seconds(), 4.8);
    assert_eq!(planner.ingest_frames(3200), Ok(None));
    // a failed incremental VAD result adds no intervals
    assert_eq!(
        policy.finish_eligible(planner.captured_frames(), tracker.total_seconds()),
        Ok(false)
    );
    let final_window = planner.force_snapshot().unwrap();
    assert_eq!(
        final_window,
        FrameWindow {
            start_frame: 65600,
            end_frame: 80000
        }
    );
    let (start, end) = planner.snapshot_seconds().unwrap();
    tracker.add(start, end);
    close(tracker.total_seconds(), 5.0);
    assert_eq!(
        policy.finish_eligible(planner.captured_frames(), tracker.total_seconds()),
        Ok(true)
    );
    tracker.add(start, end);
    close(tracker.total_seconds(), 5.0);
}
