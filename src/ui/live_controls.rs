use super::realtime::Realtime;
use crate::{
    design::theme::{ThemeRole, ThemeScheme},
    realtime::Phase,
};
use gpui::{
    Context, Div, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Window, div,
    prelude::*, px, rgba,
};

fn previous_page(total: f64, end: Option<f64>) -> (f64, f64) {
    let end = match end {
        None => total,
        Some(end) if end <= 5. => total.min(5.),
        Some(end) => (end - 5.).min(total),
    };
    ((end - 5.).max(0.), end)
}

impl Realtime {
    pub(super) fn rewind(&mut self, cx: &mut Context<Self>) {
        let Some(audio) = self.data.audio.as_ref() else {
            return;
        };
        let (start, end) = previous_page(self.data.elapsed, self.replay_end);
        let audio = match replay_audio(audio, start, end) {
            Ok(audio) => audio,
            Err(error) => {
                self.history_error = Some(error);
                cx.notify();
                return;
            }
        };
        self.panel.update(cx, |panel, _| {
            panel.stop_playback();
            panel.player = crate::playback::Playback::new(audio).ok();
            panel.player_expanded = true;
        });
        self.replay_start = start;
        self.replay_end = Some(end);
        self.seek_replay(start, cx);
    }
    pub(super) fn seek_replay(&mut self, time: f64, cx: &mut Context<Self>) {
        let time = time.clamp(
            self.replay_start,
            self.replay_end.unwrap_or(self.data.elapsed),
        );
        let relative = time - self.replay_start;
        self.inspect_time = Some(time);
        self.panel.update(cx, |panel, _| {
            panel.stop_playback();
            if let Some(player) = &panel.player {
                player.seek_seconds(relative);
                panel.player_expanded = true;
            }
        });
        cx.notify();
    }
    fn plot_end(&self, cx: &Context<Self>) -> f64 {
        self.replay_end
            .unwrap_or_else(|| {
                let panel = self.panel.read(cx);
                if panel.player_expanded
                    && !matches!(
                        self.data.phase,
                        Phase::Starting | Phase::Recording | Phase::Pausing
                    )
                    && let Some(player) = &panel.player
                {
                    return ((((player.status().position_seconds + self.replay_start) / 5.)
                        .floor()
                        + 1.)
                        * 5.)
                        .min(self.data.elapsed);
                }
                self.data.elapsed
            })
            .max(0.001)
    }
    fn inspect(
        &mut self,
        x: gpui::Pixels,
        y: gpui::Pixels,
        seek: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let width = f32::from(self.plot_bounds.size.width);
        if width <= 0. {
            return;
        }
        let end = self.plot_end(cx);
        let fraction = (f32::from(x - self.plot_bounds.left()) / width).clamp(0., 1.);
        let time = (end - 5. + 5. * f64::from(fraction)).clamp(0., self.data.elapsed);
        self.inspect_time = Some(time);
        let height = f32::from(self.plot_bounds.size.height);
        if self.spectrum && height > 0. {
            self.inspect_hz = Some(
                40. * 200_f32
                    .powf((f32::from(self.plot_bounds.bottom() - y) / height).clamp(0., 1.)),
            );
        }
        if seek {
            if matches!(
                self.data.phase,
                Phase::Starting | Phase::Recording | Phase::Pausing
            ) && let Some(session) = &self.session
            {
                self.pending_seek = Some(time);
                session.pause();
                self.data.phase = Phase::Pausing;
                self.watch(window, cx);
            } else {
                self.seek_replay(time, cx);
            }
        }
        cx.notify();
    }
    pub(super) fn interactive_plot(
        &self,
        plot: impl IntoElement,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let color = rgba(scheme.color(ThemeRole::Primary).to_rgba());
        div()
            .id("live-plot")
            .debug_selector(|| "live-plot".to_owned())
            .track_focus(&self.focus[6])
            .w_full()
            .flex_none()
            .cursor_pointer()
            .child(plot)
            .when(self.focus[6].is_focused(window), |view| {
                view.border_2().border_color(color)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, window, cx| {
                    view.focus[6].focus(window);
                    view.inspect(event.position.x, event.position.y, true, window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, window, cx| {
                view.inspect(
                    event.position.x,
                    event.position.y,
                    event.pressed_button == Some(MouseButton::Left),
                    window,
                    cx,
                );
            }))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                let end = view.plot_end(cx);
                let start = (end - 5.).max(0.);
                let current = view.inspect_time.unwrap_or(end);
                let step = if event.keystroke.modifiers.shift {
                    1.
                } else {
                    0.1
                };
                let target = match event.keystroke.key.as_str() {
                    "left" => Some(current - step),
                    "right" => Some(current + step),
                    "home" => Some(start),
                    "end" => Some(end),
                    "escape" => {
                        view.inspect_time = None;
                        view.inspect_hz = None;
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
                    let time = time.clamp(start, end);
                    if matches!(
                        view.data.phase,
                        Phase::Starting | Phase::Recording | Phase::Pausing
                    ) && let Some(session) = &view.session
                    {
                        view.pending_seek = Some(time);
                        session.pause();
                        view.data.phase = Phase::Pausing;
                        view.watch(window, cx);
                    } else {
                        view.seek_replay(time, cx);
                    }
                }
                cx.notify();
                cx.stop_propagation();
            }))
    }
    pub(super) fn inspection_label(&self) -> Div {
        let Some(time) = self.inspect_time else {
            return div()
                .text_size(px(12.))
                .child("drag to inspect or seek · ←/→ 0.1 s · Shift 1 s");
        };
        let label = if self.spectrum {
            let hz = self.inspect_hz.unwrap_or(1000.);
            let db = self
                .data
                .spectra
                .iter()
                .rev()
                .find(|frame| frame.seconds <= time)
                .and_then(|frame| {
                    let bin = (hz / frame.bin_hz).round() as usize;
                    bin.checked_sub(frame.first_bin)
                        .and_then(|bin| frame.magnitudes.get(bin))
                        .copied()
                });
            format!(
                "{time:.2} s · {hz:.0} Hz · {}",
                db.map_or_else(|| "Not detected".into(), |db| format!("{db:.1} dBFS"))
            )
        } else {
            let hz = self
                .data
                .pitch
                .iter()
                .rev()
                .find(|frame| {
                    frame.seconds <= time
                        && time - frame.seconds <= self.advanced.pitch.gap_ms() as f64 / 1000.
                })
                .and_then(|frame| frame.hz);
            format!(
                "{time:.2} s · {}",
                hz.map_or_else(|| "Not detected".into(), |hz| format!("{hz:.1} Hz"))
            )
        };
        div().text_size(px(12.)).child(label)
    }
}

