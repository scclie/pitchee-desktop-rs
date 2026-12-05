//! presentation rules from Android ScoreInsight, never a replacement for native scoring
use crate::{knowledge::ArticleKey, result::AnalysisResult};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Metric {
    Pitch,
    Timbre,
    Naturalness,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleState {
    Continuous,
    Capped,
    Boosted,
    PitchUnavailable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bottleneck {
    pub title: &'static str,
    pub guidance: &'static str,
    pub metric: Metric,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Insight {
    pub name: &'static str,
    pub description: &'static str,
    pub impact: String,
    pub state: RuleState,
    pub bottleneck: Option<Bottleneck>,
    pub article: Option<ArticleKey>,
}

impl From<&AnalysisResult> for Insight {
    fn from(result: &AnalysisResult) -> Self {
        if result.score_profile == "masculinization" {
            return Self {
                name: "Masculine scoring",
                description: "The overall score combines pitch and timbre relative to a neutral reference.",
                impact: "Overall score = masculine continuous formula".into(),
                state: RuleState::Continuous,
                bottleneck: None,
                article: None,
            };
        }
        let details = &result.details;
        let rule = details.rule.as_str();
        let (name, description, state) = match rule {
            "f0_unavailable" => (
                "Pitch unavailable",
                "No reliable pitch was found. The overall score uses the timbre score directly, without applying the overall-score formula.",
                RuleState::PitchUnavailable,
            ),
            "pass_boost" => (
                "Qualified boost",
                "When all three conditions are met, the overall score moves into the 60–100 range.",
                RuleState::Boosted,
            ),
            "high_f0_stylized_cap" => (
                "High pitch, low naturalness cap",
                "Pitch is high, but naturalness is below 50, limiting the overall score.",
                RuleState::Capped,
            ),
            "low_f0_natural_cap" => (
                "Low pitch cap",
                "Naturalness passes, but pitch is below 165 Hz, limiting the overall score.",
                RuleState::Capped,
            ),
            "low_f0_stylized_cap" => (
                "Low pitch, low naturalness cap",
                "Pitch is below 165 Hz and naturalness is below 50, together limiting the overall score.",
                RuleState::Capped,
            ),
            "high_f0_male_cap" => (
                "Timbre score cap",
                "Pitch is above 165 Hz, but the timbre score is below 50, limiting the overall score.",
                RuleState::Capped,
            ),
            _ => (
                "Continuous scoring",
                "No cap or boost was triggered this time.",
                RuleState::Continuous,
            ),
        };
        let impact = match state {
            RuleState::PitchUnavailable => "Overall score = timbre score".into(),
            RuleState::Boosted if details.boosted => format!(
                "Rule boost +{:.1} points",
                result.composite - details.base_score
            ),
            RuleState::Boosted => "Boost conditions met".into(),
            RuleState::Capped => {
                let cap = details
                    .cap
                    .map_or_else(|| "--".into(), |cap| format!("{cap:.0}"));
                let reduction = details.base_score - result.composite;
                if details.limited && reduction > 0.05 {
                    format!("Capped at {cap}, reduced by {reduction:.1} points")
                } else {
                    format!("Capped at {cap}, no further reduction this time")
                }
            }
            RuleState::Continuous => "No cap or boost".into(),
        };
        let metric = match rule {
            "f0_unavailable" | "low_f0_natural_cap" => Some(Metric::Pitch),
            "high_f0_stylized_cap" | "low_f0_stylized_cap" => Some(Metric::Naturalness),
            "high_f0_male_cap" => Some(Metric::Timbre),
            "pass_boost" => None,
            _ => continuous_bottleneck(result),
        };
        let bottleneck = metric.map(|metric| Bottleneck {
            metric,
            title: match (rule, metric) {
                ("f0_unavailable", _) => "Pitch unavailable",
                ("low_f0_stylized_cap", _) => "Low pitch and naturalness",
                (_, Metric::Pitch) if result.mean_hz.is_none() => "Pitch unavailable",
                (_, Metric::Pitch) => "Low pitch",
                (_, Metric::Timbre) => "Low timbre score",
                (_, Metric::Naturalness) => "Low naturalness",
            },
            guidance: match rule {
                "f0_unavailable" => "No stable pitch was detected. Try moving closer to the microphone.",
                "high_f0_stylized_cap" => "This result comes from forcing pitch higher in a way that makes phonation less healthy. Stay within your comfortable limits.",
                "low_f0_natural_cap" => "Naturalness is already good. Focus on pitch next.",
                "low_f0_stylized_cap" => "Both pitch and naturalness need attention. Read the full passage naturally from beginning to end.",
                "high_f0_male_cap" => "Your voice stays natural at a higher pitch, so pitch is not the issue here. Next, try shortening the vocal tract and moving the resonance focus forward. This may include moving the tongue forward and spreading the lips, among other approaches.",
                _ => "You have passed pitch, timbre, and naturalness, but there is still room to improve.",
            },
        });
        Self {
            name,
            description,
            impact,
            state,
            bottleneck,
            article: ArticleKey::for_result(result),
        }
    }
}

fn continuous_bottleneck(result: &AnalysisResult) -> Option<Metric> {
    let mut issues = Vec::with_capacity(3);
    match result.mean_hz {
        None => issues.push((Metric::Pitch, 0.)),
        Some(hz) if hz <= 165. => {
            issues.push((Metric::Pitch, ((hz - 100.) / 120. * 100.).clamp(0., 100.)))
        }
        _ => {}
    }
    if result.vfp < 50. {
        issues.push((Metric::Timbre, result.vfp));
    }
    if result.naturalness < 50. {
        issues.push((Metric::Naturalness, result.naturalness));
    }
    issues
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(metric, _)| metric)
}
