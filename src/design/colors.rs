//! literal PitcheeColorTokens from ui/theme/PitcheeTheme.kt

/// source color in 0xAARRGGBB order
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Argb(u32);

impl Argb {
    pub const fn from_argb(value: u32) -> Self {
        Self(value)
    }

    pub const fn to_argb(self) -> u32 {
        self.0
    }

    /// packed 0xRRGGBBAA for a renderer boundary without premultiplication
    pub const fn to_rgba(self) -> u32 {
        self.0.rotate_left(8)
    }

    pub const fn rgba_bytes(self) -> [u8; 4] {
        self.to_rgba().to_be_bytes()
    }
}

pub const FEMININE: Argb = Argb::from_argb(0xFFFFB6C1);
pub const FEMININE_CONTENT: Argb = Argb::from_argb(0xFF3A1F2A);
pub const MASCULINE: Argb = Argb::from_argb(0xFF6495ED);
pub const MASCULINE_CONTENT: Argb = Argb::from_argb(0xFF102443);
pub const SPECTRUM_PINK: Argb = Argb::from_argb(0xFFE75480);
pub const SUCCESS: Argb = Argb::from_argb(0xFF1F6F43);
pub const SUCCESS_CONTAINER: Argb = Argb::from_argb(0xFFD9EBDD);
pub const SUCCESS_CONTAINER_DARK: Argb = Argb::from_argb(0xFF133D29);
pub const SUCCESS_CONTENT_DARK: Argb = Argb::from_argb(0xFFB8E6C6);
pub const DANGER: Argb = Argb::from_argb(0xFF8E1B2E);
pub const DANGER_CONTAINER: Argb = Argb::from_argb(0xFFF4D8DD);
pub const DANGER_CONTAINER_DARK: Argb = Argb::from_argb(0xFF5A1723);
pub const DANGER_CONTENT_DARK: Argb = Argb::from_argb(0xFFFFD6DC);
pub const WARNING: Argb = Argb::from_argb(0xFFF08C32);
pub const INFO: Argb = Argb::from_argb(0xFF3B82F6);
pub const INSIGHT_TEAL: Argb = Argb::from_argb(0xFF25A6A0);
pub const INSIGHT_PURPLE: Argb = Argb::from_argb(0xFF8B6FD6);
pub const INSIGHT_GREEN: Argb = Argb::from_argb(0xFF2F8F5B);
pub const INSIGHT_RED: Argb = Argb::from_argb(0xFFC34A4A);
pub const INSIGHT_AMBER: Argb = Argb::from_argb(0xFFC98A3C);
pub const SPECTRUM_BACKGROUND: Argb = Argb::from_argb(0xFF111827);
pub const SPECTRUM_BLUE: Argb = Argb::from_argb(0xFF2357D8);
pub const SPECTRUM_CYAN: Argb = Argb::from_argb(0xFF19B9C8);
pub const SPECTRUM_HIGH: Argb = Argb::from_argb(0xFFFFD9A0);
pub const SPECTRUM_AXIS: Argb = Argb::from_argb(0xFFB9C2D0);
pub const DARK_TOOLBAR_BACKGROUND: Argb = Argb::from_argb(0xFF332724);
pub const DARK_TOOLBAR_CONTENT: Argb = Argb::from_argb(0xFFF1DFD8);
pub const DARK_TOOLBAR_COLLAPSED_BACKGROUND: Argb = Argb::from_argb(0xFFFFB59A);
pub const DARK_TOOLBAR_COLLAPSED_CONTENT: Argb = Argb::from_argb(0xFF5A1B00);
pub const PLAYER_BACKGROUND_LIGHT: Argb = Argb::from_argb(0xFFE4F0FF);
pub const PLAYER_BACKGROUND_DARK: Argb = Argb::from_argb(0xFF172A46);
pub const PLAYER_CONTENT_LIGHT: Argb = Argb::from_argb(0xFF16345C);
pub const PLAYER_CONTENT_DARK: Argb = Argb::from_argb(0xFFEAF3FF);
pub const PLAYER_ACCENT_LIGHT: Argb = Argb::from_argb(0xFF3B82F6);
pub const PLAYER_ACCENT_DARK: Argb = Argb::from_argb(0xFF7DB3FF);
pub const PLAYER_SURFACE_DARK: Argb = Argb::from_argb(0xFF253247);
pub const WAVEFORM_LIGHT: Argb = Argb::from_argb(0xFFD6E6FF);
pub const WAVEFORM_DARK: Argb = Argb::from_argb(0xFF20344F);
pub const WAVEFORM_MUTED: Argb = Argb::from_argb(0xFF8C98AA);
pub const WAVEFORM_MUTED_SOFT: Argb = Argb::from_argb(0xFF7C8799);
pub const NEUTRAL_SCORE: Argb = Argb::from_argb(0xFF9CA3AF);
pub const SCORE_LOW: Argb = Argb::from_argb(0xFFD55362);
pub const SCORE_LOW_MID: Argb = Argb::from_argb(0xFFE47A36);
pub const SCORE_MID: Argb = Argb::from_argb(0xFFD9B53D);
pub const SCORE_HIGH_MID: Argb = Argb::from_argb(0xFF57A773);
pub const SCORE_HIGH: Argb = Argb::from_argb(0xFF168C80);
pub const QUADRANT_EUNUCH: Argb = Argb::from_argb(0xFF7B1F2D);
pub const QUADRANT_MALE: Argb = Argb::from_argb(0xFF244B9B);
pub const QUADRANT_FEMALE: Argb = Argb::from_argb(0xFF9B2353);
pub const QUADRANT_NEUTRAL_FEMININE: Argb = Argb::from_argb(0xFF146B66);

