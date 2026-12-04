use crate::{
    design::{
        theme::{ThemeRole, ThemeScheme},
        typography::*,
    },
    passages::{PassageSource, ReadingPassage},
};
use gpui::{AnyElement, Div, FontWeight, div, prelude::*, px, rgba};

pub(super) const ROW_IDS: [&str; 6] = [
    "passage-0",
    "passage-1",
    "passage-2",
    "passage-3",
    "passage-4",
    "passage-5",
];

fn native_text(copy: &'static str, style: TypeStyle, weight: FontWeight) -> Div {
    // passage punctuation uses native unicode shaping rather than the fixed ascii source helper
    div()
        .text_size(px(style.font_size_sp as f32))
        .line_height(px(style.line_height_sp as f32))
        .font_weight(weight)
        .child(copy)
}
pub(super) fn heading() -> impl IntoElement {
    native_text("Reading passages", TITLE_LARGE, FontWeight::BOLD)
        .id("passage-heading")
        .debug_selector(|| "passage-heading".into())
}

pub(super) fn segments(
    selected: PassageSource,
    scheme: &ThemeScheme,
    mut control: impl FnMut(Div, &'static str, usize) -> AnyElement,
) -> Div {
    let mut row = div()
        .w_full()
        .flex_none()
        .rounded(px(16.))
        .p(px(4.))
        .gap(px(4.))
        .flex()
        .bg(rgba(
            scheme.color(ThemeRole::SurfaceContainerHigh).to_rgba(),
        ));
    for (source, label, id, index) in [
        (PassageSource::Official, "Official", "passage-official", 1),
        (PassageSource::Custom, "Custom", "passage-custom", 2),
    ] {
        let is_selected = source == selected;
        let mut segment = div()
            .flex_1()
            .min_w(px(0.))
            .h(px(48.))
            .rounded(px(12.))
            .px(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgba(
                scheme
                    .color(if is_selected {
                        ThemeRole::OnPrimaryContainer
                    } else {
                        ThemeRole::OnSurfaceVariant
                    })
                    .to_rgba(),
            ))
            .child(native_text(
                label,
                LABEL_LARGE,
                if is_selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                },
            ));
        if is_selected {
            segment = segment.bg(rgba(scheme.color(ThemeRole::PrimaryContainer).to_rgba()));
        }
        row = row.child(control(segment, id, index));
    }
    row
}

pub(super) fn official_row(
    passage: ReadingPassage<'static>,
    selected: bool,
    scheme: &ThemeScheme,
) -> Div {
    let radio_color = rgba(
        scheme
            .color(if selected {
                ThemeRole::Primary
            } else {
                ThemeRole::OnSurfaceVariant
            })
            .to_rgba(),
    );
    let mut radio = div()
        .size(px(20.))
        .rounded_full()
        .border_2()
        .border_color(radio_color)
        .flex()
        .items_center()
        .justify_center();
    if selected {
        radio = radio.child(div().size(px(10.)).rounded_full().bg(radio_color));
    }
    div()
        .w_full()
        .flex_none()
        .py(px(10.))
        .flex()
        .items_center()
        .child(
            div()
                .size(px(48.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(radio),
        )
        .child(
            div()
                .ml(px(8.))
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(native_text(
                    passage.title,
                    TITLE_SMALL,
                    FontWeight::SEMIBOLD,
                ))
                .child(
                    native_text(passage.text, BODY_SMALL, FontWeight::NORMAL)
                        .text_color(rgba(scheme.color(ThemeRole::OnSurfaceVariant).to_rgba()))
                        .line_clamp(2),
                ),
        )
}

pub(super) fn save_button(enabled: bool, scheme: &ThemeScheme) -> Div {
    let on_surface = rgba(scheme.color(ThemeRole::OnSurface).to_rgba());
    let mut button = div()
        .flex_none()
        .min_w(px(58.))
        .px(px(24.))
        .h(px(40.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if enabled {
            rgba(scheme.color(ThemeRole::Primary).to_rgba())
        } else {
            gpui::Rgba {
                a: 0.12,
                ..on_surface
            }
        })
        .text_color(if enabled {
            rgba(scheme.color(ThemeRole::OnPrimary).to_rgba())
        } else {
            gpui::Rgba {
                a: 0.38,
                ..on_surface
            }
        })
        .child(native_text("Save passage", LABEL_LARGE, FontWeight::MEDIUM));
    button.style().align_self = Some(gpui::AlignSelf::FlexStart);
    button
}

pub(super) fn saved_label(scheme: &ThemeScheme) -> impl IntoElement {
    native_text(
        "Using your custom passage",
        LABEL_MEDIUM,
        FontWeight::MEDIUM,
    )
    .id("passage-saved")
    .debug_selector(|| "passage-saved".into())
    .mt(px(8.))
    .text_color(rgba(scheme.color(ThemeRole::Primary).to_rgba()))
}
