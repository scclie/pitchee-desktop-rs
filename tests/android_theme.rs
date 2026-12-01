use pitchee_desktop_rs::design::{
    colors::Argb,
    palette::Palette,
    theme::{ThemeMode, ThemeRole, ThemeScheme},
};
use std::collections::{BTreeMap, BTreeSet};

const ROLE_NAMES: &str = "primary onPrimary primaryContainer onPrimaryContainer inversePrimary secondary onSecondary secondaryContainer onSecondaryContainer tertiary onTertiary tertiaryContainer onTertiaryContainer background onBackground surface onSurface surfaceVariant onSurfaceVariant surfaceDim surfaceBright surfaceContainerLowest surfaceContainerLow surfaceContainer surfaceContainerHigh surfaceContainerHighest inverseSurface inverseOnSurface outline outlineVariant error onError errorContainer onErrorContainer scrim surfaceTint primaryFixed primaryFixedDim onPrimaryFixed onPrimaryFixedVariant secondaryFixed secondaryFixedDim onSecondaryFixed onSecondaryFixedVariant tertiaryFixed tertiaryFixedDim onTertiaryFixed onTertiaryFixedVariant";

#[test]
fn every_role_matches_the_independent_published_compose_oracle() {
    let mut lines = include_str!("fixtures/android_theme_roles.csv").lines();
    assert_eq!(lines.next(), Some("palette,mode,role,argb,packed"));
    let mut expected = BTreeMap::new();
    for line in lines {
        let fields: Vec<_> = line.split(',').collect();
        assert_eq!(fields.len(), 5);
        let argb = u32::from_str_radix(fields[3], 16).unwrap();
        let packed = u64::from_str_radix(fields[4], 16).unwrap();
        assert_eq!(packed, u64::from(argb) << 32);
        assert_eq!(argb >> 24, 255);
        assert!(
            expected
                .insert((fields[0], fields[1], fields[2]), argb)
                .is_none()
        );
    }
    assert_eq!(expected.len(), 576);
    assert_eq!(
        Palette::ALL.map(Palette::storage_id),
        ["coral", "rose", "ocean", "forest", "indigo", "amber"]
    );
    assert_eq!(ThemeMode::ALL, [ThemeMode::Light, ThemeMode::Dark]);
    assert_eq!(ThemeRole::ALL.len(), 48);
    let roles: BTreeSet<_> = ThemeRole::ALL.map(ThemeRole::name).into_iter().collect();
    assert_eq!(roles, ROLE_NAMES.split_whitespace().collect());
    let mut actual = BTreeMap::new();
    for palette in Palette::ALL {
        for (mode, name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
            let scheme = ThemeScheme::new(palette, mode);
            for role in ThemeRole::ALL {
                let color = scheme.color(role);
                let key = (palette.storage_id(), name, role.name());
                assert!(actual.insert(key, color.to_argb()).is_none());
                assert_eq!(Some(&color.to_argb()), expected.get(&key), "{key:?}");
                let [a, r, g, b] = color.to_argb().to_be_bytes();
                assert_eq!(color.rgba_bytes(), [r, g, b, a]);
                assert_eq!(color.to_rgba(), u32::from_be_bytes([r, g, b, a]));
            }
        }
    }
    assert_eq!(actual, expected);
}

#[test]
fn seeds_aliases_and_inherited_defaults_keep_upstream_copy_semantics() {
    use ThemeRole::*;
    let fixed = [
        (PrimaryFixed, 0xFFEADDFF),
        (PrimaryFixedDim, 0xFFD0BCFF),
        (OnPrimaryFixed, 0xFF21005D),
        (OnPrimaryFixedVariant, 0xFF4F378B),
        (SecondaryFixed, 0xFFE8DEF8),
        (SecondaryFixedDim, 0xFFCCC2DC),
        (OnSecondaryFixed, 0xFF1D192B),
        (OnSecondaryFixedVariant, 0xFF4A4458),
        (TertiaryFixed, 0xFFFFD8E4),
        (TertiaryFixedDim, 0xFFEFB8C8),
        (OnTertiaryFixed, 0xFF31111D),
        (OnTertiaryFixedVariant, 0xFF633B48),
    ];
    for palette in Palette::ALL {
        let seeds = palette.colors();
        for mode in ThemeMode::ALL {
            let scheme = ThemeScheme::new(palette, mode);
            let dark = mode == ThemeMode::Dark;
            let color = |role| scheme.color(role);
            assert_eq!(
                color(Primary),
                if dark {
                    seeds.dark_primary
                } else {
                    seeds.light_primary
                }
            );
            assert_eq!(
                color(Secondary),
                if dark {
                    seeds.dark_secondary
                } else {
                    seeds.light_secondary
                }
            );
            assert_eq!(
                color(Tertiary),
                if dark {
                    seeds.dark_tertiary
                } else {
                    seeds.light_tertiary
                }
            );
            assert_eq!(
                color(Background),
                if dark {
                    seeds.dark_background
                } else {
                    seeds.light_background
                }
            );
            assert_eq!(
                color(InversePrimary),
                if dark {
                    seeds.light_primary
                } else {
                    seeds.dark_primary
                }
            );
            assert_eq!(color(Surface), color(Background));
            assert_eq!(color(OnSurface), color(OnBackground));
            assert_eq!(
                color(if dark { SurfaceDim } else { SurfaceBright }),
                color(Background)
            );
            assert_eq!(
                color(SurfaceTint).to_argb(),
                if dark { 0xFFFFB59A } else { 0xFFD96A3E }
            );
            assert_eq!(color(Scrim).to_argb(), 0xFF000000);
            for (role, expected) in fixed {
                assert_eq!(color(role).to_argb(), expected);
            }
            for (role, light, dark_value) in [
                (Error, 0xFFBA1A1A, 0xFFFFB4AB),
                (OnError, 0xFFFFFFFF, 0xFF690005),
                (ErrorContainer, 0xFFFFDAD6, 0xFF93000A),
                (OnErrorContainer, 0xFF410002, 0xFFFFDAD6),
            ] {
                assert_eq!(color(role).to_argb(), if dark { dark_value } else { light });
            }
        }
        let light = ThemeScheme::new(palette, ThemeMode::Light);
        let dark = ThemeScheme::new(palette, ThemeMode::Dark);
        for role in [
            PrimaryContainer,
            OnPrimaryContainer,
            SurfaceContainerLowest,
            SurfaceContainerLow,
            SurfaceContainer,
            SurfaceContainerHigh,
            SurfaceContainerHighest,
        ] {
            assert_ne!(light.color(role), dark.color(role));
        }
    }
}

#[test]
fn coral_container_and_surface_regressions() {
    use ThemeRole::*;
    for (mode, role, expected) in [
        (ThemeMode::Light, PrimaryContainer, 0xFFFBE2D9),
        (ThemeMode::Light, OnPrimaryContainer, 0xFF2E1106),
        (ThemeMode::Light, SurfaceVariant, 0xFFFEEEE8),
        (ThemeMode::Light, SurfaceDim, 0xFFE4DEDB),
        (ThemeMode::Light, SurfaceContainerLowest, 0xFFFFFEFD),
        (ThemeMode::Light, Outline, 0xFF766E6B),
        (ThemeMode::Dark, PrimaryContainer, 0xFF523A31),
        (ThemeMode::Dark, OnPrimaryContainer, 0xFFFFF2ED),
    ] {
        assert_eq!(
            ThemeScheme::new(Palette::Coral, mode).color(role),
            Argb::from_argb(expected)
        );
    }
}