fn replay_audio(
    audio: &std::sync::Arc<crate::recording::Recording>,
    start: f64,
    end: f64,
) -> Result<std::sync::Arc<crate::recording::Recording>, String> {
    if !start.is_finite() || !end.is_finite() || start < 0. || end <= start {
        return Err("invalid replay window".into());
    }
    let channels = usize::from(audio.channels);
    if channels == 0 || audio.sample_rate == 0 || !audio.samples.len().is_multiple_of(channels) {
        return Err("invalid replay audio format".into());
    }
    let frames = audio.samples.len() / channels;
    let first = ((start * f64::from(audio.sample_rate)).round() as usize).min(frames);
    let last = ((end * f64::from(audio.sample_rate)).round() as usize).min(frames);
    if first >= last {
        return Err("replay window has no audio".into());
    }
    Ok(std::sync::Arc::new(crate::recording::Recording {
        samples: audio.samples[first * channels..last * channels].to_vec(),
        sample_rate: audio.sample_rate,
        channels: audio.channels,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rewind_pages_cover_the_retained_tail_without_negative_positions() {
        assert_eq!(previous_page(12., None), (7., 12.));
        assert_eq!(previous_page(12., Some(12.)), (2., 7.));
        assert_eq!(previous_page(12., Some(7.)), (0., 2.));
        assert_eq!(previous_page(12., Some(2.)), (0., 5.));
        assert_eq!(previous_page(3., None), (0., 3.));
    }

    #[test]
    fn replay_pcm_is_bounded_to_the_selected_window_and_original_is_unchanged() {
        let source = std::sync::Arc::new(crate::recording::Recording {
            samples: (0..24).map(|index| index as f32 / 24.).collect(),
            sample_rate: 2,
            channels: 2,
        });
        let replay = replay_audio(&source, 2., 5.).unwrap();
        assert_eq!(replay.samples, source.samples[8..20]);
        assert_eq!(replay.samples.len(), 12);
        assert_eq!(source.samples.len(), 24);
        assert!(replay_audio(&source, 4., 4.).is_err());
    }
}
