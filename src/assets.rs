use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub const LOGO_PATH: &str = "images/pitchee_logo.png";
pub const AUTHOR_LVY_PATH: &str = "images/author_lvy_zhan.jpg";
pub const AUTHOR_RYO_PATH: &str = "images/author_ryo_feng.jpg";
pub const AUTHOR_SCCLIE_PATH: &str = "images/author_scclie.png";

macro_rules! icons {
    ($($variant:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
        pub enum Icon { $($variant),+ }

        impl Icon {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn path(self) -> &'static str {
                match self { $(Self::$variant => concat!("icons/", $name, ".svg")),+ }
            }

            pub const fn bytes(self) -> &'static [u8] {
                match self { $(Self::$variant => include_bytes!(concat!("../assets/icons/", $name, ".svg"))),+ }
            }
        }
    };
}

icons! {
    ArrowBack => "ic_arrow_back",
    Book => "ic_book",
    Calendar => "ic_calendar",
    Check => "ic_check",
    ChevronRight => "ic_chevron_right",
    Close => "ic_close",
    Dashboard => "ic_dashboard",
    Delete => "ic_delete",
    Export => "ic_export",
    Info => "ic_info",
    Language => "ic_language",
    Mic => "ic_mic",
    ModelAnalysis => "ic_model_analysis",
    More => "ic_more",
    Palette => "ic_palette",
    Pause => "ic_pause",
    Piano => "ic_piano",
    Pin => "ic_pin",
    PitchAnalysis => "ic_pitch_analysis",
    Play => "ic_play",
    Rewind => "ic_rewind",
    RewindArrow => "ic_rewind_arrow",
    Settings => "ic_settings",
    Spectrum => "ic_spectrum",
    SystemUpdate => "ic_system_update",
    Tune => "ic_tune",
    VoiceGoal => "ic_voice_goal",
    VoiceHealth => "ic_voice_health",
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes = if path == LOGO_PATH {
            Some(include_bytes!("../assets/images/pitchee_logo.png").as_slice())
        } else if path == AUTHOR_LVY_PATH {
            Some(include_bytes!("../assets/images/author_lvy_zhan.jpg").as_slice())
        } else if path == AUTHOR_RYO_PATH {
            Some(include_bytes!("../assets/images/author_ryo_feng.jpg").as_slice())
        } else if path == AUTHOR_SCCLIE_PATH {
            Some(include_bytes!("../assets/images/author_scclie.png").as_slice())
        } else {
            Icon::ALL
                .iter()
                .find(|icon| icon.path() == path)
                .map(|icon| icon.bytes())
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, prefix: &str) -> Result<Vec<SharedString>> {
        let mut paths: Vec<_> = Icon::ALL
            .iter()
            .map(|icon| icon.path())
            .chain([
                LOGO_PATH,
                AUTHOR_LVY_PATH,
                AUTHOR_RYO_PATH,
                AUTHOR_SCCLIE_PATH,
            ])
            .filter(|path| path.starts_with(prefix))
            .collect();
        paths.sort_unstable();
        Ok(paths.into_iter().map(SharedString::from).collect())
    }
}
