use super::analysis::Analysis;
use crate::{
    advanced::{AdvancedSettings, PitchChartStyle},
    design::{
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
    },
    navigation::appearance_mode,
    passages::PassageSettings,
    realtime::{LiveSession, Phase, Snapshot},
};
use gpui::{
    Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, PathBuilder, Render, Subscription,
    Task, Window, canvas, div, point, prelude::*, px, rgba,
};
use std::{sync::Arc, time::Duration};

pub(super) struct Realtime {
    pub palette: Palette,
    pub advanced: AdvancedSettings,
    pub passages: PassageSettings,
    panel: Entity<Analysis>,
    _panel: Subscription,
    session: Option<LiveSession>,
    data: Snapshot,
    poll: Option<Task<()>>,
    focus: [FocusHandle; 4],
    spectrum: bool,
    accepted: Option<Arc<crate::recording::Recording>>,
}
impl Realtime {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let panel = cx.new(|cx| {
            let mut panel = Analysis::new(cx);
            panel.tools_panel = true;
            panel
        });
        let subscription = cx.observe(&panel, |_, _, cx| cx.notify());
        Self {
            palette: Default::default(),
            advanced: Default::default(),
            passages: Default::default(),
            panel,
            _panel: subscription,
            session: None,
            data: Default::default(),
            poll: None,
            focus: std::array::from_fn(|_| cx.focus_handle()),
            spectrum: false,
            accepted: None,
        }
    }
    pub fn pause(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = &self.session {
            session.pause();
        }
        self.panel.update(cx, |panel, _| panel.stop_playback());
    }
    fn action(&mut self, action: usize, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            0 | 1 => {
                self.spectrum = action == 1;
                cx.notify();
                return;
            }
            2 => match self.data.phase {
                Phase::Starting | Phase::Recording if self.session.is_some() => {
                    self.session.as_ref().unwrap().pause();
                    self.data.phase = Phase::Pausing;
                    self.watch(window, cx);
                    cx.notify();
                    return;
                }
                Phase::Pausing => return,
                Phase::Paused => {
                    self.data.phase = Phase::Starting;
                    self.panel.update(cx, |panel, _| {
                        panel.stop_playback();
                        panel.player = None;
                        panel.player_expanded = false;
                    });
                    self.accepted = None;
                    if let Some(session) = &self.session {
                        session.resume();
                    }
                    self.watch(window, cx);
                    cx.notify();
                    return;
                }
                _ => {}
            },
            3 if matches!(
                self.data.phase,
                Phase::Starting | Phase::Recording | Phase::Pausing
            ) && self.session.is_some() =>
            {
                return;
            }
            _ => {}
        }
        let Some(models) = std::env::var_os("PITCHEE_MODELS_DIR").filter(|path| !path.is_empty())
        else {
            self.data.error = Some("PITCHEE_MODELS_DIR is not set".into());
            cx.notify();
            return;
        };
        let options = match self.advanced.core.analyzer_options() {
            Ok(options) => options,
            Err(error) => {
                self.data.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        self.panel.update(cx, |panel, _| {
            panel.stop_playback();
            panel.player = None;
            panel.player_expanded = false;
        });
        match LiveSession::start(models.into(), options, self.advanced.pitch.f0_rate() as f64) {
            Ok(session) => {
                self.session = Some(session);
                self.data = Snapshot::default();
                self.accepted = None;
                self.watch(window, cx);
            }
            Err(error) => self.data.error = Some(error.to_string()),
        }
        cx.notify();
    }
    fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.poll = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let done = view
                    .update_in(cx, |view, _, cx| {
                        let Some(session) = &view.session else {
                            return true;
                        };
                        view.data = session.snapshot();
                        let done = matches!(
                            view.data.phase,
                            Phase::Paused | Phase::Finished | Phase::Error
                        );
                        if done
                            && let Some(audio) = &view.data.audio
                            && view
                                .accepted
                                .as_ref()
                                .is_none_or(|old| !Arc::ptr_eq(old, audio))
                        {
                            view.panel.update(cx, |panel, _| {
                                panel.stop_playback();
                                panel.player_expanded = false;
                                panel.player =
                                    crate::playback::Playback::new(Arc::clone(audio)).ok();
                            });
                            view.accepted = Some(Arc::clone(audio));
                        }
                        cx.notify();
                        done
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        }));
    }
    fn control(
        &self,
        label: &'static str,
        action: usize,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let color = rgba(scheme.color(ThemeRole::Primary).to_rgba());
        div()
            .id(("live-control", action))
            .debug_selector(move || format!("live-control-{action}"))
            .track_focus(&self.focus[action])
            .cursor_pointer()
            .p(px(12.))
            .rounded(px(12.))
            .text_color(color)
            .when(self.focus[action].is_focused(window), |view| {
                view.border_2().border_color(color)
            })
            .when(
                (action == 0 && !self.spectrum) || (action == 1 && self.spectrum),
                |view| view.bg(rgba(scheme.color(ThemeRole::PrimaryContainer).to_rgba())),
            )
            .child(label)
            .on_click(cx.listener(move |view, event, window, cx| {
                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                    view.focus[action].focus(window);
                    view.action(action, window, cx);
                }
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" | "space" if !event.is_held => view.action(action, window, cx),
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev();
                        } else {
                            window.focus_next();
                        }
                    }
                    _ => return,
                }
                cx.notify();
                cx.stop_propagation();
            }))
    }
}
impl Render for Realtime {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = ThemeScheme::new(self.palette, appearance_mode(window.appearance()));
        self.panel.update(cx, |panel, _| {
            panel.palette = self.palette;
            panel.advanced = self.advanced;
            panel.passages = self.passages.clone();
        });
        let replay = self
            .panel
            .read(cx)
            .player
            .as_ref()
            .filter(|_| {
                self.panel.read(cx).player_expanded
                    && !matches!(
                        self.data.phase,
                        Phase::Starting | Phase::Recording | Phase::Pausing
                    )
            })
            .map(|player| player.status().position_seconds);
        let end = replay.unwrap_or(self.data.elapsed).max(0.001);
        let spectrum = self
            .data
            .spectra
            .iter()
            .rev()
            .find(|frame| frame.seconds <= end)
            .cloned();
        let pitch = self
            .data
            .pitch
            .iter()
            .rfind(|frame| frame.seconds <= end)
            .and_then(|frame| frame.hz);
        let mut body = div()
            .id("realtime-screen")
            .size_full()
            .overflow_y_scroll()
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(if self.spectrum {
                        "Spectrum"
                    } else {
                        "Realtime Pitch"
                    }),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(self.control("Pitch", 0, &scheme, window, cx))
                    .child(self.control("Spectrum", 1, &scheme, window, cx)),
            )
            .child(format!(
                "{:?} · {:.1} s / 120 s",
                self.data.phase, self.data.elapsed
            ))
            .child(
                div()
                    .text_size(px(42.))
                    .font_weight(FontWeight::BOLD)
                    .child(if self.spectrum {
                        spectrum
                            .as_ref()
                            .map_or_else(|| "—".into(), |frame| format!("{:.0} Hz", frame.peak_hz))
                    } else {
                        pitch.map_or_else(|| "—".into(), |hz| format!("{hz:.0} Hz"))
                    }),
            );
        let data = self.data.clone();
        let is_spectrum = self.spectrum;
        let style = self.advanced.pitch.chart_style();
        let gap = self.advanced.pitch.gap_ms() as f64 / 1000.;
        let min = f64::from(self.advanced.core.min_f0_hz());
        let max = f64::from(self.advanced.core.max_f0_hz()).max(min + 20.);
        let color = rgba(scheme.color(ThemeRole::Primary).to_rgba());
        let plot_end = replay
            .map_or(end, |time| ((time / 5.).floor() + 1.) * 5.)
            .min(self.data.elapsed.max(0.001));
        body = body
            .child(
                canvas(
                    move |bounds, _, _| bounds,
                    move |_, bounds, window, _| {
                        let mut path = PathBuilder::stroke(px(2.));
                        let mut connected = false;
                        let mut last = None;
                        let start = plot_end - 5.;
                        if is_spectrum {
                            window.paint_quad(gpui::fill(
                                bounds,
                                rgba(crate::design::colors::SPECTRUM_BACKGROUND.to_rgba()),
                            ));
                            for (index, frame) in
                                data.spectra.iter().enumerate().filter(|(_, frame)| {
                                    frame.seconds >= start && frame.seconds <= plot_end
                                })
                            {
                                let next = data
                                    .spectra
                                    .get(index + 1)
                                    .map_or(plot_end, |frame| frame.seconds)
                                    .min(plot_end);
                                let x = bounds.left()
                                    + bounds.size.width * ((frame.seconds - start) / 5.) as f32;
                                let width = (bounds.size.width
                                    * ((next - frame.seconds).max(0.016) / 5.) as f32)
                                    .min(bounds.right() - x);
                                for band in 0..256 {
                                    let hz = 40. * 200_f32.powf(band as f32 / 255.);
                                    let bin = (hz / frame.bin_hz).round() as usize;
                                    let db = bin
                                        .checked_sub(frame.first_bin)
                                        .and_then(|index| frame.magnitudes.get(index))
                                        .copied()
                                        .unwrap_or(-90.);
                                    window.paint_quad(gpui::fill(
                                        gpui::Bounds::new(
                                            point(
                                                x,
                                                bounds.bottom()
                                                    - bounds.size.height
                                                        * ((band + 1) as f32 / 256.),
                                            ),
                                            gpui::size(
                                                width.max(px(0.)),
                                                bounds.size.height / 256. + px(0.5),
                                            ),
                                        ),
                                        spectrum_color(db),
                                    ));
                                }
                            }
                        } else {
                            for frame in data
                                .pitch
                                .iter()
                                .filter(|frame| frame.seconds >= start && frame.seconds <= plot_end)
                            {
                                if let Some(hz) = frame.hz {
                                    let p = point(
                                        bounds.left()
                                            + bounds.size.width
                                                * ((frame.seconds - start) / 5.) as f32,
                                        bounds.bottom()
                                            - bounds.size.height
                                                * ((f64::from(hz) - min) / (max - min))
                                                    .clamp(0., 1.)
                                                    as f32,
                                    );
                                    if style == PitchChartStyle::Dots {
                                        window.paint_quad(gpui::fill(
                                            gpui::Bounds::new(
                                                p - point(px(2.), px(2.)),
                                                gpui::size(px(4.), px(4.)),
                                            ),
                                            color,
                                        ));
                                    } else if !connected
                                        || last.is_some_and(|last| frame.seconds - last > gap)
                                    {
                                        path.move_to(p);
                                    } else {
                                        path.line_to(p);
                                    }
                                    connected = true;
                                    last = Some(frame.seconds);
                                } else {
                                    connected = false;
                                    last = None;
                                }
                            }
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                        if let Some(time) = replay {
                            let x = bounds.left()
                                + bounds.size.width * ((time - start) / 5.).clamp(0., 1.) as f32;
                            window.paint_quad(gpui::fill(
                                gpui::Bounds::new(
                                    point(x, bounds.top()),
                                    gpui::size(px(2.), bounds.size.height),
                                ),
                                color,
                            ));
                        }
                    },
                )
                .w_full()
                .h(px(220.)),
            )
            .child(if self.spectrum {
                "last 5 seconds · 40 – 8000 Hz (log) · −90 – −15 dBFS".to_owned()
            } else {
                format!("last 5 seconds · {min:.0} – {max:.0} Hz")
            })
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(self.control(
                        if self.session.is_none()
                            || matches!(self.data.phase, Phase::Finished | Phase::Error)
                        {
                            "Start"
                        } else if self.data.phase == Phase::Paused {
                            "Resume"
                        } else {
                            "Pause"
                        },
                        2,
                        &scheme,
                        window,
                        cx,
                    ))
                    .child(self.control("New session", 3, &scheme, window, cx)),
            );
        if let Some(error) = &self.data.error {
            body = body.child(
                div()
                    .text_color(rgba(scheme.color(ThemeRole::Error).to_rgba()))
                    .child(error.clone()),
            );
        }
        body.child(self.panel.clone()).child(
            div()
                .text_size(px(12.))
                .child("session audio and plots are kept in memory only"),
        )
    }
}

