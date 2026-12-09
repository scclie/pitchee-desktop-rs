use super::analysis::Analysis;
use crate::{
    design::theme::{ThemeRole, ThemeScheme},
    insight::{Insight, Metric},
    knowledge::{ARTICLES, ArticleKey},
    result::AnalysisResult,
};
use gpui::{
    Context, Div, FontWeight, KeyDownEvent, ScrollHandle, Window, div, prelude::*, px, rgba,
};

#[derive(Clone, Copy)]
pub(super) enum DetailPage {
    Rules,
    Article(ArticleKey),
    Library,
}

impl Analysis {
    fn detail_control(
        &self,
        card: Div,
        index: usize,
        page: Option<DetailPage>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let focused = self.detail_focus[index].is_focused(window);
        let focus_color = rgba(
            ThemeScheme::new(
                self.palette,
                crate::navigation::appearance_mode(window.appearance()),
            )
            .color(ThemeRole::Primary)
            .to_rgba(),
        );
        card.id(("result-control", index))
            .track_focus(&self.detail_focus[index])
            .cursor_pointer()
            .when(focused, |card| card.border_2().border_color(focus_color))
            .on_click(cx.listener(move |view, event, window, cx| {
                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                    view.open_detail(page, window, cx);
                }
            }))
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" | "space" if !event.is_held => view.open_detail(page, window, cx),
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev();
                        } else {
                            window.focus_next();
                        }
                    }
                    "escape" => view.open_detail(None, window, cx),
                    _ => return,
                }
                if let Some(index) = view
                    .detail_focus
                    .iter()
                    .position(|focus| focus.is_focused(window))
                {
                    let item = if index == 0 {
                        0
                    } else {
                        match view.detail {
                            Some(DetailPage::Library) => index + 2 + usize::from(index >= 8),
                            Some(DetailPage::Article(key)) => {
                                1 + super::knowledge::paragraphs(key).len() + index
                            }
                            _ => 0,
                        }
                    };
                    if view.detail.is_some() {
                        view.detail_scroll.scroll_to_item(item);
                    }
                }
                cx.stop_propagation();
                cx.notify();
            }))
    }

    pub(super) fn open_detail(
        &mut self,
        page: Option<DetailPage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if page.is_some() {
            self.stop_playback();
        }
        self.detail = page;
        self.detail_scroll = ScrollHandle::new();
        self.detail_focus[0].focus(window);
        cx.notify();
    }

    pub(super) fn result_content(
        &self,
        result: &AnalysisResult,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let color = |role| rgba(scheme.color(role).to_rgba());
        let insight = Insight::from(result);
        use crate::design::{colors::*, theme::ThemeMode};
        let dark = crate::navigation::appearance_mode(window.appearance()) == ThemeMode::Dark;
        let mut body = div().w_full().flex_none().flex().flex_col().gap(px(12.));
        body = body.child(div().text_color(color(ThemeRole::OnSurfaceVariant)).child(
            super::result_comparison::delta_text(
                self.previous.as_ref().map(|entry| entry.score),
                Some(result.composite),
                false,
            ),
        ));
        if let Some(error) = &self.comparison_error {
            body = body.child(format!("Previous result is unavailable: {error}"));
        }
        body = body.child(self.comparison_control(scheme, window, cx));
        if self.compare_previous {
            body = body.child("curves and scoring details still describe this recording");
        }
        let previous_display = self.previous.as_ref().filter(|_| self.compare_previous);
        if let Some(bottleneck) = &insight.bottleneck {
            body = body.child(
                div()
                    .rounded(px(16.))
                    .p(px(20.))
                    .bg(rgba(
                        if dark {
                            DANGER_CONTAINER_DARK
                        } else {
                            DANGER_CONTAINER
                        }
                        .to_rgba(),
                    ))
                    .text_color(rgba(
                        if dark { DANGER_CONTENT_DARK } else { DANGER }.to_rgba(),
                    ))
                    .child(div().text_size(px(14.)).child("Main bottleneck"))
                    .child(
                        div()
                            .mt(px(6.))
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .child(bottleneck.title),
                    )
                    .child(div().mt(px(10.)).child(bottleneck.guidance))
                    .child(self.detail_control(
                        div().mt(px(14.)).child("View scoring details"),
                        0,
                        Some(DetailPage::Rules),
                        window,
                        cx,
                    )),
            );
        } else if result.composite > 60. {
            body = body.child(
                div()
                    .rounded(px(16.))
                    .p(px(20.))
                    .bg(rgba(
                        if dark {
                            SUCCESS_CONTAINER_DARK
                        } else {
                            SUCCESS_CONTAINER
                        }
                        .to_rgba(),
                    ))
                    .text_color(rgba(
                        if dark { SUCCESS_CONTENT_DARK } else { SUCCESS }.to_rgba(),
                    ))
                    .child("Assessment result")
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .child("Your voice passes"),
                    )
                    .child("No main bottleneck was triggered.")
                    .child(self.detail_control(
                        div().mt(px(14.)).child("View scoring details"),
                        0,
                        Some(DetailPage::Rules),
                        window,
                        cx,
                    )),
            );
        } else {
            body = body.child(
                self.detail_control(
                    div()
                        .p(px(12.))
                        .text_color(color(ThemeRole::Primary))
                        .child("View scoring details"),
                    0,
                    Some(DetailPage::Rules),
                    window,
                    cx,
                ),
            );
        }
        let mut metrics = div()
            .rounded(px(24.))
            .p(px(20.))
            .bg(color(ThemeRole::SurfaceContainer))
            .flex()
            .flex_col()
            .gap(px(12.));
        for (index, (metric, label, value)) in [
            (
                Metric::Timbre,
                "Timbre score S",
                format!(
                    "{:.1}",
                    previous_display.map_or(result.vfp, |entry| entry.timbre)
                ),
            ),
            (
                Metric::Naturalness,
                "Naturalness N",
                format!(
                    "{:.1}",
                    previous_display.map_or(result.naturalness, |entry| entry.naturalness)
                ),
            ),
            (
                Metric::Pitch,
                "Mean pitch F0",
                previous_display
                    .map_or(result.mean_hz, |entry| entry.mean_hz)
                    .map_or_else(|| "Not detected".into(), |hz| format!("{hz:.0} Hz")),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            metrics = metrics.child(
                self.detail_control(
                    div()
                        .flex()
                        .justify_between()
                        .gap(px(12.))
                        .child(label)
                        .child(
                            div()
                                .child(div().font_weight(FontWeight::BOLD).child(value))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(color(ThemeRole::OnSurfaceVariant))
                                        .child(super::result_comparison::delta_text(
                                            self.previous.as_ref().and_then(|entry| match metric {
                                                Metric::Timbre => Some(entry.timbre),
                                                Metric::Naturalness => Some(entry.naturalness),
                                                Metric::Pitch => entry.mean_hz,
                                            }),
                                            match metric {
                                                Metric::Timbre => Some(result.vfp),
                                                Metric::Naturalness => Some(result.naturalness),
                                                Metric::Pitch => result.mean_hz,
                                            },
                                            metric == Metric::Pitch,
                                        )),
                                ),
                        ),
                    index + 1,
                    Some(DetailPage::Article(ArticleKey::for_metric(metric))),
                    window,
                    cx,
                ),
            );
        }
        body = body.child(metrics);
        let suggestion = div()
            .p(px(20.))
            .rounded(px(16.))
            .bg(color(ThemeRole::SurfaceContainerLow))
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child("Suggestions"),
            )
            .child(if let Some(key) = insight.article {
                super::knowledge::card(key, scheme)
            } else {
                div()
                    .mt(px(12.))
                    .child("There isn’t a matching article for this result yet.")
            });
        body = body.child(
            self.detail_control(
                suggestion,
                4,
                Some(
                    insight
                        .article
                        .map_or(DetailPage::Library, DetailPage::Article),
                ),
                window,
                cx,
            ),
        );
        for chart in 0..3 {
            body = body.child(self.result_plot(chart, result, scheme, window, cx));
        }
        body
    }

    pub(super) fn detail_view(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let color = |role| rgba(scheme.color(role).to_rgba());
        let title = match self.detail {
            Some(DetailPage::Rules) => "Scoring rules",
            Some(DetailPage::Article(key)) => key.title(),
            _ => "Voice Library",
        };
        let mut body = div()
            .id("result-details")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.detail_scroll)
            .px(px(20.))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .text_color(color(ThemeRole::OnSurface))
            .child(self.detail_control(
                div().text_color(color(ThemeRole::Primary)).child("← Back"),
                0,
                None,
                window,
                cx,
            ))
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            );
        match self.detail {
            Some(DetailPage::Article(key)) => {
                body = body.children(super::knowledge::article(
                    key,
                    scheme,
                    |card, index, target| {
                        self.detail_control(
                            card,
                            index + 1,
                            Some(DetailPage::Article(target)),
                            window,
                            cx,
                        )
                        .into_any_element()
                    },
                ))
            }
            Some(DetailPage::Library) => {
                body = body.children(super::knowledge::catalog(scheme, |card, index| {
                    self.detail_control(
                        card,
                        index + 1,
                        Some(DetailPage::Article(ARTICLES[index])),
                        window,
                        cx,
                    )
                    .into_any_element()
                }))
            }
            Some(DetailPage::Rules) => {
                if let Some(crate::session::SessionState::Complete(result)) = &self.state {
                    let insight = Insight::from(result);
                    body = body
                        .child(
                            div()
                                .text_color(color(ThemeRole::Primary))
                                .child("Overall score"),
                        )
                        .child(
                            div()
                                .text_size(px(48.))
                                .font_weight(FontWeight::BOLD)
                                .child(format!("{:.1}", result.composite)),
                        )
                        .child("60 is the passing score.")
                        .child("Matched rule")
                        .child(
                            div()
                                .text_size(px(22.))
                                .font_weight(FontWeight::BOLD)
                                .child(insight.name),
                        )
                        .child(insight.description)
                        .child(insight.impact)
                        .child(format!(
                            "Base {:.1} → Final {:.1}",
                            result.details.base_score, result.composite
                        ));
                    body = body.children(super::scoring_rules::sections(result, scheme));
                }
            }
            None => {}
        }
        body
    }
}

