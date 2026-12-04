use pitchee_desktop_rs::{
    core::{AnalyzerOptions, ScoreProfile, android_threads_for_processors},
    preferences::VoicePreference,
};

#[test]
fn source_f32_addition_boundary_accepts_exact_gap_and_rejects_previous_float() {
    let min = 50.000_004_f32;
    let max = min + 20.0;
    assert!(max - min < 20.0);
    assert!(AnalyzerOptions::new(1, min, max, 0.9).is_ok());
    let below = f32::from_bits(max.to_bits() - 1);
    assert!(AnalyzerOptions::new(1, min, below, 0.9).is_err());
}

#[test]
fn profiles_map_explicit_goals_and_json_names() {
    assert_eq!(
        ScoreProfile::from(VoicePreference::Feminine),
        ScoreProfile::Feminization
    );
    assert_eq!(
        ScoreProfile::from(VoicePreference::Masculine),
        ScoreProfile::Masculinization
    );
    assert_eq!(ScoreProfile::Feminization as i32, 0);
    assert_eq!(ScoreProfile::Masculinization as i32, 1);
    assert_eq!(ScoreProfile::Feminization.json_name(), "feminization");
    assert_eq!(ScoreProfile::Masculinization.json_name(), "masculinization");
}

#[test]
fn explicit_options_reject_invalid_values_without_clamping() {
    for threads in [i32::MIN, -1, 0, 9, i32::MAX] {
        assert!(AnalyzerOptions::new(threads, 75.0, 350.0, 0.9).is_err());
    }
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(AnalyzerOptions::new(2, value, 350.0, 0.9).is_err());
        assert!(AnalyzerOptions::new(2, 75.0, value, 0.9).is_err());
        assert!(AnalyzerOptions::new(2, 75.0, 350.0, value).is_err());
    }
    for (low, high) in [
        (49.99, 350.0),
        (75.0, 1000.01),
        (1000.01, 1000.0),
        (50.0, 49.99),
        (75.0, 94.99),
        (350.0, 75.0),
        (75.0, 75.0),
    ] {
        assert!(
            AnalyzerOptions::new(2, low, high, 0.9).is_err(),
            "{low}/{high}"
        );
    }
    for confidence in [0.29999, 0.99001, 0.0, 1.0] {
        assert!(AnalyzerOptions::new(2, 75.0, 350.0, confidence).is_err());
    }
    for (threads, low, high, confidence) in [
        (1, 50.0, 70.0, 0.3),
        (8, 980.0, 1000.0, 0.99),
        (8, 50.0, 1000.0, 0.9),
    ] {
        let options = AnalyzerOptions::new(threads, low, high, confidence).unwrap();
        assert_eq!(
            (
                options.threads(),
                options.min_f0_hz(),
                options.max_f0_hz(),
                options.min_confidence()
            ),
            (threads, low, high, confidence)
        );
    }
}

#[test]
fn defaults_are_explicit_and_processor_policy_is_overflow_safe() {
    let legacy = AnalyzerOptions::legacy();
    assert_eq!(
        (
            legacy.threads(),
            legacy.min_f0_hz(),
            legacy.max_f0_hz(),
            legacy.min_confidence()
        ),
        (2, 75.0, 600.0, 0.9)
    );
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
        assert_eq!(android_threads_for_processors(processors), threads);
    }
    let android = AnalyzerOptions::android_defaults();
    let processors = std::thread::available_parallelism().map_or(1, usize::from);
    assert_eq!(
        android.threads(),
        android_threads_for_processors(processors)
    );
    assert_eq!(
        (
            android.min_f0_hz(),
            android.max_f0_hz(),
            android.min_confidence()
        ),
        (75.0, 350.0, 0.9)
    );
}