pub const SEMANTIC_COLORS: [(&str, Argb); 50] = [
    ("Feminine", FEMININE),
    ("FeminineContent", FEMININE_CONTENT),
    ("Masculine", MASCULINE),
    ("MasculineContent", MASCULINE_CONTENT),
    ("SpectrumPink", SPECTRUM_PINK),
    ("Success", SUCCESS),
    ("SuccessContainer", SUCCESS_CONTAINER),
    ("SuccessContainerDark", SUCCESS_CONTAINER_DARK),
    ("SuccessContentDark", SUCCESS_CONTENT_DARK),
    ("Danger", DANGER),
    ("DangerContainer", DANGER_CONTAINER),
    ("DangerContainerDark", DANGER_CONTAINER_DARK),
    ("DangerContentDark", DANGER_CONTENT_DARK),
    ("Warning", WARNING),
    ("Info", INFO),
    ("InsightTeal", INSIGHT_TEAL),
    ("InsightPurple", INSIGHT_PURPLE),
    ("InsightGreen", INSIGHT_GREEN),
    ("InsightRed", INSIGHT_RED),
    ("InsightAmber", INSIGHT_AMBER),
    ("SpectrumBackground", SPECTRUM_BACKGROUND),
    ("SpectrumBlue", SPECTRUM_BLUE),
    ("SpectrumCyan", SPECTRUM_CYAN),
    ("SpectrumHigh", SPECTRUM_HIGH),
    ("SpectrumAxis", SPECTRUM_AXIS),
    ("DarkToolbarBackground", DARK_TOOLBAR_BACKGROUND),
    ("DarkToolbarContent", DARK_TOOLBAR_CONTENT),
    (
        "DarkToolbarCollapsedBackground",
        DARK_TOOLBAR_COLLAPSED_BACKGROUND,
    ),
    (
        "DarkToolbarCollapsedContent",
        DARK_TOOLBAR_COLLAPSED_CONTENT,
    ),
    ("PlayerBackgroundLight", PLAYER_BACKGROUND_LIGHT),
    ("PlayerBackgroundDark", PLAYER_BACKGROUND_DARK),
    ("PlayerContentLight", PLAYER_CONTENT_LIGHT),
    ("PlayerContentDark", PLAYER_CONTENT_DARK),
    ("PlayerAccentLight", PLAYER_ACCENT_LIGHT),
    ("PlayerAccentDark", PLAYER_ACCENT_DARK),
    ("PlayerSurfaceDark", PLAYER_SURFACE_DARK),
    ("WaveformLight", WAVEFORM_LIGHT),
    ("WaveformDark", WAVEFORM_DARK),
    ("WaveformMuted", WAVEFORM_MUTED),
    ("WaveformMutedSoft", WAVEFORM_MUTED_SOFT),
    ("NeutralScore", NEUTRAL_SCORE),
    ("ScoreLow", SCORE_LOW),
    ("ScoreLowMid", SCORE_LOW_MID),
    ("ScoreMid", SCORE_MID),
    ("ScoreHighMid", SCORE_HIGH_MID),
    ("ScoreHigh", SCORE_HIGH),
    ("QuadrantEunuch", QUADRANT_EUNUCH),
    ("QuadrantMale", QUADRANT_MALE),
    ("QuadrantFemale", QUADRANT_FEMALE),
    ("QuadrantNeutralFeminine", QUADRANT_NEUTRAL_FEMININE),
];
