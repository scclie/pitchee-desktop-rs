use super::source_card::{circle, icon, spacer, text, with_alpha};
use crate::{
    assets::Icon,
    design::{
        colors::*,
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
        typography::*,
    },
    navigation::SettingsPage,
    preferences::VoicePreference,
};
use gpui::{Div, FontWeight, PathBuilder, Rgba, canvas, div, point, prelude::*, px};

pub(super) const MENU: [(SettingsPage, &str, Icon, ThemeRole); 7] = [
    (
        SettingsPage::Language,
        "settings-language",
        Icon::Language,
        ThemeRole::Primary,
    ),
    (
        SettingsPage::Theme,
        "settings-theme",
        Icon::Palette,
        ThemeRole::Tertiary,
    ),
    (
        SettingsPage::VoiceGoal,
        "settings-voice-goal",
        Icon::VoiceGoal,
        ThemeRole::Primary,
    ),
    (
        SettingsPage::Passages,
        "settings-passages",
        Icon::Book,
        ThemeRole::Secondary,
    ),
    (
        SettingsPage::Advanced,
        "settings-advanced",
        Icon::Tune,
        ThemeRole::Tertiary,
    ),
    (
        SettingsPage::Updates,
        "settings-updates",
        Icon::SystemUpdate,
        ThemeRole::Primary,
    ),
    (
        SettingsPage::About,
        "settings-about",
        Icon::Info,
        ThemeRole::Secondary,
    ),
];

pub(super) fn menu_card(page: SettingsPage, glyph: Icon, tint: Rgba, scheme: &ThemeScheme) -> Div {
    div()
        .w_full()
        .flex_none()
        .rounded(px(28.))
        .bg(gpui::rgba(
            scheme.color(ThemeRole::SurfaceContainerLow).to_rgba(),
        ))
        .px(px(18.))
        .py(px(16.))
        .flex()
        .items_center()
        .gap(px(14.))
        .child(circle(glyph, 44., 24., tint, 0.14))
        .child(
            text(page.title(), TITLE_MEDIUM, FontWeight::BOLD)
                .flex_1()
                .min_w(px(0.)),
        )
        .child(icon(
            Icon::ChevronRight,
            21.,
            gpui::rgba(scheme.color(ThemeRole::OnSurfaceVariant).to_rgba()),
        ))
}

pub(super) const PALETTES: [(Palette, &str, &str); 6] = [
    (Palette::Coral, "Coral", "theme-coral"),
    (Palette::Rose, "Rose", "theme-rose"),
    (Palette::Ocean, "Sea Glass", "theme-ocean"),
    (Palette::Forest, "Forest", "theme-forest"),
    (Palette::Indigo, "Indigo", "theme-indigo"),
    (Palette::Amber, "Amber", "theme-amber"),
];

pub(super) fn palette_swatches(palette: Palette) -> [Argb; 3] {
    let seeds = palette.colors();
    // previews always use light seeds even when the current appearance is dark
    [
        seeds.light_primary,
        seeds.light_secondary,
        seeds.light_tertiary,
    ]
}

pub(super) fn palette_card(
    palette: Palette,
    label: &'static str,
    selected: bool,
    scheme: &ThemeScheme,
) -> Div {
    let mut swatches = div().flex().gap(px(6.)).flex_none();
    for (index, seed) in palette_swatches(palette).into_iter().enumerate() {
        swatches = swatches.child(
            div()
                .id((palette.storage_id(), index))
                .debug_selector(move || format!("{}-swatch-{index}", palette.storage_id()))
                .size(px(26.))
                .flex_none()
                .rounded_full()
                .bg(gpui::rgba(seed.to_rgba())),
        );
    }
    let mut row = div()
        .w_full()
        .flex_none()
        .rounded(px(28.))
        .text_color(gpui::rgba(
            scheme
                .color(if selected {
                    ThemeRole::OnPrimaryContainer
                } else {
                    ThemeRole::OnSurface
                })
                .to_rgba(),
        ))
        .bg(gpui::rgba(
            scheme
                .color(if selected {
                    ThemeRole::PrimaryContainer
                } else {
                    ThemeRole::SurfaceContainerLow
                })
                .to_rgba(),
        ))
        .px(px(18.))
        .py(px(16.))
        .flex()
        .items_center()
        .child(swatches.mr(px(16.)))
        .child(
            text(label, TITLE_MEDIUM, FontWeight::BOLD)
                .flex_1()
                .min_w(px(0.)),
        );
    if selected {
        row = row.child(icon(
            Icon::Check,
            22.,
            gpui::rgba(scheme.color(ThemeRole::Primary).to_rgba()),
        ));
    }
    row
}

