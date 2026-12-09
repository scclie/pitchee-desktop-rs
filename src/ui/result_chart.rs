use super::analysis::Analysis;
use crate::result::AnalysisResult;
use crate::{
    advanced::PitchChartStyle,
    design::theme::{ThemeRole, ThemeScheme},
    session::SessionState,
};
use gpui::{
    Context, Div, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    PathBuilder, Window, canvas, div, fill, point, prelude::*, px, rgba, size,
};

fn duration(result: &AnalysisResult) -> f64 {
    result
        .windows
        .iter()
        .map(|w| w.end_seconds)
        .chain(result.timbre_windows.iter().map(|w| w.end_seconds))
        .chain(result.naturalness_windows.iter().map(|w| w.end_seconds))
        .fold(0., f64::max)
        .max(0.001)
}

impl Analysis {
    fn result_duration(&self) -> f64 {
        let native = match &self.state {
            Some(SessionState::Complete(result)) => duration(result),
            _ => 0.001,
        };
        self.player.as_ref().map_or(native, |player| {
            native.max(player.status().duration_seconds)
        })
    }

    fn inspect_result(
        &mut self,
        chart: usize,
        x: gpui::Pixels,
        seek: bool,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.chart_bounds[chart];
        if let Some(time) = time_at(
            f32::from(x),
            f32::from(bounds.left()),
            f32::from(bounds.size.width),
            self.result_duration(),
        ) {
            self.chart_time = Some(time);
            if seek && let Some(player) = &self.player {
                player.seek_seconds(time);
            }
            cx.notify();
        }
    }

