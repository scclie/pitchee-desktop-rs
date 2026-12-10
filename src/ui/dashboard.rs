use super::history::History;
use crate::{
    dashboard::{Metric, Range, Selection, average, change, chart_range},
    design::theme::{ThemeRole, ThemeScheme},
    history::format_timestamp,
};
use gpui::{
    Context, Div, FontWeight, KeyDownEvent, PathBuilder, Window, canvas, div, fill, point,
    prelude::*, px, rgba, size,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Page {
    Overview,
    History,
    Metric(Metric),
    Activity,
}

impl History {
    pub(super) fn route_dashboard(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page = page;
        self.trend_selected = None;
        self.scroll = gpui::ScrollHandle::new();
        if page == Page::Activity {
            if self.activity_day.is_none() {
                match super::activity::today() {
                    Ok(day) => {
                        self.activity_day = Some(day);
                        self.activity_month = Some(day.month_start());
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            self.activity_focus[0].focus(window);
        } else {
            self.dashboard_focus[if page == Page::Overview { 0 } else { 9 }].focus(window);
        }
        cx.notify();
    }

    pub(super) fn dashboard_control(
        &self,
        card: Div,
        index: usize,
        page: Page,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let focus_color = rgba(
            ThemeScheme::new(
                self.palette,
                crate::navigation::appearance_mode(window.appearance()),
            )
            .color(ThemeRole::Primary)
            .to_rgba(),
        );
        card.id(("dashboard-control", index))
            .track_focus(&self.dashboard_focus[index])
            .cursor_pointer()
            .when(self.dashboard_focus[index].is_focused(window), |view| {
                view.border_2().border_color(focus_color)
            })
            .on_click(cx.listener(move |view, event, window, cx| {
                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                    view.route_dashboard(page, window, cx);
                }
            }))
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" | "space" if !event.is_held => view.route_dashboard(page, window, cx),
                    "escape" if !event.is_held => view.route_dashboard(Page::Overview, window, cx),
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev();
                        } else {
                            window.focus_next();
                        }
                    }
                    _ => return,
                }
                view.reveal_dashboard_focus(window);
                cx.notify();
                cx.stop_propagation();
            }))
    }

    fn reveal_dashboard_focus(&self, window: &Window) {
        let notices = usize::from(self.loading)
            + usize::from(self.error.is_some())
            + usize::from(!self.warnings.is_empty());
        if let Some(index) = self
            .dashboard_focus
            .iter()
            .position(|focus| focus.is_focused(window))
        {
            self.scroll.scroll_to_item(match (self.page, index) {
                (_, 9) => 0,
                (Page::Overview, 0..=3) => 1,
                (Page::Overview, 4) => 3 + notices,
                (Page::Overview, 5 | 6) => 4 + notices,
                (Page::Overview, 7) => 5 + notices,
                (Page::Overview, _) => 2 + notices,
                _ => 2,
            });
        }
    }

    fn range_picker(&self, scheme: &ThemeScheme, window: &Window, cx: &mut Context<Self>) -> Div {
        let mut row = div().w_full().flex();
        for (index, range) in Range::ALL.into_iter().enumerate() {
            row = row.child(
                div()
                    .id(("dashboard-range", index))
                    .track_focus(&self.dashboard_focus[index])
                    .flex_1()
                    .min_w(px(0.))
                    .py(px(10.))
                    .border_1()
                    .border_color(rgba(scheme.color(ThemeRole::Outline).to_rgba()))
                    .cursor_pointer()
                    .text_center()
                    .bg(rgba(
                        scheme
                            .color(if self.range == range {
                                ThemeRole::SecondaryContainer
                            } else {
                                ThemeRole::Surface
                            })
                            .to_rgba(),
                    ))
                    .when(self.dashboard_focus[index].is_focused(window), |view| {
                        view.border_2()
                    })
                    .child(range.label())
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.range = range;
                        view.trend_selected = None;
                        view.dashboard_focus[index].focus(window);
                        cx.notify();
                    }))
                    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" if !event.is_held => view.range = range,
                            "left" => {
                                let i = (index + 3) % 4;
                                view.range = Range::ALL[i];
                                view.dashboard_focus[i].focus(window);
                            }
                            "right" => {
                                let i = (index + 1) % 4;
                                view.range = Range::ALL[i];
                                view.dashboard_focus[i].focus(window);
                            }
                            "tab" => {
                                if event.keystroke.modifiers.shift {
                                    window.focus_prev();
                                } else {
                                    window.focus_next();
                                }
                            }
                            _ => return,
                        }
                        view.reveal_dashboard_focus(window);
                        view.trend_selected = None;
                        cx.notify();
                        cx.stop_propagation();
                    })),
            );
        }
        row
    }

    pub(super) fn dashboard_content(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let color = |role| rgba(scheme.color(role).to_rgba());
        if self.page == Page::Activity {
            return self.activity_content(scheme, window, cx);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_millis().min(u128::from(u64::MAX)) as u64);
        let mut body = div()
            .id("dashboard-overview")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(20.))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.));
        if self.page != Page::Overview {
            body = body.child(
                self.dashboard_control(
                    div()
                        .text_color(color(ThemeRole::Primary))
                        .child("← Dashboard"),
                    9,
                    Page::Overview,
                    window,
                    cx,
                ),
            );
        }
        body = body
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(match self.page {
                        Page::Metric(metric) => metric.title(),
                        _ => "Dashboard",
                    }),
            )
            .child(self.range_picker(scheme, window, cx));
        if self.loading {
            body = body.child("Opening saved analysis");
        }
        if let Some(error) = &self.error {
            body = body.child(
                div()
                    .text_color(color(ThemeRole::Error))
                    .child(error.clone()),
            );
        }
        if !self.warnings.is_empty() {
            body = body.child(
                div()
                    .text_color(color(ThemeRole::Error))
                    .child(self.warnings.join("; ")),
            );
        }
        let selection =
            match Selection::build_with_live(&self.entries, &self.live_entries, self.range, now) {
                Ok(selection) => selection,
                Err(error) => return body.child(error.to_string()),
            };
        match self.page {
            Page::Overview => {
                body = body
                    .child(
                        self.dashboard_control(
                            card(scheme)
                                .px(px(16.))
                                .py(px(14.))
                                .child(format!("{} assessments", selection.visible.len())),
                            8,
                            Page::Activity,
                            window,
                            cx,
                        ),
                    )
                    .child(self.metric_card(Metric::Overall, 4, &selection, scheme, window, cx));
                body = body
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .w_full()
                            .child(div().flex_1().min_w(px(0.)).child(self.metric_card(
                                Metric::Naturalness,
                                5,
                                &selection,
                                scheme,
                                window,
                                cx,
                            )))
                            .child(div().flex_1().min_w(px(0.)).child(self.metric_card(
                                Metric::Timbre,
                                6,
                                &selection,
                                scheme,
                                window,
                                cx,
                            ))),
                    )
                    .child(self.metric_card(Metric::Pitch, 7, &selection, scheme, window, cx));
                if selection.visible.is_empty() {
                    body = body.child("Your analysis results will appear here.");
                }
            }
            Page::Metric(metric) => {
                let samples = selection.samples(&self.entries, metric);
                let latest = samples.last().map(|(_, value)| *value);
                let values: Vec<_> = samples.iter().map(|(_, value)| *value).collect();
                let unit =
                    if matches!(metric, Metric::Pitch | Metric::Variation) && latest.is_some() {
                        " Hz"
                    } else {
                        ""
                    };
                let latest_date = samples.last().map_or_else(String::new, |(index, _)| {
                    format_timestamp(self.entries[*index].timestamp_ms)
                });
                body = body.child(card(scheme).p(px(18.)).child("Latest").child(div().text_size(px(48.)).font_weight(FontWeight::BOLD).child(format!("{}{unit}", metric.format(latest)))).child(latest_date))
                    .child(format!("Average {}   Minimum {}   Maximum {}", metric.format(average(values.iter().copied())), metric.format(values.iter().copied().reduce(f64::min)), metric.format(values.iter().copied().reduce(f64::max))))
                    .child(self.interactive_trend(&samples, metric, scheme, window, cx))
                    .child("The chart uses one assessment per day: the one with that day’s highest overall score.")
                    .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child("About this metric"))
                    .child(metric.description()).child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child("Related assessments"));
                if samples.is_empty() {
                    body = body.child("Complete more assessments to see a trend here.");
                }
                let row_indices = std::rc::Rc::new(
                    samples
                        .iter()
                        .rev()
                        .map(|(index, _)| *index)
                        .collect::<Vec<_>>(),
                );
                for (index, value) in samples.into_iter().rev() {
                    let row_indices = row_indices.clone();
                    body = body.child(
                        div()
                            .id(("dashboard-record", index))
                            .track_focus(&self.focus[index + 1])
                            .cursor_pointer()
                            .rounded(px(16.))
                            .bg(color(ThemeRole::SurfaceContainerLow))
                            .p(px(16.))
                            .flex_none()
                            .child(format_timestamp(self.entries[index].timestamp_ms))
                            .child(format!(
                                "{}{}",
                                metric.format(Some(value)),
                                if matches!(metric, Metric::Pitch | Metric::Variation) {
                                    " Hz"
                                } else {
                                    ""
                                }
                            ))
                            .child(self.history_actions(&self.entries[index], scheme, window, cx))
                            .when(self.entries[index].pinned, |view| {
                                view.child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(color(ThemeRole::Primary))
                                        .child("Pinned"),
                                )
                            })
                            .on_click(cx.listener(move |view, event, window, cx| {
                                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                                    view.open(index, window, cx);
                                }
                            }))
                            .on_key_down(cx.listener(
                                move |view, event: &KeyDownEvent, window, cx| {
                                    match event.keystroke.key.as_str() {
                                        "enter" | "space" if !event.is_held => {
                                            view.open(index, window, cx)
                                        }
                                        "escape" => {
                                            view.route_dashboard(Page::Overview, window, cx)
                                        }
                                        "tab" => {
                                            if event.keystroke.modifiers.shift {
                                                window.focus_prev();
                                            } else {
                                                window.focus_next();
                                            }
                                        }
                                        _ => return,
                                    }
                                    if let Some(position) = row_indices
                                        .iter()
                                        .position(|index| view.focus[*index + 1].is_focused(window))
                                    {
                                        let notices = usize::from(view.loading)
                                            + usize::from(view.error.is_some())
                                            + usize::from(!view.warnings.is_empty());
                                        view.scroll.scroll_to_item(10 + notices + position);
                                    }
                                    cx.notify();
                                    cx.stop_propagation();
                                },
                            )),
                    );
                }
            }
            Page::History | Page::Activity => {}
        }
        body
    }

    fn metric_card(
        &self,
        metric: Metric,
        focus: usize,
        selection: &Selection,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let latest = selection
            .daily
            .last()
            .and_then(|index| metric.value(&self.entries[*index]));
        let baseline = selection.baseline(&self.entries, metric);
        let change = latest
            .zip(baseline)
            .and_then(|(latest, baseline)| change(latest, baseline));
        let samples = selection.samples(&self.entries, metric);
        use gpui::AnimationExt;
        let value_animation = gpui::SharedString::from(format!(
            "dashboard-value-{}-{:x}",
            metric.title(),
            latest.unwrap_or(0.).to_bits()
        ));
        let mut content = card(scheme)
            .p(px(18.))
            .child(div().font_weight(FontWeight::BOLD).child(metric.title()))
            .child(
                div()
                    .text_size(px(if metric == Metric::Overall { 52. } else { 34. }))
                    .font_weight(FontWeight::BOLD)
                    .with_animation(
                        value_animation,
                        gpui::Animation::new(std::time::Duration::from_millis(650))
                            .with_easing(gpui::ease_out_quint()),
                        move |value, fraction| {
                            value.child(
                                metric.format(latest.map(|value| value * f64::from(fraction))),
                            )
                        },
                    ),
            )
            .child(format!("Average {}", metric.format(baseline)));
        if let Some(change) = change {
            content = content.child(
                div()
                    .text_color(rgba(
                        scheme
                            .color(if change > 0. {
                                ThemeRole::Primary
                            } else {
                                ThemeRole::Error
                            })
                            .to_rgba(),
                    ))
                    .child(format!(
                        "{} {:.0}%",
                        if change > 0. { "↑" } else { "↓" },
                        change.abs()
                    )),
            );
        }
        if !samples.is_empty() {
            content = content.child(trend(
                &samples,
                metric,
                scheme,
                if metric == Metric::Overall { 126. } else { 70. },
            ));
        }
        if metric == Metric::Overall && samples.len() >= 2 {
            let short_date = |index: usize| {
                crate::calendar::local_date(self.entries[index].timestamp_ms).map_or_else(
                    |_| "--".into(),
                    |date| format!("{}/{}", date.month, date.day),
                )
            };
            content = content.child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(12.))
                    .child(short_date(samples[0].0))
                    .child(short_date(samples[samples.len() - 1].0)),
            );
        }
        self.dashboard_control(content, focus, Page::Metric(metric), window, cx)
    }
}