pub(super) struct GoalStyle {
    pub preference: VoicePreference,
    pub title: &'static str,
    pub description: &'static str,
    pub frequency: &'static str,
    pub tint: Argb,
    pub content: Argb,
    pub curve: [[f32; 2]; 7],
}

pub(super) const GOALS: [GoalStyle; 2] = [
    GoalStyle {
        preference: VoicePreference::Feminine,
        title: "Feminine-Leaning Voice",
        description: "Higher pitch with a brighter timbre",
        frequency: "F0 > 165 Hz",
        tint: FEMININE,
        content: FEMININE_CONTENT,
        curve: [
            [0.52, 0.78],
            [0.63, 0.80],
            [0.72, 0.42],
            [0.83, 0.46],
            [0.91, 0.49],
            [0.94, 0.22],
            [1.0, 0.18],
        ],
    },
    GoalStyle {
        preference: VoicePreference::Masculine,
        title: "Masculine-Leaning Voice",
        description: "Lower pitch with a deeper timbre",
        frequency: "F0 < 165 Hz",
        tint: MASCULINE,
        content: MASCULINE_CONTENT,
        curve: [
            [0.52, 0.24],
            [0.63, 0.20],
            [0.72, 0.60],
            [0.83, 0.55],
            [0.92, 0.51],
            [0.95, 0.78],
            [1.0, 0.82],
        ],
    },
];

