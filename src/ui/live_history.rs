use super::{analysis::HistoryChanged, realtime::Realtime};
use crate::{
    design::theme::{ThemeRole, ThemeScheme},
    history::format_timestamp,
    live_history::SaveAttempt,
    realtime::Phase,
};
use gpui::{Context, Div, FontWeight, KeyDownEvent, Window, div, prelude::*, px, rgba};

impl gpui::EventEmitter<HistoryChanged> for Realtime {}

impl Realtime {
    pub(super) fn needs_save(&self) -> bool {
        !self.read_only && self.data.audio.is_some() && !matches!(self.saved, Some(Ok(_)))
    }
    pub(super) fn finish_and_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving
            || !self.needs_save()
            || matches!(
                self.data.phase,
                Phase::Starting | Phase::Recording | Phase::Pausing
            )
        {
            return;
        }
        let store = match self.store.clone() {
            Some(Ok(store)) => Ok(store),
            Some(Err(_)) => crate::history::HistoryStore::from_environment()
                .map(|store| store.live_store())
                .map_err(|error| error.to_string()),
            None => Err("history is unavailable".into()),
        };
        let store = match store {
            Ok(store) => store,
            Err(error) => {
                self.saved = Some(Err(error));
                cx.notify();
                return;
            }
        };
        let attempt = self.save_attempt.clone().map(Ok).unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| error.to_string())
                .and_then(|time| u64::try_from(time.as_millis()).map_err(|error| error.to_string()))
                .map(SaveAttempt::new)
        });
        let mut attempt = match attempt {
            Ok(attempt) => attempt,
            Err(error) => {
                self.saved = Some(Err(error));
                cx.notify();
                return;
            }
        };
        if let Some(session) = &self.session {
            session.stop();
        }
        self.data.phase = Phase::Finished;
        self.poll_stop();
        self.saving = true;
        self.history_error = None;
        self.store = Some(Ok(store.clone()));
        let data = self.data.clone();
        let work = cx.background_executor().spawn(async move {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                store
                    .save(&data, &mut attempt)
                    .map(|entry| entry.id)
                    .map_err(|error| error.to_string())
            }))
            .unwrap_or_else(|_| Err("realtime history worker stopped unexpectedly".into()));
            (attempt, result)
        });
        self.save_task = Some(cx.spawn_in(window, async move |view, cx| {
            let (attempt, result) = work.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.saving = false;
                view.save_attempt = Some(attempt);
                if result.is_ok() {
                    cx.emit(HistoryChanged);
                    if view.focus[3].is_focused(window) && window.is_window_active() {
                        view.focus[2].focus(window);
                    }
                }
                view.saved = Some(result);
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn save_notice(&self, scheme: &ThemeScheme) -> Div {
        let mut body = div().text_size(px(12.));
        if self.saving {
            return body.child("saving session…");
        }
        if let Some(error) = &self.history_error {
            body = body.child(
                div()
                    .text_color(rgba(scheme.color(ThemeRole::Error).to_rgba()))
                    .child(error.clone()),
            );
        }
        match &self.saved {
            Some(Ok(_)) => body.child(if self.read_only {
                "saved session · read-only"
            } else {
                "saved to history"
            }),
            Some(Err(error)) => body.child(
                div()
                    .text_color(rgba(scheme.color(ThemeRole::Error).to_rgba()))
                    .child(format!(
                        "could not save: {error}. keep this session open and retry Finish & save"
                    )),
            ),
            None if self.data.audio.is_some() => {
                body.child("session is in memory; use Finish & save before closing")
            }
            None => body,
        }
    }

    pub(super) fn open_live_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.history_loading {
            return;
        }
        if matches!(
            self.data.phase,
            Phase::Starting | Phase::Recording | Phase::Pausing
        ) && self.session.is_some()
        {
            self.pause(cx);
            self.data.phase = Phase::Pausing;
            self.watch(window, cx);
            self.history_error =
                Some("pause, then finish and save this session before opening history".into());
            cx.notify();
            return;
        }
        if self.needs_save() {
            self.history_error = Some("finish and save this session before opening history".into());
            cx.notify();
            return;
        }
        let Some(Ok(store)) = self.store.clone() else {
            self.history_error = Some("history is unavailable".into());
            cx.notify();
            return;
        };
        self.panel.update(cx, |panel, _| panel.stop_playback());
        self.history_open = true;
        self.history_loading = true;
        self.history_error = None;
        self.history_generation += 1;
        let generation = self.history_generation;
        let work = cx
            .background_executor()
            .spawn(async move { store.list().map_err(|error| error.to_string()) });
        self.history_task = Some(cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.history_generation != generation {
                    return;
                }
                view.history_loading = false;
                match result {
                    Ok(listing) => {
                        view.history_entries = listing.entries.into_iter().take(100).collect();
                        view.history_focus = (0..=view.history_entries.len())
                            .map(|_| cx.focus_handle())
                            .collect();
                        if !listing.warnings.is_empty() {
                            view.history_error = Some(listing.warnings.join("; "));
                        }
                        view.history_focus[0].focus(window);
                    }
                    Err(error) => view.history_error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn open_saved_live(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.history_loading || self.needs_save() {
            return;
        }
        let Some(Ok(store)) = self.store.clone() else {
            return;
        };
        self.history_loading = true;
        self.history_error = None;
        self.history_generation += 1;
        let generation = self.history_generation;
        let id = id.to_owned();
        let work = cx
            .background_executor()
            .spawn(async move { store.load(&id).map_err(|error| error.to_string()) });
        self.history_task = Some(cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.history_generation != generation {
                    return;
                }
                view.history_loading = false;
                match result {
                    Ok(saved) => {
                        if let Some(session) = view.session.take() {
                            session.stop();
                        }
                        view.poll_stop();
                        view.panel.update(cx, |panel, _| {
                            panel.stop_playback();
                            panel.player_expanded = false;
                            panel.player = saved.data.audio.as_ref().and_then(|audio| {
                                crate::playback::Playback::new(audio.clone()).ok()
                            });
                        });
                        view.data = saved.data;
                        view.history_open = false;
                        view.read_only = true;
                        view.saved = Some(Ok(saved.entry.id));
                        view.save_attempt = None;
                        view.replay_end = None;
                        view.replay_start = 0.;
                        view.inspect_time = None;
                        view.inspect_hz = None;
                        view.history_error = saved.audio_error;
                        view.focus[4].focus(window);
                    }
                    Err(error) => view.history_error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn back_from_live_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.history_generation += 1;
        self.history_task = None;
        self.history_loading = false;
        self.history_open = false;
        self.focus[4].focus(window);
        cx.notify();
    }

    pub(super) fn live_history_content(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let color = rgba(scheme.color(ThemeRole::Primary).to_rgba());
        let mut body = div()
            .id("live-history")
            .size_full()
            .overflow_y_scroll()
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .id("live-history-back")
                    .track_focus(self.history_focus.first().unwrap_or(&self.focus[4]))
                    .cursor_pointer()
                    .p(px(12.))
                    .text_color(color)
                    .child("← Realtime Pitch")
                    .on_click(cx.listener(|view, event, window, cx| {
                        if matches!(event, gpui::ClickEvent::Mouse(_)) {
                            view.back_from_live_history(window, cx);
                        }
                    }))
                    .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" | "escape" if !event.is_held => {
                                view.back_from_live_history(window, cx)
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
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child("Realtime session history"),
            );
        if self.history_loading {
            body = body.child("opening saved session…");
        }
        if let Some(error) = &self.history_error {
            body = body.child(error.clone());
        }
        if self.history_entries.is_empty() && !self.history_loading {
            body = body.child("saved realtime sessions will appear here");
        }
        for (index, entry) in self.history_entries.iter().enumerate() {
            let click_id = entry.id.clone();
            let key_id = click_id.clone();
            body = body.child(
                div()
                    .id(("live-history-row", index))
                    .debug_selector(move || format!("live-history-row-{index}"))
                    .track_focus(&self.history_focus[index + 1])
                    .cursor_pointer()
                    .p(px(16.))
                    .rounded(px(16.))
                    .bg(rgba(scheme.color(ThemeRole::SurfaceContainerLow).to_rgba()))
                    .when(self.history_focus[index + 1].is_focused(window), |view| {
                        view.border_2().border_color(color)
                    })
                    .child(format_timestamp(entry.timestamp_ms))
                    .child(format!(
                        "{:.1} s · {}",
                        entry.duration_seconds,
                        entry
                            .mean_hz
                            .map_or_else(|| "Not detected".into(), |hz| format!("{hz:.1} Hz"))
                    ))
                    .on_click(cx.listener(move |view, event, window, cx| {
                        if matches!(event, gpui::ClickEvent::Mouse(_)) {
                            view.open_saved_live(&click_id, window, cx);
                        }
                    }))
                    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" if !event.is_held => {
                                view.open_saved_live(&key_id, window, cx)
                            }
                            "escape" => view.back_from_live_history(window, cx),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::PermissionsExt, sync::Arc};

    #[gpui::test]
    fn save_reopen_and_rewind_retained_session_never_open_audio_devices(
        cx: &mut gpui::TestAppContext,
    ) {
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let store = crate::live_history::LiveStore::new(directory.path().join("realtime"));
        let audio = Arc::new(crate::recording::Recording {
            samples: vec![0.25; 100],
            sample_rate: 100,
            channels: 1,
        });
        let pitch = vec![crate::core::LivePitch {
            seconds: 0.1,
            hz: Some(200.),
            confidence: 0.95,
        }];
        let (view, cx) = cx.add_window_view(|_, cx| Realtime::new(cx));
        cx.simulate_resize(gpui::size(px(700.), px(1000.)));
        view.update_in(cx, |view, window, cx| {
            view.store = Some(Ok(store.clone()));
            view.data = crate::realtime::Snapshot {
                phase: Phase::Paused,
                elapsed: 1.,
                audio: Some(audio.clone()),
                pitch: pitch.clone(),
                ..Default::default()
            };
            view.finish_and_save(window, cx);
            assert!(view.saving);
            assert!(Arc::ptr_eq(view.data.audio.as_ref().unwrap(), &audio));
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            assert!(matches!(view.saved, Some(Ok(_))));
            assert!(!view.saving);
            view.open_live_history(window, cx);
        });
        cx.run_until_parked();
        let row = cx.debug_bounds("live-history-row-0").unwrap();
        cx.simulate_click(row.center(), Default::default());
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert!(view.read_only);
            assert!(!view.history_open);
            assert!(view.session.is_none());
            assert_eq!(view.data.pitch, pitch);
            view.rewind(cx);
            assert_eq!(view.replay_end, Some(1.));
            assert_eq!(view.inspect_time, Some(0.));
            let status = view.panel.read(cx).player.as_ref().unwrap().status();
            assert!(!status.playing && !status.opening);
            assert_eq!(status.position_seconds, 0.);
        });
        assert_eq!(store.list().unwrap().entries.len(), 1);
    }

    #[gpui::test]
    fn failed_save_keeps_pcm_and_retry_publishes_only_one_session(cx: &mut gpui::TestAppContext) {
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let path = directory.path().join("blocked");
        std::fs::write(&path, b"retained").unwrap();
        let store = crate::live_history::LiveStore::new(path.clone());
        let audio = Arc::new(crate::recording::Recording {
            samples: vec![0.; 100],
            sample_rate: 100,
            channels: 1,
        });
        let (view, cx) = cx.add_window_view(|_, cx| Realtime::new(cx));
        view.update_in(cx, |view, window, cx| {
            view.store = Some(Ok(store.clone()));
            view.data.phase = Phase::Paused;
            view.data.elapsed = 1.;
            view.data.audio = Some(audio.clone());
            view.finish_and_save(window, cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(matches!(view.saved, Some(Err(_))));
            assert!(view.needs_save());
            assert!(Arc::ptr_eq(view.data.audio.as_ref().unwrap(), &audio));
        });
        std::fs::rename(&path, directory.path().join("original")).unwrap();
        view.update_in(cx, |view, window, cx| view.finish_and_save(window, cx));
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(matches!(view.saved, Some(Ok(_))));
            assert!(!view.needs_save());
        });
        assert_eq!(store.list().unwrap().entries.len(), 1);
        assert_eq!(
            std::fs::read(directory.path().join("original")).unwrap(),
            b"retained"
        );
    }
}