pub(super) fn score_segments(windows: &[crate::result::ScoreWindow]) -> Vec<Vec<(f64, f64)>> {
    let mut segments = Vec::new();
    let mut current = Vec::new();
    let mut end = None;
    for window in windows {
        if end.is_some_and(|end| window.start_seconds > end) && !current.is_empty() {
            segments.push(std::mem::take(&mut current));
        }
        current.push((
            window.start_seconds + (window.end_seconds - window.start_seconds) / 2.,
            window.score,
        ));
        end = Some(window.end_seconds);
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_curves_keep_native_values_and_break_only_at_time_gaps() {
        use crate::result::ScoreWindow;
        let windows = [
            ScoreWindow {
                start_seconds: 0.,
                end_seconds: 1.,
                score: 20.,
            },
            ScoreWindow {
                start_seconds: 0.5,
                end_seconds: 1.5,
                score: 80.,
            },
            ScoreWindow {
                start_seconds: 2.,
                end_seconds: 3.,
                score: 40.,
            },
        ];
        assert_eq!(
            score_segments(&windows),
            vec![vec![(0.5, 20.), (1., 80.)], vec![(2.5, 40.)]]
        );
        let extreme = [ScoreWindow {
            start_seconds: f64::MAX / 2.,
            end_seconds: f64::MAX,
            score: 50.,
        }];
        assert!(score_segments(&extreme)[0][0].0.is_finite());
    }
}
