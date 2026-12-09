use crate::{
    design::theme::{ThemeRole, ThemeScheme},
    result::AnalysisResult,
};
use gpui::{Div, FontWeight, div, prelude::*, px, rgba};

struct Rule {
    key: &'static str,
    title: &'static str,
    condition: &'static str,
    formula: &'static str,
}

const FEMININE: [Rule; 7] = [
    Rule {
        key: "continuous",
        title: "Continuous scoring",
        condition: "None of the caps or boosts below were triggered",
        formula: "Final = Base",
    },
    Rule {
        key: "pass_boost",
        title: "Score boost",
        condition: "F0 > 165, Naturalness > 80, Standard > 50",
        formula: "strength = min((F0 − 165) / 25, (Naturalness − 80) / 20, (Standard − 50) / 30, 1)\npromoted = 60 + 40 × strength\nFinal = max(Base, promoted)",
    },
    Rule {
        key: "high_f0_stylized_cap",
        title: "High pitch and low naturalness",
        condition: "F0 > 165, Naturalness < 50",
        formula: "Final = min(Base, 30)",
    },
    Rule {
        key: "low_f0_natural_cap",
        title: "Low pitch",
        condition: "F0 ≤ 165, Naturalness ≥ 50",
        formula: "Final = min(Base, 59)",
    },
    Rule {
        key: "low_f0_stylized_cap",
        title: "Low pitch and low naturalness",
        condition: "F0 ≤ 165, Naturalness < 50",
        formula: "Final = min(Base, 20)",
    },
    Rule {
        key: "high_f0_male_cap",
        title: "Low timbre score",
        condition: "F0 > 165, Naturalness ≥ 50, Standard < 50",
        formula: "Final = min(Base, 59)",
    },
    Rule {
        key: "f0_unavailable",
        title: "Pitch unavailable",
        condition: "Pitch unavailable",
        formula: "Final = Standard",
    },
];
const MASCULINE: [Rule; 1] = [Rule {
    key: "continuous",
    title: "Masculine continuous scoring",
    condition: "Applies to any recording that can be analyzed.",
    formula: "Final = Base",
}];

pub(super) fn sections(result: &AnalysisResult, scheme: &ThemeScheme) -> Vec<Div> {
    let masculine = result.score_profile == "masculinization";
    let rules = if masculine {
        &MASCULINE[..]
    } else {
        &FEMININE[..]
    };
    let color = |role| rgba(scheme.color(role).to_rgba());
    let heading = |text| {
        div()
            .font_weight(FontWeight::BOLD)
            .text_size(px(20.))
            .child(text)
    };
    let mut sections = vec![
        heading("Base formulas"),
        div().child("reference formulas follow Android; displayed scores and adjustments come from native Core"),
        div().child(if masculine { "Standard = 100 − TimbreScore\nF0_r = clamp((200 − F0) / 90, 0, 1)" } else { "Standard = TimbreScore\nF0_r = clamp((F0 − 110) / 90, 0, 1)" }),
        div().child("S_r = Standard / 100\nN_r = clamp((Naturalness − 40) / 50, 0, 1)\nBase = 100 × (0.50 × S_r + 0.20 × N_r + 0.15 × F0_r + 0.15 × S_r × N_r × F0_r)"),
        div().child("Standard is the timbre score from the model (inverted for masculine alignment); Naturalness is the naturalness score; F0 is mean pitch in Hz. Ratios are clamped to 0–1. Base is the score before adjustments; Final is the overall score."),
    ];
    let matched = rules
        .iter()
        .position(|rule| rule.key == result.details.rule);
    if matched.is_none() {
        sections.push(div().child(format!(
            "Native rule: {} (not in the reference rule list)",
            result.details.rule
        )));
    }
    for (index, rule) in rules
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) == matched)
        .chain(
            rules
                .iter()
                .enumerate()
                .filter(|(index, _)| Some(*index) != matched),
        )
    {
        sections.push(
            div()
                .p(px(16.))
                .rounded(px(16.))
                .bg(color(ThemeRole::SurfaceContainerLow))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(heading(rule.title))
                .child(if Some(index) == matched {
                    "Matched"
                } else {
                    "Other rules not triggered"
                })
                .child(format!("Condition: {}", rule.condition))
                .child(format!("Formula: {}", rule.formula)),
        );
    }
    sections
}
