fn nearest_sample(x: f32, left: f32, width: f32, count: usize) -> Option<usize> {
    if count == 0 || !width.is_finite() || width <= 0. || !x.is_finite() {
        return None;
    }
    Some((((x - left) / width).clamp(0., 1.) * count.saturating_sub(1) as f32).round() as usize)
}
use super::history::History;
use crate::{
    dashboard::Metric,
    design::theme::{ThemeRole, ThemeScheme},
    history::format_timestamp,
};
use gpui::{
    Context, Div, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Window, canvas, div,
    fill, point, prelude::*, px, rgba, size,
};

impl History {
    fn select_trend(
        &mut self,
        metric: Metric,
        ids: &[String],
        x: gpui::Pixels,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = nearest_sample(
            f32::from(x),
            f32::from(self.trend_bounds.left()),
            f32::from(self.trend_bounds.size.width),
            ids.len(),
        ) {
            self.trend_selected = Some((metric, ids[index].clone()));
            cx.notify();
        }
    }

    pub(super) fn interactive_trend(
        &self,
        samples: &[(usize, f64)],
        metric: Metric,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let ids = samples
            .iter()
            .map(|(index, _)| self.entries[*index].id.clone())
            .collect::<Vec<_>>();
        let selected = self
            .trend_selected
            .as_ref()
            .filter(|(selected_metric, _)| *selected_metric == metric)
            .and_then(|(_, id)| ids.iter().position(|current| current == id));
        let label = selected.map_or_else(
            || "Drag to inspect · ←/→ to select · Enter to open".into(),
            |index| {
                format!(
                    "{} · {}{}",
                    format_timestamp(self.entries[samples[index].0].timestamp_ms),
                    metric.format(Some(samples[index].1)),
                    if matches!(metric, Metric::Pitch | Metric::Variation) {
                        " Hz"
                    } else {
                        ""
                    }
                )
            },
        );
        let color = rgba(scheme.color(ThemeRole::Primary).to_rgba());
        let weak = cx.entity().downgrade();
        let count = samples.len();
        let hover_ids = ids.clone();
        let down_ids = ids.clone();
        div()
            .id("dashboard-trend")
            .debug_selector(|| "dashboard-trend".to_owned())
            .track_focus(&self.trend_focus)
            .w_full()
            .flex_none()
            .rounded(px(12.))
            .cursor_pointer()
            .when(self.trend_focus.is_focused(window), |view| {
                view.border_2().border_color(color)
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(192.))
                    .child(super::dashboard::trend(samples, metric, scheme, 180.))
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                let _ = weak.update(cx, |view, _| view.trend_bounds = bounds);
                                bounds
                            },
                            move |_, bounds, window, _| {
                                if let Some(index) = selected {
                                    let fraction = if count == 1 {
                                        0.5
                                    } else {
                                        index as f32 / (count - 1) as f32
                                    };
                                    window.paint_quad(fill(
                                        gpui::Bounds::new(
                                            point(
                                                bounds.left() + bounds.size.width * fraction,
                                                bounds.top() + px(12.),
                                            ),
                                            size(px(1.5), bounds.size.height - px(12.)),
                                        ),
                                        color,
                                    ));
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
            .child(div().text_size(px(12.)).child(label))
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                view.select_trend(metric, &hover_ids, event.position.x, cx)
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    view.trend_focus.focus(window);
                    view.select_trend(metric, &down_ids, event.position.x, cx);
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                let current = view
                    .trend_selected
                    .as_ref()
                    .and_then(|(_, id)| ids.iter().position(|current| current == id))
                    .unwrap_or(ids.len().saturating_sub(1));
                let next = match event.keystroke.key.as_str() {
                    "left" => Some(current.saturating_sub(1)),
                    "right" => Some((current + 1).min(ids.len().saturating_sub(1))),
                    "home" => Some(0),
                    "end" => Some(ids.len().saturating_sub(1)),
                    "enter" | "space" if !event.is_held => {
                        if let Some(id) = ids.get(current)
                            && let Some(index) =
                                view.entries.iter().position(|entry| &entry.id == id)
                        {
                            view.open(index, window, cx);
                        }
                        None
                    }
                    "escape" => {
                        view.trend_selected = None;
                        None
                    }
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev();
                        } else {
                            window.focus_next();
                        }
                        None
                    }
                    _ => return,
                };
                if let Some(index) = next
                    && let Some(id) = ids.get(index)
                {
                    view.trend_selected = Some((metric, id.clone()));
                }
                cx.notify();
                cx.stop_propagation();
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn trend_keyboard_selection_retains_record_identity_after_reordering(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|_, cx| History::new(cx));
        cx.simulate_resize(size(px(700.), px(1200.)));
        view.update(cx, |view, cx| {
            let entry = |id: &str, timestamp_ms, score| crate::history::HistoryEntry {
                id: id.into(),
                timestamp_ms,
                score,
                pinned: false,
                profile: "feminization".into(),
                duration_seconds: 1.,
                timbre: 50.,
                naturalness: 60.,
                mean_hz: Some(200.),
                variation_hz: None,
            };
            view.replace_entries(
                vec![
                    entry("new", 1_000_000_000, 60.),
                    entry("old", 100_000_000, 50.),
                ],
                cx,
            );
            view.range = crate::dashboard::Range::All;
            view.page = super::super::dashboard::Page::Metric(Metric::Overall);
            cx.notify();
        });
        cx.run_until_parked();
        let bounds = cx.debug_bounds("dashboard-trend").unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.simulate_keystrokes("home");
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert_eq!(view.trend_selected, Some((Metric::Overall, "old".into())));
            let mut rows = view.entries.clone();
            rows.iter_mut().find(|row| row.id == "old").unwrap().pinned = true;
            view.replace_entries(rows, cx);
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("right");
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert_eq!(view.trend_selected, Some((Metric::Overall, "new".into())))
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(view.trend_selected.is_none());
            assert!(view.detail.is_none());
        });
    }

    #[test]
    fn nearest_sample_handles_empty_single_and_edge_positions() {
        assert_eq!(nearest_sample(0., 0., 100., 0), None);
        assert_eq!(nearest_sample(0., 0., 100., 1), Some(0));
        assert_eq!(nearest_sample(70., 0., 100., 5), Some(3));
        assert_eq!(nearest_sample(-1., 0., 100., 5), Some(0));
        assert_eq!(nearest_sample(200., 0., 100., 5), Some(4));
        assert_eq!(nearest_sample(50., 0., 0., 5), None);
    }
}
