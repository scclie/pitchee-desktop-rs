use super::source_card::{circle, icon, spacer, text, with_alpha};
use crate::{
    assets::Icon,
    design::{
        colors::*,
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
