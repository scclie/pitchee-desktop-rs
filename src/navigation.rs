use crate::{
    assets::Icon,
    design::{
        layout::{MAX_CONTENT_WIDTH_DP, NAVIGATION_RAIL_MIN_WIDTH_DP},
        navigation::RAIL_WIDTH,
        theme::ThemeMode,
    },
};
use gpui::WindowAppearance;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Destination {
    #[default]
    Dashboard,
    Pitch,
    Analysis,
    More,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MorePage {
    #[default]
    Menu,
    Spectrum,
    Piano,
    VoiceHealth,
    KnowledgeBase,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SettingsPage {
    #[default]
    Menu,
    Language,
    Theme,
    VoiceGoal,
    Passages,
    Advanced,
    Updates,
    About,
}

impl SettingsPage {
    pub const CHILDREN: [Self; 7] = [
        Self::Language,
        Self::Theme,
        Self::VoiceGoal,
        Self::Passages,
        Self::Advanced,
        Self::Updates,
        Self::About,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Menu => "Settings",
            Self::Language => "Language",
            Self::Theme => "Theme",
            Self::VoiceGoal => "Voice Goal",
            Self::Passages => "Reading passages",
            Self::Advanced => "Advanced",
            Self::Updates => "Updates",
            Self::About => "About",
        }
    }
}

impl Destination {
    pub const ALL: [Self; 4] = [Self::Dashboard, Self::Pitch, Self::Analysis, Self::More];

    pub fn from_index(index: i32) -> Self {
        Self::ALL[index.clamp(0, 3) as usize]
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Pitch => "Pitch",
            Self::Analysis => "Analysis",
            Self::More => "More",
        }
    }

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Dashboard => "nav_dashboard",
            Self::Pitch => "nav_pitch",
            Self::Analysis => "nav_analysis",
            Self::More => "nav_more",
        }
    }

    pub const fn icon(self) -> Icon {
        match self {
            Self::Dashboard => Icon::Dashboard,
            Self::Pitch => Icon::PitchAnalysis,
            Self::Analysis => Icon::ModelAnalysis,
            Self::More => Icon::More,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ShellLayout {
    pub rail: bool,
    pub body_width: f32,
}

impl ShellLayout {
    pub fn new(logical_width: f32) -> Self {
        let rail = logical_width >= f32::from(NAVIGATION_RAIL_MIN_WIDTH_DP);
        Self {
            rail,
            body_width: (logical_width - if rail { RAIL_WIDTH } else { 0. })
                .clamp(0., f32::from(MAX_CONTENT_WIDTH_DP)),
        }
    }
}

pub fn appearance_mode(appearance: WindowAppearance) -> ThemeMode {
    match appearance {
        WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeMode::Light,
        WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
    }
}
