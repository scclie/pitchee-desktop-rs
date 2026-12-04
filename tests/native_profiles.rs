use pitchee_desktop_rs::result::AnalysisResult;

#[test]
fn pinned_serializer_synthetic_profiles_retain_naturalness_and_distinct_values() {
    for (json, name, mean, vfp, naturalness, composite) in [
        (
            include_str!("fixtures/native-feminization.json"),
            "feminization",
            210.0,
            80.0,
            85.0,
            78.0,
        ),
        (
            include_str!("fixtures/native-masculinization.json"),
            "masculinization",
            120.0,
            30.0,
            65.0,
            72.0,
        ),
    ] {
        let result = AnalysisResult::parse(json).unwrap();
        assert_eq!(result.score_profile, name);
        assert_eq!(
            (
                result.mean_hz,
                result.vfp,
                result.naturalness,
                result.composite
            ),
            (Some(mean), vfp, naturalness, composite)
        );
        assert_eq!(result.windows.len(), 1);
        assert_eq!(result.windows[0].f0_hz, Some(mean));
        let raw: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(raw["model_version"], "synthetic-serialization-only");
        assert_eq!(raw["naturalness"]["windows"][0]["score"], naturalness);
        assert_eq!(raw["composite"]["rule"], "synthetic-not-calculated");
    }
}
