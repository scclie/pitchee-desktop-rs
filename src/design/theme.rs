//! fixed palette roles from the pinned Android expressions and published Compose bytecode

use super::{colors::Argb, palette::Palette};

#[path = "theme_tables.rs"]
mod tables;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];
}

macro_rules! roles {
    ($($role:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[repr(usize)]
        pub enum ThemeRole { $($role),+ }

        impl ThemeRole {
            pub const ALL: [Self; 48] = [$(Self::$role),+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$role => $name),+ }
            }
        }
    };
}

roles! {
    Primary => "primary",
    OnPrimary => "onPrimary",
    PrimaryContainer => "primaryContainer",
    OnPrimaryContainer => "onPrimaryContainer",
    InversePrimary => "inversePrimary",
    Secondary => "secondary",
    OnSecondary => "onSecondary",
    SecondaryContainer => "secondaryContainer",
    OnSecondaryContainer => "onSecondaryContainer",
    Tertiary => "tertiary",
    OnTertiary => "onTertiary",
    TertiaryContainer => "tertiaryContainer",
    OnTertiaryContainer => "onTertiaryContainer",
    Background => "background",
    OnBackground => "onBackground",
    Surface => "surface",
    OnSurface => "onSurface",
    SurfaceVariant => "surfaceVariant",
    OnSurfaceVariant => "onSurfaceVariant",
    SurfaceDim => "surfaceDim",
    SurfaceBright => "surfaceBright",
    SurfaceContainerLowest => "surfaceContainerLowest",
    SurfaceContainerLow => "surfaceContainerLow",
    SurfaceContainer => "surfaceContainer",
    SurfaceContainerHigh => "surfaceContainerHigh",
    SurfaceContainerHighest => "surfaceContainerHighest",
    InverseSurface => "inverseSurface",
    InverseOnSurface => "inverseOnSurface",
    Outline => "outline",
    OutlineVariant => "outlineVariant",
    Error => "error",
    OnError => "onError",
    ErrorContainer => "errorContainer",
    OnErrorContainer => "onErrorContainer",
    Scrim => "scrim",
    SurfaceTint => "surfaceTint",
    PrimaryFixed => "primaryFixed",
    PrimaryFixedDim => "primaryFixedDim",
    OnPrimaryFixed => "onPrimaryFixed",
    OnPrimaryFixedVariant => "onPrimaryFixedVariant",
    SecondaryFixed => "secondaryFixed",
    SecondaryFixedDim => "secondaryFixedDim",
    OnSecondaryFixed => "onSecondaryFixed",
    OnSecondaryFixedVariant => "onSecondaryFixedVariant",
    TertiaryFixed => "tertiaryFixed",
    TertiaryFixedDim => "tertiaryFixedDim",
    OnTertiaryFixed => "onTertiaryFixed",
    OnTertiaryFixedVariant => "onTertiaryFixedVariant",
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ThemeScheme {
    colors: &'static [u32; 48],
}

impl ThemeScheme {
    pub const fn new(palette: Palette, mode: ThemeMode) -> Self {
        let palette_index = match palette {
            Palette::Coral => 0,
            Palette::Rose => 1,
            Palette::Ocean => 2,
            Palette::Forest => 3,
            Palette::Indigo => 4,
            Palette::Amber => 5,
        };
        let mode_index = match mode {
            ThemeMode::Light => 0,
            ThemeMode::Dark => 1,
        };
        Self {
            colors: &tables::COLORS[palette_index][mode_index],
        }
    }

    pub const fn color(self, role: ThemeRole) -> Argb {
        Argb::from_argb(self.colors[role as usize])
    }
}