fn spectrum_color(db: f32) -> gpui::Rgba {
    use crate::design::colors::{
        SPECTRUM_BACKGROUND, SPECTRUM_BLUE, SPECTRUM_CYAN, SPECTRUM_HIGH, SPECTRUM_PINK,
    };
    let value = ((db + 90.) / 75.).clamp(0., 1.);
    let (a, b, fraction) = if value < 0.28 {
        (SPECTRUM_BACKGROUND, SPECTRUM_BLUE, value / 0.28)
    } else if value < 0.50 {
        (SPECTRUM_BLUE, SPECTRUM_CYAN, (value - 0.28) / 0.22)
    } else if value < 0.68 {
        (SPECTRUM_CYAN, SPECTRUM_PINK, (value - 0.50) / 0.18)
    } else {
        (SPECTRUM_PINK, SPECTRUM_HIGH, (value - 0.68) / 0.32)
    };
    let a = rgba(a.to_rgba());
    let b = rgba(b.to_rgba());
    gpui::Rgba {
        r: a.r + (b.r - a.r) * fraction,
        g: a.g + (b.g - a.g) * fraction,
        b: a.b + (b.b - a.b) * fraction,
        a: 1.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn resume_marks_ui_busy_before_poll_without_creating_input(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Realtime::new(cx));
        view.update_in(cx, |view, window, cx| {
            assert!(view.session.is_none());
            view.session = Some(crate::realtime::tests::paused_fixture());
            view.data.phase = Phase::Paused;
            view.action(2, window, cx);
            assert_eq!(view.data.phase, Phase::Starting);
            assert_eq!(
                view.session.as_ref().unwrap().snapshot().phase,
                Phase::Starting
            );
        });
    }
}