pub(super) fn goal_card(style: &GoalStyle, selected: bool, scheme: &ThemeScheme) -> Div {
    let tint = gpui::rgba(style.tint.to_rgba());
    let background = if selected {
        gpui::rgba(scheme.color(ThemeRole::Background).to_rgba()).blend(with_alpha(tint, 0.17))
    } else {
        gpui::rgba(scheme.color(ThemeRole::SurfaceContainerLow).to_rgba())
    };
    let curve_color = background.blend(with_alpha(tint, if selected { 0.72 } else { 0.28 }));
    let points = style.curve;
    let mut heading = div().flex().items_center().child(
        text(style.title, TITLE_LARGE, FontWeight::BOLD)
            .flex_1()
            .min_w(px(0.)),
    );
    if selected {
        heading = heading.child(
            div()
                .size(px(30.))
                .rounded_full()
                .bg(tint)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Icon::Check, 18., gpui::rgba(style.content.to_rgba()))),
        );
    }
    div()
        .relative()
        .w_full()
        .h(px(176.))
        .flex_none()
        .rounded(px(28.))
        .overflow_hidden()
        .bg(background)
        .child(
            canvas(
                move |_, _, _| (),
                move |bounds, _, window, _| {
                    let p = |i: usize| {
                        point(
                            bounds.left() + bounds.size.width * points[i][0],
                            bounds.top() + bounds.size.height * points[i][1],
                        )
                    };
                    // composite once so round caps and the join keep the source alpha without dark seams
                    for segment in [0, 3] {
                        let mut path = PathBuilder::stroke(px(3.));
                        path.move_to(p(segment));
                        path.cubic_bezier_to(p(segment + 3), p(segment + 1), p(segment + 2));
                        if let Ok(path) = path.build() {
                            window.paint_path(path, curve_color);
                        }
                    }
                    for index in [0, 3, 6] {
                        let center = p(index);
                        let mut cap = PathBuilder::fill();
                        cap.move_to(center + point(px(1.5), px(0.)));
                        cap.arc_to(
                            point(px(1.5), px(1.5)),
                            px(0.),
                            true,
                            true,
                            center - point(px(1.5), px(0.)),
                        );
                        cap.arc_to(
                            point(px(1.5), px(1.5)),
                            px(0.),
                            true,
                            true,
                            center + point(px(1.5), px(0.)),
                        );
                        cap.close();
                        if let Ok(path) = cap.build() {
                            window.paint_path(path, curve_color);
                        }
                    }
                },
            )
            .absolute()
            .bottom_0()
            .left_0()
            .w_full()
            .h(px(96.)),
        )
        .child(
            div()
                .relative()
                .size_full()
                .p(px(20.))
                .flex()
                .flex_col()
                .child(heading)
                .child(div().flex_1())
                .child(
                    text(style.description, BODY_MEDIUM, FontWeight::NORMAL).text_color(
                        gpui::rgba(scheme.color(ThemeRole::OnSurfaceVariant).to_rgba()),
                    ),
                )
                .child(spacer(5.))
                .child(text(style.frequency, LABEL_MEDIUM, FontWeight::BOLD).text_color(tint)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_fixture_drives_labels_light_swatches_and_selected_roles_in_both_modes() {
        use crate::design::theme::ThemeMode;
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/android_theme_selector.json"
        ))
        .unwrap();
        for ((palette, label, _), source) in PALETTES
            .into_iter()
            .zip(fixture["rows"].as_array().unwrap())
        {
            assert_eq!(palette.storage_id(), source[0].as_str().unwrap());
            assert_eq!(label, source[1].as_str().unwrap());
            for (color, source) in palette_swatches(palette)
                .into_iter()
                .zip(source.as_array().unwrap().iter().skip(2))
            {
                assert_eq!(format!("{:08X}", color.to_argb()), source.as_str().unwrap());
            }
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                let scheme = ThemeScheme::new(palette, mode);
                for (selected, role) in [
                    (true, ThemeRole::PrimaryContainer),
                    (false, ThemeRole::SurfaceContainerLow),
                ] {
                    let mut card = palette_card(palette, label, selected, &scheme);
                    assert_eq!(
                        card.style().background,
                        Some(gpui::rgba(scheme.color(role).to_rgba()).into())
                    );
                    let content = if selected {
                        ThemeRole::OnPrimaryContainer
                    } else {
                        ThemeRole::OnSurface
                    };
                    assert_eq!(
                        card.style().text.as_ref().and_then(|text| text.color),
                        Some(gpui::rgba(scheme.color(content).to_rgba()).into())
                    );
                }
            }
        }
    }

    #[test]
    fn source_fixture_drives_distinct_goal_copy_curves_icons_and_menu_roles() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/android_more_settings.json"
        ))
        .unwrap();
        for (style, source) in GOALS.iter().zip(fixture["goals"].as_array().unwrap()) {
            assert_eq!(
                style.preference.raw_value(),
                source["raw"].as_str().unwrap()
            );
            assert_eq!(style.title, source["title"].as_str().unwrap());
            assert_eq!(style.description, source["description"].as_str().unwrap());
            assert_eq!(style.frequency, source["frequency"].as_str().unwrap());
            assert_eq!(
                format!("{:08X}", style.tint.to_argb()),
                source["tint"].as_str().unwrap()
            );
            assert_eq!(
                format!("{:08X}", style.content.to_argb()),
                source["content"].as_str().unwrap()
            );
            for (point, source) in style.curve.iter().zip(source["curve"].as_array().unwrap()) {
                assert_eq!(
                    *point,
                    [
                        source[0].as_f64().unwrap() as f32,
                        source[1].as_f64().unwrap() as f32
                    ]
                );
            }
        }
        for ((page, _, icon, role), source) in MENU
            .iter()
            .zip(fixture["settings_menu"].as_array().unwrap())
        {
            assert_eq!(page.title(), source[0].as_str().unwrap());
            assert_eq!(
                icon.path(),
                format!("icons/{}.svg", source[1].as_str().unwrap())
            );
            assert_eq!(
                format!("{role:?}").to_lowercase(),
                source[2].as_str().unwrap()
            );
        }
    }
}
