use crate::{insight::Metric, result::AnalysisResult};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArticleKey {
    ContinuousNoPass,
    ContinuousPass,
    PassBoost,
    HighPitchStylized,
    LowPitchNatural,
    LowPitchStylized,
    HighPitchTimbre,
    TimbreGuide,
    NaturalnessGuide,
    PitchGuide,
}

pub const ARTICLES: [ArticleKey; 10] = [
    ArticleKey::ContinuousNoPass,
    ArticleKey::ContinuousPass,
    ArticleKey::PassBoost,
    ArticleKey::HighPitchStylized,
    ArticleKey::LowPitchNatural,
    ArticleKey::LowPitchStylized,
    ArticleKey::HighPitchTimbre,
    ArticleKey::TimbreGuide,
    ArticleKey::NaturalnessGuide,
    ArticleKey::PitchGuide,
];

impl ArticleKey {
    pub fn path(self) -> &'static str {
        match self {
            Self::ContinuousNoPass => "rules/01-feminization-continuous-nopass.md",
            Self::ContinuousPass => "rules/02-feminization-continuous-pass.md",
            Self::PassBoost => "rules/03-pass-boost.md",
            Self::HighPitchStylized => "rules/04-high-f0-stylized-cap.md",
            Self::LowPitchNatural => "rules/05-low-f0-natural-cap.md",
            Self::LowPitchStylized => "rules/06-low-f0-stylized-cap.md",
            Self::HighPitchTimbre => "rules/07-high-f0-male-cap.md",
            Self::TimbreGuide => "practice/01-vfp.md",
            Self::NaturalnessGuide => "practice/02-naturalness.md",
            Self::PitchGuide => "practice/03-low-f0.md",
        }
    }

    pub fn markdown(self) -> &'static str {
        match self {
            Self::ContinuousNoPass => {
                include_str!("../assets/knowledge/rules/01-feminization-continuous-nopass.md")
            }
            Self::ContinuousPass => {
                include_str!("../assets/knowledge/rules/02-feminization-continuous-pass.md")
            }
            Self::PassBoost => include_str!("../assets/knowledge/rules/03-pass-boost.md"),
            Self::HighPitchStylized => {
                include_str!("../assets/knowledge/rules/04-high-f0-stylized-cap.md")
            }
            Self::LowPitchNatural => {
                include_str!("../assets/knowledge/rules/05-low-f0-natural-cap.md")
            }
            Self::LowPitchStylized => {
                include_str!("../assets/knowledge/rules/06-low-f0-stylized-cap.md")
            }
            Self::HighPitchTimbre => {
                include_str!("../assets/knowledge/rules/07-high-f0-male-cap.md")
            }
            Self::TimbreGuide => include_str!("../assets/knowledge/practice/01-vfp.md"),
            Self::NaturalnessGuide => {
                include_str!("../assets/knowledge/practice/02-naturalness.md")
            }
            Self::PitchGuide => include_str!("../assets/knowledge/practice/03-low-f0.md"),
        }
    }

    pub fn title(self) -> &'static str {
        self.markdown()
            .lines()
            .find_map(|line| line.strip_prefix("# "))
            .unwrap_or("")
    }

    pub fn summary(self) -> String {
        self.markdown()
            .lines()
            .filter(|line| {
                !line.trim().is_empty()
                    && !line.starts_with('#')
                    && !line.contains("Related reading")
            })
            .collect::<Vec<_>>()
            .join(" ")
            .replace(['*', '`', '_'], "")
    }

    pub fn for_result(result: &AnalysisResult) -> Option<Self> {
        if result.score_profile == "masculinization" {
            return None;
        }
        match result.details.rule.as_str() {
            "continuous" if result.composite >= 60. => Some(Self::ContinuousPass),
            "continuous" => Some(Self::ContinuousNoPass),
            "pass_boost" => Some(Self::PassBoost),
            "high_f0_stylized_cap" => Some(Self::HighPitchStylized),
            "low_f0_natural_cap" => Some(Self::LowPitchNatural),
            "low_f0_stylized_cap" => Some(Self::LowPitchStylized),
            "high_f0_male_cap" => Some(Self::HighPitchTimbre),
            _ => None,
        }
    }

    pub fn for_metric(metric: Metric) -> Self {
        match metric {
            Metric::Pitch => Self::PitchGuide,
            Metric::Timbre => Self::TimbreGuide,
            Metric::Naturalness => Self::NaturalnessGuide,
        }
    }

    pub fn from_link(link: &str) -> Option<Self> {
        let link = link.split(['#', '?']).next()?;
        let link = link.strip_prefix("./").unwrap_or(link);
        let link = link.strip_prefix("../").unwrap_or(link);
        let link = link.strip_prefix("../").unwrap_or(link);
        let parts: Vec<_> = link
            .split('/')
            .filter(|part| !part.trim().is_empty())
            .collect();
        if parts.len() < 2 {
            return None;
        }
        let path = format!("{}/{}", parts[0], parts.last()?);
        ARTICLES.into_iter().find(|key| key.path() == path)
    }

    pub fn related(self) -> Vec<(String, Self)> {
        let mut related = Vec::new();
        for line in self
            .markdown()
            .lines()
            .filter(|line| line.to_lowercase().contains("related reading"))
        {
            let mut rest = line;
            while let Some((_, tail)) = rest.split_once('[') {
                let Some((label, tail)) = tail.split_once("](") else {
                    break;
                };
                let Some((link, tail)) = tail.split_once(')') else {
                    break;
                };
                if let Some(key) = Self::from_link(link)
                    && !related.iter().any(|(_, existing)| *existing == key)
                {
                    related.push((label.to_owned(), key));
                }
                rest = tail;
            }
        }
        related
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_original_articles_have_titles_and_related_links_resolve() {
        for key in ARTICLES {
            assert!(!key.title().is_empty());
            assert!(!key.summary().is_empty());
            assert_eq!(ArticleKey::from_link(key.path()), Some(key));
        }
        assert_eq!(
            ArticleKey::LowPitchNatural.related(),
            vec![("Pitch too low".into(), ArticleKey::PitchGuide)]
        );
        assert_eq!(
            ArticleKey::from_link("../../practice/en/03-low-f0.md?x#next"),
            Some(ArticleKey::PitchGuide)
        );
        assert_eq!(
            ArticleKey::from_link("https://example.com/03-low-f0.md"),
            None
        );
    }
}
