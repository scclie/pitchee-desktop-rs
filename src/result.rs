//! schema-3 parsing tolerates extra Core fields
use serde_json::Value;
use std::{error::Error, fmt};

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisResult {
    pub raw_json: String,
    pub score_profile: String,
    pub mean_hz: Option<f64>,
    pub vfp: f64,
    pub naturalness: f64,
    pub composite: f64,
    pub details: CompositeDetails,
    pub windows: Vec<PitchWindow>,
    pub timbre_windows: Vec<ScoreWindow>,
    pub naturalness_windows: Vec<ScoreWindow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompositeDetails {
    pub base_score: f64,
    pub cap: Option<f64>,
    pub rule: String,
    pub limited: bool,
    pub boosted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScoreWindow {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PitchWindow {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub f0_hz: Option<f64>,
}

#[derive(Debug)]
pub enum ResultError {
    Json(serde_json::Error),
    UnsupportedSchema(u64),
    InvalidField(&'static str),
}

impl fmt::Display for ResultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(f, "Invalid Core JSON: {error}"),
            Self::UnsupportedSchema(version) => write!(f, "Unsupported Core schema: {version}"),
            Self::InvalidField(field) => write!(f, "Invalid or missing Core field: {field}"),
        }
    }
}

impl Error for ResultError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

fn number(value: Option<&Value>, field: &'static str) -> Result<f64, ResultError> {
    value
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .ok_or(ResultError::InvalidField(field))
}

fn pitch(value: Option<&Value>, field: &'static str) -> Result<Option<f64>, ResultError> {
    if value == Some(&Value::Null) {
        return Ok(None);
    }
    let hz = number(value, field)?;
    if hz <= 0.0 {
        return Err(ResultError::InvalidField(field));
    }
    Ok(Some(hz))
}

fn score(root: &Value, pointer: &'static str) -> Result<f64, ResultError> {
    let n = number(root.pointer(pointer), pointer)?;
    if !(0.0..=100.0).contains(&n) {
        return Err(ResultError::InvalidField(pointer));
    }
    Ok(n)
}

fn score_windows(
    root: &Value,
    pointer: &'static str,
    field: &'static str,
) -> Result<Vec<ScoreWindow>, ResultError> {
    let rows = root
        .pointer(pointer)
        .and_then(Value::as_array)
        .ok_or(ResultError::InvalidField(pointer))?;
    let mut previous_start = 0.;
    rows.iter()
        .map(|row| {
            let start = number(row.get("start_seconds"), pointer)?;
            let end = number(row.get("end_seconds"), pointer)?;
            let value = number(row.get(field), pointer)?;
            // model windows may overlap, but their native timeline must remain ordered
            if start < previous_start || end < start || !(0.0..=100.0).contains(&value) {
                return Err(ResultError::InvalidField(pointer));
            }
            previous_start = start;
            Ok(ScoreWindow {
                start_seconds: start,
                end_seconds: end,
                score: value,
            })
        })
        .collect()
}

impl AnalysisResult {
    pub fn parse(json: &str) -> Result<Self, ResultError> {
        let root: Value = serde_json::from_str(json).map_err(ResultError::Json)?;
        let version = root
            .get("schema_version")
            .and_then(Value::as_u64)
            .ok_or(ResultError::InvalidField("schema_version"))?;
        if version != 3 {
            return Err(ResultError::UnsupportedSchema(version));
        }
        let score_profile = root
            .get("score_profile")
            .and_then(Value::as_str)
            .ok_or(ResultError::InvalidField("score_profile"))?
            .to_owned();
        let mean_hz = pitch(root.pointer("/f0/mean_hz"), "f0.mean_hz")?;
        let raw_windows = root
            .pointer("/f0/windows")
            .and_then(Value::as_array)
            .ok_or(ResultError::InvalidField("f0.windows"))?;
        let mut windows = Vec::with_capacity(raw_windows.len());
        let mut previous_end = 0.0;
        for raw in raw_windows {
            let start_seconds = number(raw.get("start_seconds"), "f0.windows.start_seconds")?;
            let end_seconds = number(raw.get("end_seconds"), "f0.windows.end_seconds")?;
            if start_seconds < previous_end || end_seconds < start_seconds {
                return Err(ResultError::InvalidField("f0.windows timestamps"));
            }
            windows.push(PitchWindow {
                start_seconds,
                end_seconds,
                f0_hz: pitch(raw.get("f0_hz"), "f0.windows.f0_hz")?,
            });
            previous_end = end_seconds;
        }
        Ok(Self {
            raw_json: json.to_owned(),
            score_profile,
            mean_hz,
            vfp: score(&root, "/vfp/vfp_standard_score")?,
            naturalness: score(&root, "/naturalness/score")?,
            composite: score(&root, "/composite/final_score")?,
            details: CompositeDetails {
                base_score: score(&root, "/composite/base_score")?,
                cap: if root.pointer("/composite/cap") == Some(&Value::Null) {
                    None
                } else {
                    Some(score(&root, "/composite/cap")?)
                },
                rule: root
                    .pointer("/composite/rule")
                    .and_then(Value::as_str)
                    .ok_or(ResultError::InvalidField("composite.rule"))?
                    .to_owned(),
                limited: root
                    .pointer("/composite/limited")
                    .and_then(Value::as_bool)
                    .ok_or(ResultError::InvalidField("composite.limited"))?,
                boosted: root
                    .pointer("/composite/boosted")
                    .and_then(Value::as_bool)
                    .ok_or(ResultError::InvalidField("composite.boosted"))?,
            },
            windows,
            timbre_windows: score_windows(&root, "/vfp/windows", "vfp_standard_score")?,
            naturalness_windows: score_windows(&root, "/naturalness/windows", "score")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const FIXTURE: &str = include_str!("../tests/fixtures/result.json");

    #[test]
    fn decodes_nested_schema_three_and_preserves_null_pitch() {
        let result = AnalysisResult::parse(FIXTURE).unwrap();
        assert_eq!(result.mean_hz, None);
        assert_eq!(result.score_profile, "feminization");
        assert_eq!(
            (result.vfp, result.naturalness, result.composite),
            (72.5, 80.0, 75.0)
        );
        assert_eq!(result.windows.len(), 3);
        assert_eq!(
            result.windows[0],
            PitchWindow {
                start_seconds: 0.0,
                end_seconds: 0.05,
                f0_hz: None
            }
        );
    }

    #[test]
    fn decodes_voiced_pitch_and_inclusive_score_bounds() {
        let mut v: Value = serde_json::from_str(FIXTURE).unwrap();
        v["f0"]["mean_hz"] = json!(220.0);
        v["f0"]["windows"][0]["f0_hz"] = json!(210.0);
        v["vfp"]["vfp_standard_score"] = json!(0);
        v["naturalness"]["score"] = json!(100);
        let result = AnalysisResult::parse(&v.to_string()).unwrap();
        assert_eq!(result.mean_hz, Some(220.0));
        assert_eq!(result.windows[0].f0_hz, Some(210.0));
        assert_eq!((result.vfp, result.naturalness), (0.0, 100.0));
    }

    #[test]
    fn rejects_unsupported_schema() {
        assert!(matches!(
            AnalysisResult::parse(
                &FIXTURE.replace("\"schema_version\": 3", "\"schema_version\": 4")
            ),
            Err(ResultError::UnsupportedSchema(4))
        ));
    }

    #[test]
    fn rejects_invalid_summary_scores() {
        for pointer in [
            "/vfp/vfp_standard_score",
            "/naturalness/score",
            "/composite/final_score",
        ] {
            for bad in [json!(-0.1), json!(100.1), Value::Null, json!("NaN")] {
                let mut v: Value = serde_json::from_str(FIXTURE).unwrap();
                *v.pointer_mut(pointer).unwrap() = bad;
                assert!(
                    AnalysisResult::parse(&v.to_string()).is_err(),
                    "{pointer}: {v}"
                );
            }
        }
        for bad in ["NaN", "Infinity", "-Infinity", "1e400"] {
            assert!(AnalysisResult::parse(&FIXTURE.replace("72.5", bad)).is_err());
        }
    }

    #[test]
    fn rejects_invalid_pitch_and_timestamps() {
        for (pointer, bad) in [
            ("/f0/mean_hz", json!(-1)),
            ("/f0/windows/0/f0_hz", json!(0)),
            ("/f0/windows/0/start_seconds", json!(-0.1)),
            ("/f0/windows/0/start_seconds", json!(0.1)),
            ("/f0/windows/1/start_seconds", json!(0.01)),
            ("/f0/windows/0/end_seconds", Value::Null),
        ] {
            let mut v: Value = serde_json::from_str(FIXTURE).unwrap();
            *v.pointer_mut(pointer).unwrap() = bad;
            assert!(
                AnalysisResult::parse(&v.to_string()).is_err(),
                "{pointer}: {v}"
            );
        }
    }

    #[test]
    fn rejects_missing_required_fields_but_tolerates_unknown_fields() {
        let mut v: Value = serde_json::from_str(FIXTURE).unwrap();
        v["future"] = json!({"value": 10});
        v["f0"]["windows"][0]["future"] = json!(true);
        assert!(AnalysisResult::parse(&v.to_string()).is_ok());
        v["f0"].as_object_mut().unwrap().remove("mean_hz");
        assert!(AnalysisResult::parse(&v.to_string()).is_err());
    }
}
