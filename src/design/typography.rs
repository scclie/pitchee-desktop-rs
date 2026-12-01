//! explicit styles from ui/theme/PitcheeTheme.kt with Android sp units retained
//! font family and physical pixel conversion are intentionally unspecified

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    pub font_size_sp: u16,
    pub line_height_sp: u16,
    pub letter_spacing_sp: f64,
    pub weight: u16,
}

pub const DISPLAY_LARGE: TypeStyle = TypeStyle {
    font_size_sp: 57,
    line_height_sp: 64,
    letter_spacing_sp: -0.25,
    weight: 400,
};
pub const DISPLAY_MEDIUM: TypeStyle = TypeStyle {
    font_size_sp: 45,
    line_height_sp: 52,
    letter_spacing_sp: 0.0,
    weight: 400,
};
pub const DISPLAY_SMALL: TypeStyle = TypeStyle {
    font_size_sp: 36,
    line_height_sp: 44,
    letter_spacing_sp: 0.0,
    weight: 400,
};
pub const HEADLINE_LARGE: TypeStyle = TypeStyle {
    font_size_sp: 32,
    line_height_sp: 40,
    letter_spacing_sp: 0.0,
    weight: 400,
};
pub const HEADLINE_MEDIUM: TypeStyle = TypeStyle {
    font_size_sp: 28,
    line_height_sp: 36,
    letter_spacing_sp: 0.0,
    weight: 400,
};
pub const HEADLINE_SMALL: TypeStyle = TypeStyle {
    font_size_sp: 24,
    line_height_sp: 32,
    letter_spacing_sp: 0.0,
    weight: 400,
};
pub const TITLE_LARGE: TypeStyle = TypeStyle {
    font_size_sp: 22,
    line_height_sp: 28,
    letter_spacing_sp: 0.0,
    weight: 400,
};
pub const TITLE_MEDIUM: TypeStyle = TypeStyle {
    font_size_sp: 16,
    line_height_sp: 24,
    letter_spacing_sp: 0.15,
    weight: 500,
};
pub const TITLE_SMALL: TypeStyle = TypeStyle {
    font_size_sp: 14,
    line_height_sp: 20,
    letter_spacing_sp: 0.1,
    weight: 500,
};
pub const BODY_LARGE: TypeStyle = TypeStyle {
    font_size_sp: 16,
    line_height_sp: 24,
    letter_spacing_sp: 0.5,
    weight: 400,
};
pub const BODY_MEDIUM: TypeStyle = TypeStyle {
    font_size_sp: 14,
    line_height_sp: 20,
    letter_spacing_sp: 0.25,
    weight: 400,
};
pub const BODY_SMALL: TypeStyle = TypeStyle {
    font_size_sp: 12,
    line_height_sp: 16,
    letter_spacing_sp: 0.4,
    weight: 400,
};
pub const LABEL_LARGE: TypeStyle = TypeStyle {
    font_size_sp: 14,
    line_height_sp: 20,
    letter_spacing_sp: 0.1,
    weight: 500,
};
pub const LABEL_MEDIUM: TypeStyle = TypeStyle {
    font_size_sp: 12,
    line_height_sp: 16,
    letter_spacing_sp: 0.5,
    weight: 500,
};
pub const LABEL_SMALL: TypeStyle = TypeStyle {
    font_size_sp: 11,
    line_height_sp: 16,
    letter_spacing_sp: 0.5,
    weight: 500,
};

pub const METRIC_HERO: TypeStyle = TypeStyle {
    font_size_sp: 44,
    line_height_sp: 46,
    weight: 700,
    ..DISPLAY_MEDIUM
};
pub const METRIC_LARGE: TypeStyle = TypeStyle {
    font_size_sp: 30,
    line_height_sp: 34,
    weight: 700,
    ..HEADLINE_MEDIUM
};
pub const METRIC_MEDIUM: TypeStyle = TypeStyle {
    font_size_sp: 28,
    line_height_sp: 30,
    weight: 700,
    ..HEADLINE_SMALL
};

pub const TYPE_STYLES: [(&str, TypeStyle); 15] = [
    ("displayLarge", DISPLAY_LARGE),
    ("displayMedium", DISPLAY_MEDIUM),
    ("displaySmall", DISPLAY_SMALL),
    ("headlineLarge", HEADLINE_LARGE),
    ("headlineMedium", HEADLINE_MEDIUM),
    ("headlineSmall", HEADLINE_SMALL),
    ("titleLarge", TITLE_LARGE),
    ("titleMedium", TITLE_MEDIUM),
    ("titleSmall", TITLE_SMALL),
    ("bodyLarge", BODY_LARGE),
    ("bodyMedium", BODY_MEDIUM),
    ("bodySmall", BODY_SMALL),
    ("labelLarge", LABEL_LARGE),
    ("labelMedium", LABEL_MEDIUM),
    ("labelSmall", LABEL_SMALL),
];

pub const METRIC_STYLES: [(&str, TypeStyle); 3] = [
    ("metricHero", METRIC_HERO),
    ("metricLarge", METRIC_LARGE),
    ("metricMedium", METRIC_MEDIUM),
];
