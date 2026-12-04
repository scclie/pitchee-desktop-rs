use super::source_card::{spacer, text};
use crate::{
    assets::{AUTHOR_LVY_PATH, AUTHOR_RYO_PATH, AUTHOR_SCCLIE_PATH, LOGO_PATH},
    design::{
        theme::{ThemeRole, ThemeScheme},
        typography::*,
    },
};
use gpui::{AnyElement, Div, FontWeight, ObjectFit, div, img, prelude::*, px, rgba};

pub(super) const VERSION: &str = concat!("Version ", env!("CARGO_PKG_VERSION"));
pub(super) const IDENTITY: &str = "unofficial Rust port";
pub(super) const PORT_HEADING: &str = "Rust port";
pub(super) const AUTHORS: [(&str, &str, &str); 2] = [
    (
        "Lvy Zhan",
        "https://github.com/HaoduyouduDev",
        AUTHOR_LVY_PATH,
    ),
    ("Ryo Feng", "https://github.com/RyouDYFZ", AUTHOR_RYO_PATH),
];
pub(super) const REPOSITORY_DESCRIPTION: &str = "View the Pitchee Android source code and releases";
pub(super) const PORT_AUTHOR: (&str, &str, &str) =
    ("scclie", "https://github.com/scclie", AUTHOR_SCCLIE_PATH);
pub(super) const LINKS: [&str; 6] = [
    AUTHORS[0].1,
    AUTHORS[1].1,
    "https://github.com/project-pitchee/Pitchee-Android",
    "https://github.com/Project-Pitchee/Core",
    PORT_AUTHOR.1,
    "https://github.com/scclie/pitchee-desktop-rs",
];
pub(super) const LICENSES: [&str; 9] = [
    "PitcheeCore (GPL-3.0-only)",
    "Swift-F0 (MIT)",
    "Silero VAD (MIT)",
    "SpeechBrain (Apache-2.0)",
    "ncnn (BSD-3-Clause)",
    "AndroidX / Jetpack Compose (Apache-2.0)",
    "Markwon (Apache-2.0)",
    "Material Symbols (Apache-2.0)",
    "Pitchee Articles (GPL-3.0-only)",
];

// indices include the parent heading and keep keyboard reveal on the actual link rows
pub(super) const LINK_ITEMS: [usize; 6] = [8, 9, 17, 34, 39, 43];

pub(super) fn header(scheme: &ThemeScheme) -> Div {
    div()
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(16.))
        .child(
            img(LOGO_PATH)
                .id("about-logo")
                .debug_selector(|| "about-logo".into())
                .size(px(66.))
                .flex_none()
                .rounded(px(18.))
                .object_fit(ObjectFit::Cover),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(text("Pitchee Desktop", HEADLINE_SMALL, FontWeight::BLACK))
                .child(
                    text(VERSION, BODY_MEDIUM, FontWeight::NORMAL)
                        .text_color(rgba(scheme.color(ThemeRole::OnSurfaceVariant).to_rgba())),
                )
                .child(
                    text(IDENTITY, BODY_SMALL, FontWeight::NORMAL)
                        .text_color(rgba(scheme.color(ThemeRole::OnSurfaceVariant).to_rgba())),
                ),
        )
}

pub(super) fn author(index: usize, scheme: &ThemeScheme) -> Div {
    let (name, url, portrait) = AUTHORS[index];
    author_row(name, url, portrait, index, scheme)
}

