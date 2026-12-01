//! palette seeds and storage IDs from ui/theme/PitcheeThemes.kt

use super::colors::Argb;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Palette {
    #[default]
    Coral,
    Rose,
    Ocean,
    Forest,
    Indigo,
    Amber,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaletteColors {
    pub light_primary: Argb,
    pub dark_primary: Argb,
    pub light_secondary: Argb,
    pub dark_secondary: Argb,
    pub light_tertiary: Argb,
    pub dark_tertiary: Argb,
    pub light_background: Argb,
    pub dark_background: Argb,
}

impl Palette {
    pub const ALL: [Self; 6] = [
        Self::Coral,
        Self::Rose,
        Self::Ocean,
        Self::Forest,
        Self::Indigo,
        Self::Amber,
    ];

    pub const fn storage_id(self) -> &'static str {
        match self {
            Self::Coral => "coral",
            Self::Rose => "rose",
            Self::Ocean => "ocean",
            Self::Forest => "forest",
            Self::Indigo => "indigo",
            Self::Amber => "amber",
        }
    }

    pub fn from_storage_id(id: Option<&str>) -> Self {
        match id {
            Some("rose") => Self::Rose,
            Some("ocean") => Self::Ocean,
            Some("forest") => Self::Forest,
            Some("indigo") => Self::Indigo,
            Some("amber") => Self::Amber,
            _ => Self::Coral,
        }
    }

    pub const fn colors(self) -> PaletteColors {
        match self {
            Self::Coral => PaletteColors {
                light_primary: Argb::from_argb(0xFFD96A3E),
                dark_primary: Argb::from_argb(0xFFFFB59A),
                light_secondary: Argb::from_argb(0xFF3F6C68),
                dark_secondary: Argb::from_argb(0xFFA5CCC7),
                light_tertiary: Argb::from_argb(0xFF745B18),
                dark_tertiary: Argb::from_argb(0xFFE3C56D),
                light_background: Argb::from_argb(0xFFFFF8F5),
                dark_background: Argb::from_argb(0xFF1B120F),
            },
            Self::Rose => PaletteColors {
                light_primary: Argb::from_argb(0xFFA63D64),
                dark_primary: Argb::from_argb(0xFFFFABC7),
                light_secondary: Argb::from_argb(0xFF7B5365),
                dark_secondary: Argb::from_argb(0xFFD9B8C4),
                light_tertiary: Argb::from_argb(0xFF7A5A16),
                dark_tertiary: Argb::from_argb(0xFFE6C36C),
                light_background: Argb::from_argb(0xFFFFF7F9),
                dark_background: Argb::from_argb(0xFF1E1116),
            },
            Self::Ocean => PaletteColors {
                light_primary: Argb::from_argb(0xFF006A6A),
                dark_primary: Argb::from_argb(0xFF72D8D2),
                light_secondary: Argb::from_argb(0xFF3E6374),
                dark_secondary: Argb::from_argb(0xFFA3CBDD),
                light_tertiary: Argb::from_argb(0xFF5D5D00),
                dark_tertiary: Argb::from_argb(0xFFD8C94A),
                light_background: Argb::from_argb(0xFFF5FAFC),
                dark_background: Argb::from_argb(0xFF0E171A),
            },
            Self::Forest => PaletteColors {
                light_primary: Argb::from_argb(0xFF3D6B35),
                dark_primary: Argb::from_argb(0xFFA5D39B),
                light_secondary: Argb::from_argb(0xFF4B6355),
                dark_secondary: Argb::from_argb(0xFFA7CBB8),
                light_tertiary: Argb::from_argb(0xFF735C0F),
                dark_tertiary: Argb::from_argb(0xFFE2C66D),
                light_background: Argb::from_argb(0xFFF7FAF5),
                dark_background: Argb::from_argb(0xFF111A12),
            },
            Self::Indigo => PaletteColors {
                light_primary: Argb::from_argb(0xFF4A5AAE),
                dark_primary: Argb::from_argb(0xFFB8C3FF),
                light_secondary: Argb::from_argb(0xFF675A81),
                dark_secondary: Argb::from_argb(0xFFD3BCE8),
                light_tertiary: Argb::from_argb(0xFF006A6A),
                dark_tertiary: Argb::from_argb(0xFF76D5D1),
                light_background: Argb::from_argb(0xFFF8F8FF),
                dark_background: Argb::from_argb(0xFF13131A),
            },
            Self::Amber => PaletteColors {
                light_primary: Argb::from_argb(0xFF805500),
                dark_primary: Argb::from_argb(0xFFF7BD5D),
                light_secondary: Argb::from_argb(0xFF735A2E),
                dark_secondary: Argb::from_argb(0xFFDBC48E),
                light_tertiary: Argb::from_argb(0xFF4E6162),
                dark_tertiary: Argb::from_argb(0xFFA6CBCB),
                light_background: Argb::from_argb(0xFFFDF9F4),
                dark_background: Argb::from_argb(0xFF1D1610),
            },
        }
    }
}