fn card(scheme: &ThemeScheme) -> Div {
    div()
        .w_full()
        .min_w(px(0.))
        .flex_none()
        .rounded(px(16.))
        .bg(rgba(scheme.color(ThemeRole::SurfaceContainerLow).to_rgba()))
}

pub(super) fn trend(
    samples: &[(usize, f64)],
    metric: Metric,
    scheme: &ThemeScheme,
    height: f32,
) -> impl IntoElement {
    use gpui::AnimationExt;
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for (index, value) in samples {
        index.hash(&mut hasher);
        value.to_bits().hash(&mut hasher);
    }
    let animation_id =
        gpui::SharedString::from(format!("trend-{}-{:x}", metric.title(), hasher.finish()));
    let values: Vec<_> = samples.iter().map(|(_, value)| *value).collect();
    let (min, max) = if matches!(metric, Metric::Pitch | Metric::Variation) {
        chart_range(&values)
    } else {
        (0., 100.)
    };
    let role = match metric {
        Metric::Overall => ThemeRole::Primary,
        Metric::Naturalness | Metric::Variation => ThemeRole::Secondary,
        Metric::Pitch => ThemeRole::Tertiary,
        Metric::Timbre => ThemeRole::Primary,
    };
    let color = if metric == Metric::Timbre {
        rgba(crate::design::colors::INSIGHT_AMBER.to_rgba())
    } else {
        rgba(scheme.color(role).to_rgba())
    };
    canvas(
        move |bounds, _, _| bounds,
        move |_, bounds, window, _| {
            let points: Vec<_> = values
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    point(
                        bounds.left()
                            + bounds.size.width
                                * if values.len() == 1 {
                                    0.5
                                } else {
                                    index as f32 / (values.len() - 1) as f32
                                },
                        bounds.bottom()
                            - bounds.size.height
                                * ((value - min) / (max - min).max(1.)).clamp(0., 1.) as f32,
                    )
                })
                .collect();
            if points.len() == 1 {
                window.paint_quad(
                    fill(
                        gpui::Bounds::new(
                            points[0] - point(px(3.5), px(3.5)),
                            size(px(7.), px(7.)),
                        ),
                        color,
                    )
                    .corner_radii(px(3.5)),
                );
            }
            let Some(first) = points.first() else {
                return;
            };
            let mut path = PathBuilder::stroke(px(2.));
            path.move_to(*first);
            for index in 0..points.len().saturating_sub(1) {
                let previous = points[index.saturating_sub(1)];
                let current = points[index];
                let next = points[index + 1];
                let after = points[(index + 2).min(points.len() - 1)];
                let a = point(
                    current.x + (next.x - previous.x) / 6.,
                    current.y + (next.y - previous.y) / 6.,
                );
                let b = point(
                    next.x - (after.x - current.x) / 6.,
                    next.y - (after.y - current.y) / 6.,
                );
                path.cubic_bezier_to(next, a, b);
            }
            if points.len() > 1
                && let Ok(path) = path.build()
            {
                window.paint_path(path, color);
            }
        },
    )
    .w_full()
    .h(px(height))
    .mt(px(12.))
    .with_animation(
        animation_id,
        gpui::Animation::new(std::time::Duration::from_millis(650))
            .with_easing(gpui::ease_out_quint()),
        |chart, fraction| chart.opacity(fraction),
    )
}