    pub(super) fn result_plot(
        &self,
        chart: usize,
        result: &AnalysisResult,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let title = ["Pitch Curve", "Timbre score curve", "Naturalness Curve"][chart];
        let segments = if chart == 0 {
            super::pitch::segments(&result.windows)
        } else {
            super::result_details::score_segments(if chart == 1 {
                &result.timbre_windows
            } else {
                &result.naturalness_windows
            })
        };
        let style = if chart == 0 {
            self.advanced.pitch.chart_style()
        } else {
            PitchChartStyle::Curve
        };
        let maximum = if chart == 0 { 600. } else { 100. };
        let duration = self.result_duration();
        let color = rgba(scheme.color(ThemeRole::Primary).to_rgba());
        let grid = rgba(scheme.color(ThemeRole::OutlineVariant).to_rgba());
        let time = self.chart_time.or_else(|| {
            self.player
                .as_ref()
                .map(|player| player.status().position_seconds)
        });
        let playhead = self
            .player
            .as_ref()
            .map(|player| player.status().position_seconds);
        let label = time.map_or_else(
            || {
                format!(
                    "0 – {duration:.1} s · {}",
                    if segments.is_empty() {
                        "Not detected"
                    } else {
                        "Drag to inspect or seek"
                    }
                )
            },
            |time| {
                let value = value_at(result, chart, time).map_or_else(
                    || "Not detected".into(),
                    |value| {
                        if chart == 0 {
                            format!("{value:.0} Hz")
                        } else {
                            format!("{value:.1}")
                        }
                    },
                );
                format!("{time:.2} s · {value}")
            },
        );
        let weak = cx.entity().downgrade();
        div()
            .id(("result-plot", chart))
            .debug_selector(move || format!("result-plot-{chart}"))
            .track_focus(&self.chart_focus[chart])
            .w_full()
            .flex_none()
            .rounded(px(16.))
            .p(px(16.))
            .bg(rgba(scheme.color(ThemeRole::SurfaceContainerLow).to_rgba()))
            .cursor_pointer()
            .when(self.chart_focus[chart].is_focused(window), |view| {
                view.border_2().border_color(color)
            })
            .child(div().font_weight(FontWeight::BOLD).child(title))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let _ = weak.update(cx, |view, _| view.chart_bounds[chart] = bounds);
                        bounds
                    },
                    move |_, bounds, window, _| {
                        for fraction in [0., 0.5, 1.] {
                            let mut path = PathBuilder::stroke(px(1.));
                            path.move_to(point(
                                bounds.left(),
                                bounds.top() + bounds.size.height * fraction,
                            ));
                            path.line_to(point(
                                bounds.right(),
                                bounds.top() + bounds.size.height * fraction,
                            ));
                            if let Ok(path) = path.build() {
                                window.paint_path(path, grid);
                            }
                        }
                        for segment in &segments {
                            let mut path = PathBuilder::stroke(px(2.));
                            for (index, (seconds, value)) in segment.iter().enumerate() {
                                let position = point(
                                    bounds.left() + bounds.size.width * (seconds / duration) as f32,
                                    bounds.bottom()
                                        - bounds.size.height
                                            * (value / maximum).clamp(0., 1.) as f32,
                                );
                                if style == PitchChartStyle::Dots || segment.len() == 1 {
                                    window.paint_quad(fill(
                                        gpui::Bounds::new(
                                            position - point(px(2.), px(2.)),
                                            size(px(4.), px(4.)),
                                        ),
                                        color,
                                    ));
                                } else if index == 0 {
                                    path.move_to(position);
                                } else {
                                    path.line_to(position);
                                }
                            }
                            if style == PitchChartStyle::Curve
                                && segment.len() > 1
                                && let Ok(path) = path.build()
                            {
                                window.paint_path(path, color);
                            }
                        }
                        if let Some(time) = time {
                            let x = bounds.left()
                                + bounds.size.width * (time / duration).clamp(0., 1.) as f32;
                            window.paint_quad(fill(
                                gpui::Bounds::new(
                                    point(x, bounds.top()),
                                    size(px(1.5), bounds.size.height),
                                ),
                                color,
                            ));
                        }
                        if let Some(playhead) = playhead
                            && time.is_none_or(|selected| (selected - playhead).abs() > 0.01)
                        {
                            let x = bounds.left()
                                + bounds.size.width * (playhead / duration).clamp(0., 1.) as f32;
                            window.paint_quad(fill(
                                gpui::Bounds::new(
                                    point(x, bounds.top()),
                                    size(px(1.), bounds.size.height),
                                ),
                                grid,
                            ));
                        }
                    },
                )
                .w_full()
                .h(px(120.))
                .mt(px(12.)),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgba(scheme.color(ThemeRole::OnSurfaceVariant).to_rgba()))
                    .child(label),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    view.chart_focus[chart].focus(window);
                    view.chart_drag = Some(chart);
                    if let Some(player) = &view.player {
                        view.seeking = Some(player.status().playing);
                        player.pause();
                    }
                    view.inspect_result(chart, event.position.x, true, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                if view.chart_drag.is_none_or(|active| active == chart) {
                    view.inspect_result(
                        chart,
                        event.position.x,
                        view.chart_drag == Some(chart),
                        cx,
                    );
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |view, event: &gpui::MouseUpEvent, window, cx| {
                    if view.chart_drag == Some(chart) {
                        view.inspect_result(chart, event.position.x, true, cx);
                        view.chart_drag = None;
                        view.finish_scrub(window, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |view, event: &gpui::MouseUpEvent, window, cx| {
                    if view.chart_drag == Some(chart) {
                        view.inspect_result(chart, event.position.x, true, cx);
                        view.chart_drag = None;
                        view.finish_scrub(window, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                let duration = view.result_duration();
                let current = view.chart_time.unwrap_or(0.);
                let step = if event.keystroke.modifiers.shift {
                    5.
                } else {
                    1.
                };
                let target = match event.keystroke.key.as_str() {
                    "left" => Some(current - step),
                    "right" => Some(current + step),
                    "home" => Some(0.),
                    "end" => Some(duration),
                    "escape" => {
                        view.chart_time = None;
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
                if let Some(time) = target {
                    let time = time.clamp(0., duration);
                    view.chart_time = Some(time);
                    if let Some(player) = &view.player {
                        player.seek_seconds(time);
                    }
                }
                cx.notify();
                cx.stop_propagation();
            }))
    }
}

fn time_at(x: f32, left: f32, width: f32, duration: f64) -> Option<f64> {
    if !x.is_finite()
        || !width.is_finite()
        || width <= 0.
        || !duration.is_finite()
        || duration <= 0.
    {
        return None;
    }
    Some(f64::from(((x - left) / width).clamp(0., 1.)) * duration)
}

fn value_at(result: &AnalysisResult, chart: usize, seconds: f64) -> Option<f64> {
    if chart == 0 {
        return result
            .windows
            .iter()
            .rev()
            .find(|window| window.start_seconds <= seconds && seconds <= window.end_seconds)
            .and_then(|window| window.f0_hz);
    }
    let windows = if chart == 1 {
        &result.timbre_windows
    } else {
        &result.naturalness_windows
    };
    windows
        .iter()
        .rev()
        .find(|window| window.start_seconds <= seconds && seconds <= window.end_seconds)
        .map(|window| window.score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn result_chart_click_and_keys_seek_paused_pcm_without_audio_output(
        cx: &mut gpui::TestAppContext,
    ) {
        use std::sync::Arc;
        let result = AnalysisResult::parse(include_str!(
            "../../tests/fixtures/native-feminization.json"
        ))
        .unwrap();
        let (view, cx) = cx.add_window_view(|_, cx| Analysis::new(cx));
        cx.simulate_resize(size(px(700.), px(1400.)));
        view.update(cx, |view, cx| {
            view.read_only = true;
            view.state = Some(SessionState::Complete(result.clone()));
            view.player = Some(
                crate::playback::Playback::new(Arc::new(crate::recording::Recording {
                    samples: vec![0.; 1000],
                    sample_rate: 100,
                    channels: 1,
                }))
                .unwrap(),
            );
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_event(gpui::ScrollWheelEvent {
            position: point(px(350.), px(700.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-600.))),
            ..Default::default()
        });
        cx.run_until_parked();
        let bounds = view.update(cx, |view, _| view.chart_bounds[0]);
        assert!(
            bounds.top() >= px(0.) && bounds.bottom() <= px(1400.),
            "chart bounds: {bounds:?}"
        );
        cx.simulate_click(bounds.center(), Default::default());
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!((view.chart_time.unwrap() - 5.).abs() < 0.1);
            let status = view.player.as_ref().unwrap().status();
            assert!((status.position_seconds - 5.).abs() < 0.1);
            assert!(!status.playing && !status.opening);
            assert!(view.chart_drag.is_none() && view.seeking.is_none());
        });
        cx.simulate_keystrokes("home right right");
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert_eq!(view.chart_time, Some(2.));
            assert_eq!(view.player.as_ref().unwrap().status().position_seconds, 2.);
            assert!(matches!(view.state, Some(SessionState::Complete(ref current)) if *current == result));
            assert!(view.session.is_none());
        });
        cx.simulate_keystrokes("end escape");
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(view.chart_time.is_none());
            assert!(!view.player.as_ref().unwrap().status().playing);
        });
    }

    #[test]
    fn inspection_does_not_invent_values_in_speech_gaps() {
        let mut result = AnalysisResult::parse(include_str!(
            "../../tests/fixtures/native-feminization.json"
        ))
        .unwrap();
        result.windows = vec![
            crate::result::PitchWindow {
                start_seconds: 0.,
                end_seconds: 1.,
                f0_hz: Some(200.),
            },
            crate::result::PitchWindow {
                start_seconds: 2.,
                end_seconds: 3.,
                f0_hz: None,
            },
        ];
        assert_eq!(value_at(&result, 0, 0.5), Some(200.));
        assert_eq!(value_at(&result, 0, 1.5), None);
        assert_eq!(value_at(&result, 0, 2.5), None);
        assert_eq!(time_at(150., 100., 100., 10.), Some(5.));
        assert_eq!(time_at(999., 100., 100., 10.), Some(10.));
        assert_eq!(time_at(50., 100., 100., 10.), Some(0.));
        assert_eq!(time_at(10., 0., 0., 10.), None);
    }
}
