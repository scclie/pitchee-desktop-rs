use pitchee_desktop_rs::{
    insight::{Insight, Metric, RuleState},
    result::AnalysisResult,
};
use serde_json::{Value, json};

fn result(rule: &str, hz: Option<f64>, timbre: f64, naturalness: f64) -> AnalysisResult {
    let mut value: Value = serde_json::from_str(include_str!("fixtures/result.json")).unwrap();
    value["composite"]["rule"] = json!(rule);
    value["f0"]["mean_hz"] = json!(hz);
    value["vfp"]["vfp_standard_score"] = json!(timbre);
    value["naturalness"]["score"] = json!(naturalness);
    AnalysisResult::parse(&value.to_string()).unwrap()
}

#[test]
fn source_rules_select_their_bottleneck_without_recalculating_the_score() {
    for (rule, metric) in [
        ("f0_unavailable", Metric::Pitch),
        ("low_f0_natural_cap", Metric::Pitch),
        ("high_f0_stylized_cap", Metric::Naturalness),
        ("low_f0_stylized_cap", Metric::Naturalness),
        ("high_f0_male_cap", Metric::Timbre),
    ] {
        let result = result(rule, Some(210.), 80., 90.);
        assert_eq!(Insight::from(&result).bottleneck.unwrap().metric, metric);
        assert_eq!(result.composite, 75.);
    }
    assert!(
        Insight::from(&result("pass_boost", Some(150.), 0., 0.))
            .bottleneck
            .is_none()
    );
}

#[test]
fn continuous_ties_keep_source_pitch_then_timbre_then_naturalness_order() {
    assert_eq!(
        Insight::from(&result("continuous", None, 0., 0.))
            .bottleneck
            .unwrap()
            .metric,
        Metric::Pitch
    );
    assert_eq!(
        Insight::from(&result("continuous", Some(180.), 20., 20.))
            .bottleneck
            .unwrap()
            .metric,
        Metric::Timbre
    );
    assert_eq!(
        Insight::from(&result("continuous", Some(165.), 80., 90.))
            .bottleneck
            .unwrap()
            .metric,
        Metric::Pitch
    );
    assert!(
        Insight::from(&result("continuous", Some(165.001), 50., 50.))
            .bottleneck
            .is_none()
    );
}

#[test]
fn masculine_profile_has_no_feminization_caps_or_suggestions() {
    let mut result = result("low_f0_stylized_cap", Some(110.), 10., 10.);
    result.score_profile = "masculinization".into();
    let insight = Insight::from(&result);
    assert_eq!(insight.state, RuleState::Continuous);
    assert!(insight.bottleneck.is_none());
    assert!(insight.article.is_none());
}

#[test]
fn cap_impact_uses_native_flags_and_strict_point_zero_five_boundary() {
    let mut value: Value = serde_json::from_str(include_str!("fixtures/result.json")).unwrap();
    value["composite"] = json!({"rule":"low_f0_natural_cap", "base_score":70., "final_score":59., "cap":59., "limited":true, "boosted":false});
    let decoded = AnalysisResult::parse(&value.to_string()).unwrap();
    assert_eq!(decoded.details.base_score, 70.);
    assert_eq!(
        Insight::from(&decoded).impact,
        "Capped at 59, reduced by 11.0 points"
    );
    value["composite"]["limited"] = json!(false);
    assert_eq!(
        Insight::from(&AnalysisResult::parse(&value.to_string()).unwrap()).impact,
        "Capped at 59, no further reduction this time"
    );
    value["composite"]["limited"] = json!(true);
    value["composite"]["base_score"] = json!(0.05);
    value["composite"]["final_score"] = json!(0.0);
    assert_eq!(
        Insight::from(&AnalysisResult::parse(&value.to_string()).unwrap()).impact,
        "Capped at 59, no further reduction this time"
    );
}

#[test]
fn native_score_windows_preserve_overlap_and_reject_bad_scores_or_timeline() {
    let mut value: Value = serde_json::from_str(include_str!("fixtures/result.json")).unwrap();
    value["vfp"]["windows"] = json!([
        {"start_seconds":0., "end_seconds":1., "vfp_standard_score":20.},
        {"start_seconds":0.5, "end_seconds":1.5, "vfp_standard_score":80.}
    ]);
    let result = AnalysisResult::parse(&value.to_string()).unwrap();
    assert_eq!(result.timbre_windows[1].start_seconds, 0.5);
    assert_eq!(result.timbre_windows[1].score, 80.);
    for (field, invalid) in [
        ("start_seconds", json!(-1)),
        ("end_seconds", json!(0.1)),
        ("vfp_standard_score", json!(101)),
    ] {
        let mut bad = value.clone();
        bad["vfp"]["windows"][1][field] = invalid;
        assert!(AnalysisResult::parse(&bad.to_string()).is_err());
    }
}

#[test]
fn malformed_new_metadata_is_rejected_instead_of_fabricating_an_explanation() {
    for (pointer, bad) in [
        ("/composite/rule", Value::Null),
        ("/composite/limited", json!(1)),
        ("/composite/base_score", json!("75")),
        ("/composite/cap", json!(-1)),
    ] {
        let mut value: Value = serde_json::from_str(include_str!("fixtures/result.json")).unwrap();
        *value.pointer_mut(pointer).unwrap() = bad;
        assert!(
            AnalysisResult::parse(&value.to_string()).is_err(),
            "{pointer}"
        );
    }
}
