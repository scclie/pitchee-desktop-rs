use gpui::WindowAppearance;
use pitchee_desktop_rs::{
    assets::Icon,
    design::{
        palette::Palette,
        theme::{ThemeMode, ThemeRole, ThemeScheme},
    },
    navigation::{Destination, ShellLayout, appearance_mode},
};

#[test]
fn source_destinations_clamp_and_keep_original_resources() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/android_shell.json")).unwrap();
    let expected = [
        ("Dashboard", "nav_dashboard", Icon::Dashboard),
        ("Pitch", "nav_pitch", Icon::PitchAnalysis),
        ("Analysis", "nav_analysis", Icon::ModelAnalysis),
        ("More", "nav_more", Icon::More),
    ];
    assert_eq!(Destination::default(), Destination::Dashboard);
    for (index, (destination, (label, key, icon))) in
        Destination::ALL.into_iter().zip(expected).enumerate()
    {
        assert_eq!(
            (
                destination.label(),
                destination.label_key(),
                destination.icon()
            ),
            (label, key, icon)
        );
        assert_eq!(
            destination.icon().path(),
            fixture["destinations"][index]["icon"]
        );
        assert_eq!(destination.label(), fixture["destinations"][index]["label"]);
        assert_eq!(
            destination.label_key(),
            fixture["destinations"][index]["key"]
        );
    }
    assert_eq!(Destination::from_index(-1), Destination::Dashboard);
    assert_eq!(Destination::from_index(2), Destination::Analysis);
    assert_eq!(Destination::from_index(99), Destination::More);
}

#[test]
fn logical_breakpoint_and_content_cap_exclude_rail() {
    for (width, rail, body) in [
        (320., false, 320.),
        (599., false, 599.),
        (600., true, 520.),
        (601., true, 521.),
        (1120., true, 1040.),
        (1600., true, 1040.),
    ] {
        let layout = ShellLayout::new(width);
        assert_eq!(layout.rail, rail);
        assert_eq!(layout.body_width, body);
    }
}

#[test]
fn real_appearance_variants_map_to_coral_modes() {
    for (appearance, mode) in [
        (WindowAppearance::Light, ThemeMode::Light),
        (WindowAppearance::VibrantLight, ThemeMode::Light),
        (WindowAppearance::Dark, ThemeMode::Dark),
        (WindowAppearance::VibrantDark, ThemeMode::Dark),
    ] {
        assert_eq!(appearance_mode(appearance), mode);
    }
    let roles = [
        ThemeRole::Background,
        ThemeRole::SurfaceContainer,
        ThemeRole::OnPrimaryContainer,
        ThemeRole::OnSurface,
        ThemeRole::PrimaryContainer,
        ThemeRole::OnSurfaceVariant,
    ];
    for (appearance, expected) in [
        (
            WindowAppearance::Light,
            [
                0xfffff8f5, 0xfffef0eb, 0xff2e1106, 0xff211a17, 0xfffbe2d9, 0xff645d59,
            ],
        ),
        (
            WindowAppearance::Dark,
            [
                0xff1b120f, 0xff2e201b, 0xfffff2ed, 0xfff1dfd8, 0xff523a31, 0xffa1918c,
            ],
        ),
        (
            WindowAppearance::VibrantLight,
            [
                0xfffff8f5, 0xfffef0eb, 0xff2e1106, 0xff211a17, 0xfffbe2d9, 0xff645d59,
            ],
        ),
        (
            WindowAppearance::VibrantDark,
            [
                0xff1b120f, 0xff2e201b, 0xfffff2ed, 0xfff1dfd8, 0xff523a31, 0xffa1918c,
            ],
        ),
    ] {
        let scheme = ThemeScheme::new(Palette::Coral, appearance_mode(appearance));
        assert_eq!(roles.map(|role| scheme.color(role).to_argb()), expected);
    }
}
