use super::analysis::Analysis;
use crate::{
    assets::Icon,
    design::{
        colors::*,
        theme::{ThemeMode, ThemeScheme},
    },
    navigation::appearance_mode,
};
use gpui::{
    Context, Div, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Window, canvas, div,
    fill, point, prelude::*, px, rgba, size, svg,
};
use std::time::Duration;

impl Analysis {
    pub(super) fn stop_playback(&mut self) {
        self.chart_drag = None;
        if let Some(player) = &mut self.player {
            player.release_output();
        }
        self.seeking = None;
        self.player_poll = None;
    }

    fn toggle_playback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(player) = &mut self.player else {
            return;
        };
        self.player_expanded = true;
        if player.status().playing {
            player.pause();
        } else {
            self.chart_time = None;
            let _ = player.play();
        }
        self.poll_playback(window, cx);
        cx.notify();
    }

    fn poll_playback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.player_poll = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let done = view
                    .update_in(cx, |view, _, cx| {
                        cx.notify();
                        view.player.as_ref().is_none_or(|player| {
                            let status = player.status();
                            !status.playing && !status.opening
                        })
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        }));
    }

    fn scrub(&mut self, x: gpui::Pixels, cx: &mut Context<Self>) {
        self.chart_time = None;
        let Some(player) = &self.player else {
            return;
        };
        let width = f32::from(self.seek_bounds.size.width);
        if width > 0. {
            let fraction = (f32::from(x - self.seek_bounds.left()) / width).clamp(0., 1.);
            player.seek_seconds(f64::from(fraction) * player.status().duration_seconds);
            cx.notify();
        }
    }

    pub(super) fn finish_scrub(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.seeking.take() == Some(true)
            && let Some(player) = &mut self.player
        {
            self.chart_time = None;
            let _ = player.play();
            self.poll_playback(window, cx);
        }
        cx.notify();
    }

    pub(super) fn player_content(
        &self,
        _scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(player) = &self.player else {
            return div();
        };
        let status = player.status();
        let dark = appearance_mode(window.appearance()) == ThemeMode::Dark;
        let background = rgba(
            if dark {
                PLAYER_BACKGROUND_DARK
            } else {
                PLAYER_BACKGROUND_LIGHT
            }
            .to_rgba(),
        );
        let content = rgba(
            if dark {
                PLAYER_CONTENT_DARK
            } else {
                PLAYER_CONTENT_LIGHT
            }
            .to_rgba(),
        );
        let accent = rgba(if dark { PLAYER_ACCENT_DARK } else { INFO }.to_rgba());
        let icon = if status.playing {
            Icon::Pause
        } else {
            Icon::Play
        };
        let play = div()
            .id("audio-play")
            .track_focus(&self.player_focus[0])
            .size(px(if self.player_expanded { 44. } else { 52. }))
            .flex_none()
            .rounded(px(if self.player_expanded {
                22.
            } else {
                f32::from(crate::design::layout::PLAYER_COLLAPSED_RADIUS_DP)
            }))
            .bg(accent)
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .when(self.player_focus[0].is_focused(window), |view| {
                view.border_2().border_color(content)
            })
            .child(
                svg()
                    .path(icon.path())
                    .size(px(24.))
                    .text_color(rgba(MASCULINE_CONTENT.to_rgba())),
            )
            .on_click(cx.listener(|view, event, window, cx| {
                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                    view.player_focus[0].focus(window);
                    view.toggle_playback(window, cx);
                }
            }))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" | "space" if !event.is_held => view.toggle_playback(window, cx),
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
            }));
        let mut body = div().w_full().flex_none().text_color(content);
        if !self.player_expanded {
            body = body.child(play);
        } else {
            let fraction = (status.position_seconds / status.duration_seconds).clamp(0., 1.) as f32;
            let weak = cx.entity().downgrade();
            let seek = div()
                .id("audio-seek")
                .track_focus(&self.player_focus[1])
                .flex_1()
                .min_w(px(20.))
                .h(px(44.))
                .cursor_pointer()
                .when(self.player_focus[1].is_focused(window), |view| {
                    view.border_2().border_color(accent)
                })
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            let _ = weak.update(cx, |view, _| view.seek_bounds = bounds);
                            bounds
                        },
                        move |_, bounds, window, _| {
                            let origin = point(bounds.left(), bounds.center().y - px(2.));
                            window.paint_quad(fill(
                                gpui::Bounds::new(origin, size(bounds.size.width, px(4.))),
                                super::source_card::with_alpha(content, 0.18),
                            ));
                            window.paint_quad(fill(
                                gpui::Bounds::new(
                                    origin,
                                    size(bounds.size.width * fraction, px(4.)),
                                ),
                                accent,
                            ));
                            window.paint_quad(fill(
                                gpui::Bounds::new(
                                    point(
                                        bounds.left() + bounds.size.width * fraction - px(2.),
                                        bounds.center().y - px(12.),
                                    ),
                                    size(px(4.), px(24.)),
                                ),
                                accent,
                            ));
                        },
                    )
                    .size_full(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, event: &MouseDownEvent, window, cx| {
                        view.player_focus[1].focus(window);
                        if let Some(player) = &view.player {
                            view.seeking = Some(player.status().playing);
                            player.pause();
                        }
                        view.scrub(event.position.x, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, _, cx| {
                    if view.seeking.is_some() {
                        view.scrub(event.position.x, cx);
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|view, event: &gpui::MouseUpEvent, window, cx| {
                        if view.seeking.is_some() {
                            view.scrub(event.position.x, cx);
                        }
                        view.finish_scrub(window, cx);
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|view, event: &gpui::MouseUpEvent, window, cx| {
                        if view.seeking.is_some() {
                            view.scrub(event.position.x, cx);
                        }
                        view.finish_scrub(window, cx);
                    }),
                )
                .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                    let Some(player) = &view.player else {
                        return;
                    };
                    let status = player.status();
                    match event.keystroke.key.as_str() {
                        "left" => player.seek_seconds(status.position_seconds - 5.),
                        "right" => player.seek_seconds(status.position_seconds + 5.),
                        "home" => player.seek_seconds(0.),
                        "end" => player.seek_seconds(status.duration_seconds),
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
                }));
            body = body
                .rounded(px(24.))
                .bg(background)
                .p(px(16.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(play)
                        .child(seek),
                )
                .child(format!(
                    "{} / {}",
                    clock(status.position_seconds),
                    clock(status.duration_seconds)
                ));
        }
        if let Some(error) = status.error {
            body = body.child(
                div()
                    .mt(px(8.))
                    .child(format!("Could not initialize audio playback: {error}")),
            );
        }
        if matches!(self.state, Some(crate::session::SessionState::Error(_))) {
            body = body.child(
                div()
                    .id("retry-analysis")
                    .track_focus(&self.player_focus[2])
                    .cursor_pointer()
                    .mt(px(12.))
                    .p(px(12.))
                    .rounded(px(12.))
                    .bg(background)
                    .child("Retry analysis")
                    .on_click(cx.listener(|view, event, window, cx| {
                        if matches!(event, gpui::ClickEvent::Mouse(_)) {
                            view.retry_analysis(window, cx);
                        }
                    }))
                    .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" if !event.is_held => view.retry_analysis(window, cx),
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
            );
        }
        body
    }
}

fn clock(seconds: f64) -> String {
    format!("{:02}:{:02}", seconds as u64 / 60, seconds as u64 % 60)
}
