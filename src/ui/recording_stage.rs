use super::analysis::Analysis;
use crate::{
    design::theme::{ThemeRole, ThemeScheme},
    session::SessionState,
};
use gpui::{
    Context, Div, KeyDownEvent, Window, canvas, div, fill, point, prelude::*, px, rgba, size,
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

struct Tween {
    from: f32,
    target: f32,
    start: Instant,
    duration: Duration,
}

impl Default for Tween {
    fn default() -> Self {
        Self {
            from: 0.,
            target: 0.,
            start: Instant::now(),
            duration: Duration::ZERO,
        }
    }
}

impl Tween {
    fn value(&self, now: Instant) -> f32 {
        let fraction = if self.duration.is_zero() {
            1.
        } else {
            (now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32())
                .clamp(0., 1.)
        };
        self.from + (self.target - self.from) * fraction
    }
    fn retarget(&mut self, target: f32, now: Instant, millis: u64) {
        if self.target != target {
            self.from = self.value(now);
            self.target = target;
            self.start = now;
            self.duration = Duration::from_millis(millis);
        }
    }
    fn moving(&self, now: Instant) -> bool {
        self.from != self.target && now.saturating_duration_since(self.start) < self.duration
    }
}

#[derive(Default)]
pub(super) struct CaptureVisual {
    amplitudes: VecDeque<f32>,
    progress: Tween,
    alpha: Tween,
    recording_since: Option<Instant>,
}

pub(super) struct Frame {
    pub progress: f32,
    pub alpha: f32,
    pub pulse: f32,
    pub moving: bool,
}

impl CaptureVisual {
    pub(super) fn push_peak(&mut self, peak: f32) {
        let peak = if peak.is_finite() {
            peak.clamp(0., 1.)
        } else {
            0.
        };
        let previous = self.amplitudes.back().copied().unwrap_or(0.);
        if self.amplitudes.len() == 72 {
            self.amplitudes.pop_front();
        }
        self.amplitudes
            .push_back(previous * 0.45 + peak.sqrt() * 0.55);
    }

    pub(super) fn frame(&mut self, active: bool, busy: bool, target: f32, now: Instant) -> Frame {
        if active {
            self.recording_since.get_or_insert(now);
        } else {
            self.recording_since = None;
        }
        self.alpha.retarget(if active { 1. } else { 0. }, now, 220);
        self.progress.retarget(
            if target.is_finite() {
                target.clamp(0., 1.)
            } else {
                0.
            },
            now,
            if active { 260 } else { 360 },
        );
        let phase = self.recording_since.map_or(0., |start| {
            (now.saturating_duration_since(start).as_secs_f32() / 0.9) % 2.
        });
        Frame {
            progress: self.progress.value(now),
            alpha: self.alpha.value(now),
            pulse: 1. + 0.08 * (1. - (phase - 1.).abs()),
            moving: active || busy || self.alpha.moving(now) || self.progress.moving(now),
        }
    }

    pub(super) fn waveform(&self, scheme: &ThemeScheme, alpha: f32) -> impl IntoElement {
        let values = self.amplitudes.iter().copied().collect::<Vec<_>>();
        let color = rgba(scheme.color(ThemeRole::Primary).to_rgba());
        canvas(
            move |bounds, _, _| bounds,
            move |_, bounds, window, _| {
                let step = bounds.size.width / 72.;
                let width = (step * 0.34).clamp(px(1.5), px(4.));
                for index in 0..72 {
                    let amplitude = if values.is_empty() {
                        0.
                    } else {
                        values[index * values.len() / 72]
                    };
                    let half = px(2.) + bounds.size.height * (0.46 * amplitude);
                    let origin = point(
                        bounds.left() + step * (index as f32 + 0.5) - width / 2.,
                        bounds.center().y - half,
                    );
                    window.paint_quad(
                        fill(
                            gpui::Bounds::new(origin, size(width, half * 2.)),
                            super::source_card::with_alpha(
                                color,
                                alpha * (0.30 + amplitude * 0.45),
                            ),
                        )
                        .corner_radii(width / 2.),
                    );
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

impl Analysis {
    pub(super) fn history_save_content(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let color = |role| rgba(scheme.color(role).to_rgba());
        let saving = self
            .session
            .as_ref()
            .is_some_and(|session| session.is_saving());
        let saved = self
            .save_error
            .clone()
            .map(Err)
            .or_else(|| {
                self.session
                    .as_ref()
                    .and_then(|session| session.save_status())
            })
            .or_else(|| {
                self.history
                    .as_ref()
                    .and_then(|store| store.as_ref().err())
                    .cloned()
                    .map(Err)
            });
        let mut body = div().flex().flex_col().gap(px(8.));
        if saving {
            return body.child(
                div()
                    .id("retry-history-save")
                    .track_focus(&self.save_focus)
                    .p(px(12.))
                    .rounded(px(12.))
                    .bg(color(ThemeRole::PrimaryContainer))
                    .child("Saving recording…")
                    .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "tab" {
                            if event.keystroke.modifiers.shift {
                                window.focus_prev();
                            } else {
                                window.focus_next();
                            }
                            cx.stop_propagation();
                        }
                    })),
            );
        }
        match saved {
            Some(Ok(_)) => body.child(
                div()
                    .text_color(color(ThemeRole::Primary))
                    .child("Saved to history"),
            ),
            Some(Err(error)) => {
                body = body.child(div().text_color(color(ThemeRole::Error)).child(format!("Could not save history: {error}. Keep this window open to retain the recording.")));
                body.child(
                    div()
                        .id("retry-history-save")
                        .debug_selector(|| "retry-history-save".to_owned())
                        .track_focus(&self.save_focus)
                        .cursor_pointer()
                        .p(px(12.))
                        .rounded(px(12.))
                        .bg(color(ThemeRole::PrimaryContainer))
                        .text_color(color(ThemeRole::OnPrimaryContainer))
                        .when(self.save_focus.is_focused(window), |view| {
                            view.border_2().border_color(color(ThemeRole::Primary))
                        })
                        .child("Retry saving")
                        .on_click(cx.listener(|view, event, window, cx| {
                            if matches!(event, gpui::ClickEvent::Mouse(_)) {
                                view.save_focus.focus(window);
                                view.retry_history_save(window, cx);
                            }
                            cx.stop_propagation();
                        }))
                        .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "enter" | "space" if !event.is_held => {
                                    view.retry_history_save(window, cx)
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
                            cx.stop_propagation();
                        })),
                )
            }
            None => body,
        }
    }

    pub(super) fn retry_history_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref().filter(|session| {
            !session.is_saving() && matches!(session.state(), SessionState::Complete(_))
        }) else {
            return;
        };
        let store = match self.history.clone() {
            Some(Ok(store)) => Ok(store),
            Some(Err(_)) => {
                crate::history::HistoryStore::from_environment().map_err(|e| e.to_string())
            }
            None => return,
        };
        match store {
            Ok(store) => {
                self.history = Some(Ok(store.clone()));
                match session.retry_save(store) {
                    Ok(true) => {
                        self.save_error = None;
                        self.watch_session(window, cx);
                    }
                    Ok(false) => {}
                    Err(error) => self.save_error = Some(error.to_string()),
                }
            }
            Err(error) => self.save_error = Some(error),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn retry_button_saves_without_models_and_preserves_result_and_player(
        cx: &mut gpui::TestAppContext,
    ) {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let path = directory.path().join("blocked");
        std::fs::write(&path, b"untouched").unwrap();
        let store = crate::history::HistoryStore::new(path.clone());
        let session = crate::session::tests::completed_fixture();
        session.retry_save(store.clone()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while session.is_saving() {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let original_audio = session.audio().unwrap();
        let result = session.state();
        let (view, cx) = cx.add_window_view(|_, cx| Analysis::new(cx));
        cx.simulate_resize(gpui::size(px(700.), px(1400.)));
        view.update(cx, |view, cx| {
            view.state = Some(result);
            view.player = Some(crate::playback::Playback::new(original_audio.clone()).unwrap());
            view.session = Some(session);
            view.history = Some(Ok(store.clone()));
            cx.notify();
        });
        cx.run_until_parked();
        std::fs::rename(&path, directory.path().join("preserved")).unwrap();
        cx.simulate_event(gpui::ScrollWheelEvent {
            position: point(px(350.), px(700.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-600.))),
            ..Default::default()
        });
        cx.run_until_parked();
        let button = cx.debug_bounds("retry-history-save").unwrap();
        assert!(
            button.bottom() <= px(1400.),
            "retry button bounds: {button:?}"
        );
        cx.simulate_click(button.center(), Default::default());
        let deadline = Instant::now() + Duration::from_secs(5);
        while view.update(cx, |view, _| view.session.as_ref().unwrap().is_saving()) {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        cx.run_until_parked();
        view.update(cx, |view, _| {
            let session = view.session.as_ref().unwrap();
            assert!(
                matches!(session.save_status(), Some(Ok(_))),
                "save status: {:?}, focus: {:?}",
                session.save_status(),
                view.save_error
            );
            assert!(matches!(view.state, Some(SessionState::Complete(_))));
            assert!(view.player.is_some());
            assert!(std::sync::Arc::ptr_eq(
                &session.audio().unwrap(),
                &original_audio
            ));
        });
        assert_eq!(store.list().unwrap().entries.len(), 1);
        assert_eq!(
            std::fs::read(directory.path().join("preserved")).unwrap(),
            b"untouched"
        );
    }

    #[test]
    fn waveform_is_bounded_smoothed_and_never_uses_nonfinite_levels() {
        let mut visual = CaptureVisual::default();
        visual.push_peak(0.25);
        assert!((visual.amplitudes[0] - 0.275).abs() < 0.00001);
        visual.push_peak(0.);
        assert!((visual.amplitudes[1] - 0.12375).abs() < 0.00001);
        for _ in 0..200 {
            visual.push_peak(1.);
        }
        assert_eq!(visual.amplitudes.len(), 72);
        visual.push_peak(f32::NAN);
        assert!(
            visual
                .amplitudes
                .iter()
                .all(|v| v.is_finite() && (0. ..=1.).contains(v))
        );
    }

    #[test]
    fn progress_retargets_from_current_value_and_waveform_fades_after_stop() {
        let now = std::time::Instant::now();
        let mut visual = CaptureVisual::default();
        visual.frame(true, false, 1., now);
        let mid = visual.frame(true, false, 1., now + Duration::from_millis(130));
        assert!((mid.progress - 0.5).abs() < 0.01);
        assert!(mid.alpha > 0.);
        assert!((1. ..=1.08).contains(&mid.pulse));
        let stopped = visual.frame(false, true, 0.11, now + Duration::from_millis(130));
        assert_eq!(mid.progress, stopped.progress);
        assert_eq!(mid.alpha, stopped.alpha);
        let end = visual.frame(false, true, 0.11, now + Duration::from_secs(2));
        assert_eq!(end.alpha, 0.);
        assert!((end.progress - 0.11).abs() < 0.001);
    }
}
