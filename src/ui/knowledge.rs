use crate::{
    design::theme::{ThemeRole, ThemeScheme},
    knowledge::{ARTICLES, ArticleKey},
};
use gpui::{Div, FontWeight, div, prelude::*, px, rgba};

pub(super) fn card(key: ArticleKey, scheme: &ThemeScheme) -> Div {
    div()
        .w_full()
        .min_w(px(0.))
        .rounded(px(16.))
        .bg(rgba(scheme.color(ThemeRole::SurfaceContainerLow).to_rgba()))
        .px(px(20.))
        .py(px(18.))
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .child(key.title()),
        )
        .child(
            div()
                .text_size(px(14.))
                .text_color(rgba(scheme.color(ThemeRole::OnSurfaceVariant).to_rgba()))
                .truncate()
                .child(key.summary()),
        )
}

pub(super) fn catalog(
    scheme: &ThemeScheme,
    mut control: impl FnMut(Div, usize) -> gpui::AnyElement,
) -> Vec<gpui::AnyElement> {
    let mut body = Vec::new();
    for (index, key) in ARTICLES.into_iter().enumerate() {
        if index == 0 || index == 7 {
            body.push(
                div()
                    .mt(px(12.))
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .child(if index == 0 {
                        "Scoring Guides"
                    } else {
                        "Practice Guides"
                    })
                    .into_any_element(),
            );
        }
        body.push(control(card(key, scheme).mt(px(12.)), index));
    }
    body
}

pub(super) fn article(
    key: ArticleKey,
    scheme: &ThemeScheme,
    mut link: impl FnMut(Div, usize, ArticleKey) -> gpui::AnyElement,
) -> Vec<gpui::AnyElement> {
    let mut body = Vec::new();
    for paragraph in paragraphs(key) {
        let heading = paragraph.starts_with("##");
        let content = paragraph.trim_start_matches('#').trim().replace('*', "");
        body.push(
            div()
                .mb(px(14.))
                .line_height(px(26.))
                .text_size(px(if heading { 20. } else { 16. }))
                .font_weight(if heading {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                })
                .child(content)
                .into_any_element(),
        );
    }
    for (index, (label, target)) in key.related().into_iter().enumerate() {
        body.push(link(
            div()
                .p(px(12.))
                .rounded(px(12.))
                .bg(rgba(scheme.color(ThemeRole::SurfaceContainerLow).to_rgba()))
                .text_color(rgba(scheme.color(ThemeRole::Primary).to_rgba()))
                .child(label),
            index,
            target,
        ));
    }
    body
}

pub(super) fn paragraphs(key: ArticleKey) -> Vec<&'static str> {
    key.markdown()
        .split("\n\n")
        .map(str::trim)
        .filter(|paragraph| {
            !paragraph.is_empty()
                && !paragraph.starts_with("# ")
                && !paragraph.to_lowercase().contains("related reading")
        })
        .collect()
}