fn author_row(
    name: &'static str,
    url: &'static str,
    portrait: &'static str,
    index: usize,
    scheme: &ThemeScheme,
) -> Div {
    div()
        .w_full()
        .min_h(px(76.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            img(portrait)
                .id(("about-portrait", index))
                .debug_selector(move || format!("about-portrait-{index}"))
                .size(px(52.))
                .flex_none()
                .rounded_full()
                .object_fit(ObjectFit::Cover),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(text(name, TITLE_MEDIUM, FontWeight::SEMIBOLD))
                .child(spacer(3.))
                .child(
                    text(url, BODY_SMALL, FontWeight::NORMAL)
                        .text_color(rgba(scheme.color(ThemeRole::Primary).to_rgba())),
                ),
        )
}

pub(super) fn content(
    scheme: &ThemeScheme,
    mut control: impl FnMut(Div, &'static str, usize) -> AnyElement,
) -> Vec<AnyElement> {
    let heading = |copy| text(copy, TITLE_SMALL, FontWeight::BOLD).flex_none();
    let muted = |copy| {
        text(copy, BODY_SMALL, FontWeight::NORMAL)
            .flex_none()
            .text_color(rgba(scheme.color(ThemeRole::OnSurfaceVariant).to_rgba()))
    };
    let divider = || {
        div()
            .w_full()
            .h(px(1.))
            .flex_none()
            .bg(rgba(scheme.color(ThemeRole::OutlineVariant).to_rgba()))
    };
    let link = |index, style| {
        text(LINKS[index], style, FontWeight::NORMAL)
            .w_full()
            .flex_none()
            .text_color(rgba(scheme.color(ThemeRole::Primary).to_rgba()))
    };
    let mut items = vec![
        spacer(24.).into_any_element(),
        header(scheme)
            .id("about-header")
            .debug_selector(|| "about-header".into())
            .into_any_element(),
        spacer(22.).into_any_element(),
        divider().into_any_element(),
        spacer(18.).into_any_element(),
        heading("Authors").into_any_element(),
        muted("original Android app authors").into_any_element(),
        control(author(0, scheme), "about-lvy", 1),
        control(author(1, scheme), "about-ryo", 2),
        spacer(16.).into_any_element(),
        divider().into_any_element(),
        spacer(18.).into_any_element(),
        heading("Repository").into_any_element(),
        spacer(4.).into_any_element(),
        muted(REPOSITORY_DESCRIPTION).into_any_element(),
        spacer(6.).into_any_element(),
        control(link(2, BODY_MEDIUM), "about-repository", 3),
        spacer(18.).into_any_element(),
        divider().into_any_element(),
        spacer(18.).into_any_element(),
        heading("Open source").into_any_element(),
        muted("original Android app credits").into_any_element(),
        spacer(8.).into_any_element(),
    ];
    for license in LICENSES {
        items.push(muted(license).py(px(3.)).into_any_element());
    }
    items.extend([
        spacer(8.).into_any_element(),
        control(link(3, BODY_SMALL), "about-core", 4),
        spacer(22.).into_any_element(),
        divider().into_any_element(),
        spacer(18.).into_any_element(),
        heading(PORT_HEADING)
            .id("about-port-heading")
            .debug_selector(|| "about-port-heading".into())
            .into_any_element(),
        control(
            author_row(PORT_AUTHOR.0, PORT_AUTHOR.1, PORT_AUTHOR.2, 2, scheme),
            "about-port-author",
            5,
        ),
        spacer(8.).into_any_element(),
        muted("Rust port repository").into_any_element(),
        spacer(4.).into_any_element(),
        control(link(5, BODY_SMALL), "about-port-repository", 6),
        spacer(8.).into_any_element(),
        muted("Rust port: GPUI (Apache-2.0), ONNX Runtime (MIT)").into_any_element(),
        spacer(24.).into_any_element(),
    ]);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_and_mode_uses_source_primary_links_without_extra_controls() {
        use crate::design::{palette::Palette, theme::ThemeMode};
        for palette in [
            Palette::Coral,
            Palette::Rose,
            Palette::Ocean,
            Palette::Forest,
            Palette::Indigo,
            Palette::Amber,
        ] {
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                let scheme = ThemeScheme::new(palette, mode);
                let mut controls = Vec::new();
                let items = content(&scheme, |mut card, id, index| {
                    controls.push((id, index));
                    if (3..=4).contains(&index) || index == 6 {
                        assert_eq!(
                            card.style().text.as_ref().and_then(|style| style.color),
                            Some(rgba(scheme.color(ThemeRole::Primary).to_rgba()).into())
                        );
                    }
                    card.into_any_element()
                });
                assert_eq!(items.len(), 46);
                assert_eq!(
                    controls,
                    [
                        ("about-lvy", 1),
                        ("about-ryo", 2),
                        ("about-repository", 3),
                        ("about-core", 4),
                        ("about-port-author", 5),
                        ("about-port-repository", 6)
                    ]
                );
            }
        }
    }

    #[test]
    fn source_fixture_preserves_called_about_copy_author_mapping_and_explicit_adaptations() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/android_about.json")).unwrap();
        for ((name, url, image), expected) in AUTHORS
            .into_iter()
            .zip(fixture["authors"].as_array().unwrap())
        {
            assert_eq!(name, expected[0]);
            assert_eq!(url, expected[1]);
            assert_eq!(image, expected[2]);
        }
        for (license, expected) in LICENSES
            .into_iter()
            .zip(fixture["licenses"].as_array().unwrap())
        {
            assert_eq!(license, expected);
        }
        assert_eq!(REPOSITORY_DESCRIPTION, fixture["repository"][1]);
        assert_eq!(LINKS[2], fixture["repository"][2]);
        assert_eq!(LINKS[3], fixture["core_canonical_url"]);
        assert_ne!(LINKS[3], fixture["core_source_url"]);
        assert_eq!(VERSION, format!("Version {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(IDENTITY, "unofficial Rust port");
        let port: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/port_about.json")).unwrap();
        assert_eq!(PORT_AUTHOR.0, port["author"]);
        assert_eq!(PORT_HEADING, port["section"]);
        assert_eq!(PORT_AUTHOR.1, port["profile"]);
        assert_eq!(PORT_AUTHOR.2, port["image"]);
        assert_eq!(LINKS[4], port["profile"]);
        assert_eq!(LINKS[5], port["repository"]);
        assert!(!AUTHORS.iter().any(|author| author.0 == PORT_AUTHOR.0));
    }
}
