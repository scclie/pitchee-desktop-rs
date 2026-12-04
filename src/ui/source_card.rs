use crate::{assets::Icon, design::typography::TypeStyle};
use gpui::{Div, FontWeight, Rgba, div, prelude::*, px, svg};

pub(super) fn text(copy: &'static str, style: TypeStyle, weight: FontWeight) -> Div {
    div()
        .text_size(px(f32::from(style.font_size_sp)))
        .line_height(px(f32::from(style.line_height_sp)))
        .font_weight(weight)
        .child(super::onboarding_text::OnboardingText(
            copy,
            style.letter_spacing_sp as f32,
        ))
}

pub(super) fn icon(icon: Icon, size: f32, tint: Rgba) -> gpui::Svg {
    svg()
        .path(icon.path())
        .size(px(size))
        .flex_none()
        .text_color(tint)
}

pub(super) fn circle(icon_id: Icon, size: f32, icon_size: f32, tint: Rgba, alpha: f32) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(with_alpha(tint, alpha))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_id, icon_size, tint))
}

pub(super) fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..color }
}

pub(super) fn spacer(height: f32) -> Div {
    div().h(px(height)).flex_none()
}
