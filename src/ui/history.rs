use super::analysis::Analysis;
use crate::{
    assets::Icon,
    design::{
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
    },
    history::{HistoryEntry, HistoryStore, format_timestamp},
    navigation::appearance_mode,
};
use gpui::{
    Context, Entity, FocusHandle, FontWeight, KeyDownEvent, Render, Task, Window, div, prelude::*,
    px, rgba, svg,
};

pub(super) struct History {
    pub(super) live_entries: Vec<crate::live_history::LiveEntry>,
    pub(super) trend_selected: Option<(crate::dashboard::Metric, String)>,
    pub(super) trend_bounds: gpui::Bounds<gpui::Pixels>,
    pub(super) trend_focus: FocusHandle,
    pub(super) action_focus: Vec<[FocusHandle; 2]>,
    pub(super) confirm_focus: [FocusHandle; 2],
    pub(super) pending_delete: Option<HistoryEntry>,
    pub(super) mutation_busy: bool,
    pub(super) mutation_task: Option<Task<()>>,
    pub(super) opened_days: Vec<crate::calendar::LocalDate>,
    pub(super) activity_month: Option<crate::calendar::LocalDate>,
    pub(super) activity_day: Option<crate::calendar::LocalDate>,
    pub(super) activity_focus: [FocusHandle; 35],
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) page: super::dashboard::Page,
    pub(super) range: crate::dashboard::Range,
    pub(super) dashboard_focus: [FocusHandle; 10],
    pub store: Option<Result<HistoryStore, String>>,
    pub palette: Palette,
    pub advanced: crate::advanced::AdvancedSettings,
    pub(super) entries: Vec<HistoryEntry>,
    pub(super) focus: Vec<FocusHandle>,
    loaded: bool,
    pub(super) loading: bool,
    pub(super) error: Option<String>,
    pub(super) warnings: Vec<String>,
    pub(super) detail: Option<Entity<Analysis>>,
    generation: u64,
    task: Option<Task<()>>,
}

impl History {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            live_entries: Vec::new(),
            trend_selected: None,
            trend_bounds: Default::default(),
            trend_focus: cx.focus_handle(),
            action_focus: Vec::new(),
            confirm_focus: std::array::from_fn(|_| cx.focus_handle()),
            pending_delete: None,
            mutation_busy: false,
            mutation_task: None,
            opened_days: Vec::new(),
            activity_month: None,
            activity_day: None,
            activity_focus: std::array::from_fn(|_| cx.focus_handle()),
            page: super::dashboard::Page::Overview,
            range: Default::default(),
            dashboard_focus: std::array::from_fn(|_| cx.focus_handle()),
            scroll: gpui::ScrollHandle::new(),
            store: None,
            palette: Palette::default(),
            advanced: Default::default(),
            entries: Vec::new(),
            focus: vec![cx.focus_handle()],
            loaded: false,
            loading: false,
            error: None,
            warnings: Vec::new(),
            detail: None,
            generation: 0,
            task: None,
        }
    }
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.loaded = false;
        cx.notify();
    }
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if !self.mutation_busy {
            self.pending_delete = None;
        }
        if let Some(detail) = &self.detail {
            detail.update(cx, |view, cx| view.cancel(cx));
        }
    }
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.loaded = true;
        let Some(store) = self.store.clone() else {
            return;
        };
        let store = match store {
            Ok(store) => store,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        self.generation += 1;
        let generation = self.generation;
        self.loading = true;
        let work = cx.background_executor().spawn(async move {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(std::io::Error::other)
                .and_then(|time| u64::try_from(time.as_millis()).map_err(std::io::Error::other));
            let visit = now.and_then(|now| store.record_opened_day(now));
            let mut opened = match store.opened_days() {
                Ok(opened) => opened,
                Err(error) => crate::history::OpenedDays {
                    days: Vec::new(),
                    warnings: vec![error.to_string()],
                },
            };
            if let Err(error) = visit {
                opened
                    .warnings
                    .push(format!("Could not record activity: {error}"));
            }
            (
                store.list().map_err(|e| e.to_string()),
                opened,
                store.live_store().list().map_err(|error| error.to_string()),
            )
        });
        self.task = Some(cx.spawn_in(window, async move |view, cx| {
            let (result, opened, live) = work.await;
            let _ = view.update_in(cx, |view, _, cx| {
                if view.generation != generation {
                    return;
                }
                view.loading = false;
                view.opened_days = opened.days;
                view.warnings = opened.warnings;
                match live {
                    Ok(listing) => {
                        view.live_entries = listing.entries;
                        view.warnings.extend(listing.warnings);
                    }
                    Err(error) => {
                        view.live_entries.clear();
                        view.warnings.push(format!("realtime history: {error}"));
                    }
                }
                match result {
                    Ok(listing) => {
                        view.replace_entries(listing.entries, cx);
                        view.warnings.extend(listing.warnings);
                        view.error = None;
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        }));
    }
    pub(super) fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.mutation_busy || self.pending_delete.is_some() {
            return;
        }
        let Some(Ok(store)) = self.store.clone() else {
            return;
        };
        let Some(entry) = self.entries.get(index).cloned() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        self.loading = true;
        self.error = None;
        let work = cx.background_executor().spawn(async move {
            let saved = store.load(&entry.id).map_err(|e| e.to_string())?;
            let comparison = store
                .list()
                .map(|listing| {
                    super::result_comparison::previous_entry(
                        &listing.entries,
                        &saved.entry.profile,
                        saved.entry.timestamp_ms,
                    )
                })
                .map_err(|e| e.to_string());
            Ok::<_, String>((saved, comparison))
        });
        self.task = Some(cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.generation != generation {
                    return;
                }
                view.loading = false;
                match result {
                    Ok((saved, comparison)) => {
                        view.detail = Some(cx.new(|cx| {
                            let mut analysis = Analysis::new(cx);
                            analysis.read_only = true;
                            analysis.comparison_loaded = true;
                            match comparison {
                                Ok(previous) => analysis.previous = previous,
                                Err(error) => analysis.comparison_error = Some(error),
                            }
                            analysis.palette = view.palette;
                            analysis.advanced = view.advanced;
                            analysis.state =
                                Some(crate::session::SessionState::Complete(saved.result));
                            analysis.player = saved
                                .audio
                                .and_then(|audio| crate::playback::Playback::new(audio).ok());
                            analysis.audio_warning = saved.audio_error;
                            analysis
                        }));
                        view.focus[0].focus(window);
                    }
                    Err(error) => view.error = Some(format!("Unable to open record: {error}")),
                }
                cx.notify();
            });
        }));
    }
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop(cx);
        self.detail = None;
        self.generation += 1;
        self.loading = false;
        if self.page == super::dashboard::Page::Activity {
            self.activity_focus[0].focus(window);
        } else {
            self.dashboard_focus[9].focus(window);
        }
        cx.notify();
    }

    fn reveal_focus(&self, window: &Window, cx: &mut Context<Self>) {
        if self.detail.is_none()
            && let Some(index) = self.focus.iter().position(|focus| focus.is_focused(window))
        {
            let before = 3
                + usize::from(self.loading)
                + usize::from(self.error.is_some())
                + usize::from(!self.warnings.is_empty());
            self.scroll
                .scroll_to_item(if index == 0 { 0 } else { before + index - 1 });
        }
        cx.notify();
    }
}

impl Render for History {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = ThemeScheme::new(self.palette, appearance_mode(window.appearance()));
        let color = |role| rgba(scheme.color(role).to_rgba());
        if self.pending_delete.is_some() {
            return self
                .delete_confirmation(&scheme, window, cx)
                .into_any_element();
        }
        if let Some(detail) = &self.detail {
            detail.update(cx, |detail, _| {
                detail.palette = self.palette;
                detail.advanced = self.advanced;
            });
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("history-back")
                        .track_focus(&self.focus[0])
                        .flex_none()
                        .p(px(12.))
                        .cursor_pointer()
                        .text_color(color(ThemeRole::Primary))
                        .child(match self.page {
                            super::dashboard::Page::Activity => "← Activity",
                            super::dashboard::Page::Metric(metric) => metric.title(),
                            _ => "← Voice analysis history",
                        })
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.focus[0].focus(window);
                            view.back(window, cx);
                        }))
                        .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "enter" | "space" | "escape" if !event.is_held => {
                                    view.back(window, cx)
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
                            view.reveal_focus(window, cx);
                            cx.stop_propagation();
                        })),
                )
                .child(div().flex_1().min_h(px(0.)).child(detail.clone()))
                .into_any_element();
        }
        if !self.loaded && !self.loading {
            self.load(window, cx);
        }
        if self.page != super::dashboard::Page::History {
            return self
                .dashboard_content(&scheme, window, cx)
                .into_any_element();
        }
        let mut body = div()
            .id("history-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(20.))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child("Voice analysis history"),
            )
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(self.dashboard_control(
                        div().child("← Dashboard"),
                        9,
                        super::dashboard::Page::Overview,
                        window,
                        cx,
                    )),
            )
            .child(
                div()
                    .id("history-refresh")
                    .track_focus(&self.focus[0])
                    .cursor_pointer()
                    .text_color(color(ThemeRole::Primary))
                    .child("Refresh")
                    .on_click(cx.listener(|view, _, _, cx| view.refresh(cx)))
                    .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" if !event.is_held => view.refresh(cx),
                            "tab" => {
                                if event.keystroke.modifiers.shift {
                                    window.focus_prev();
                                } else {
                                    window.focus_next();
                                }
                            }
                            _ => return,
                        }
                        view.reveal_focus(window, cx);
                        cx.stop_propagation();
                    })),
            );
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
            body = body.child(div().text_color(color(ThemeRole::Error)).child(format!(
                "Some saved records could not be read: {}",
                self.warnings.join("; ")
            )));
        }
        if self.entries.is_empty() && !self.loading {
            body = body.child("No data yet");
        }
        for (index, entry) in self.entries.iter().enumerate() {
            body = body.child(
                div()
                    .id(("history-entry", index))
                    .track_focus(&self.focus[index + 1])
                    .cursor_pointer()
                    .flex_none()
                    .rounded(px(16.))
                    .bg(color(ThemeRole::SurfaceContainerLow))
                    .px(px(14.))
                    .py(px(13.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .when(self.focus[index + 1].is_focused(window), |view| {
                        view.border_2().border_color(color(ThemeRole::Primary))
                    })
                    .child(
                        div()
                            .size(px(42.))
                            .rounded(px(12.))
                            .bg(color(ThemeRole::PrimaryContainer))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(Icon::ModelAnalysis.path())
                                    .size(px(22.))
                                    .text_color(color(ThemeRole::OnPrimaryContainer)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(format_timestamp(entry.timestamp_ms))
                            .when(entry.pinned, |view| {
                                view.child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(color(ThemeRole::Primary))
                                        .child("Pinned"),
                                )
                            })
                            .child(format!(
                                "{}:{:02}",
                                entry.duration_seconds.round() as u64 / 60,
                                entry.duration_seconds.round() as u64 % 60
                            )),
                    )
                    .child(
                        div()
                            .flex_none()
                            .child(
                                div()
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("{:.1}", entry.score)),
                            )
                            .child(if entry.profile == "masculinization" {
                                "Masculinity"
                            } else {
                                "Femininity"
                            }),
                    )
                    .child(self.history_actions(entry, &scheme, window, cx))
                    .on_click(cx.listener(move |view, event, window, cx| {
                        if matches!(event, gpui::ClickEvent::Mouse(_)) {
                            view.open(index, window, cx);
                        }
                    }))
                    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" if !event.is_held => view.open(index, window, cx),
                            "tab" => {
                                if event.keystroke.modifiers.shift {
                                    window.focus_prev();
                                } else {
                                    window.focus_next();
                                }
                            }
                            _ => return,
                        }
                        view.reveal_focus(window, cx);
                        cx.stop_propagation();
                    })),
            );
        }
        body.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[gpui::test]
    fn row_actions_pin_without_opening_and_delete_only_after_matching_confirmation(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::super::dashboard::Page;
        let directory = tempfile::Builder::new()
            .prefix("pitchee-history-actions-ui-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let store = HistoryStore::new(directory.path().join("history"));
        let result = crate::result::AnalysisResult::parse(include_str!(
            "../../tests/fixtures/native-feminization.json"
        ))
        .unwrap();
        let audio = crate::recording::Recording {
            samples: vec![0.; 100],
            sample_rate: 100,
            channels: 1,
        };
        let old = store.append(&result, &audio, 1000).unwrap().id;
        let new = store.append(&result, &audio, 2000).unwrap().id;
        let (view, cx) = cx.add_window_view(|_, cx| History::new(cx));
        cx.simulate_resize(gpui::size(gpui::px(640.), gpui::px(900.)));
        view.update(cx, |view, cx| {
            view.store = Some(Ok(store.clone()));
            view.page = Page::History;
            view.refresh(cx);
        });
        cx.run_until_parked();
        let pin = cx.debug_bounds("record-action-1-0").unwrap();
        cx.simulate_click(pin.center(), Default::default());
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(view.detail.is_none());
            assert_eq!(view.entries[0].id, old);
            assert!(view.entries[0].pinned);
        });
        let delete = cx.debug_bounds("record-action-1-1").unwrap();
        cx.simulate_click(delete.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(store.list().unwrap().entries.len(), 2);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(view.pending_delete.is_none()));
        let delete = cx.debug_bounds("record-action-1-1").unwrap();
        cx.simulate_click(delete.center(), Default::default());
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.confirm_delete(&old, window, cx);
            assert!(!view.mutation_busy);
            assert_eq!(view.pending_delete.as_ref().unwrap().id, new);
        });
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        let entries = store.list().unwrap().entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, old);
        view.update(cx, |view, _| {
            assert!(view.pending_delete.is_none());
            assert!(view.detail.is_none());
            assert_eq!(view.entries.len(), 1);
        });
    }

    #[gpui::test]
    fn activity_preserves_selection_across_months_and_saved_record_navigation(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::super::{activity::Action, dashboard::Page};
        use crate::calendar::{local_date, range_start, shift_month};
        let directory = tempfile::Builder::new()
            .prefix("pitchee-activity-ui-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let store = HistoryStore::new(directory.path().join("history"));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let timestamp = range_start(now, 90).unwrap() as u64 + 1000;
        let old_day = local_date(timestamp).unwrap();
        let result = crate::result::AnalysisResult::parse(include_str!(
            "../../tests/fixtures/native-feminization.json"
        ))
        .unwrap();
        store
            .append(
                &result,
                &crate::recording::Recording {
                    samples: vec![0.; 100],
                    sample_rate: 100,
                    channels: 1,
                },
                timestamp,
            )
            .unwrap();
        let (view, cx) = cx.add_window_view(|_, cx| History::new(cx));
        view.update(cx, |view, cx| {
            view.store = Some(Ok(store));
            view.refresh(cx);
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            assert!(!view.opened_days.is_empty());
            view.route_dashboard(Page::Activity, window, cx);
            let selected = view.activity_day;
            let month = view.activity_month.unwrap();
            view.activity_action(Action::Month(-1), window, cx);
            assert_eq!(view.activity_month, Some(shift_month(month, -1).unwrap()));
            assert_eq!(view.activity_day, selected);
            view.activity_action(Action::Month(1), window, cx);
            view.activity_action(Action::Month(1), window, cx);
            assert_eq!(view.activity_month, Some(month));
            view.activity_action(Action::Day(shift_month(month, 1).unwrap()), window, cx);
            assert_eq!(view.activity_day, selected);
            view.activity_month = Some(old_day.month_start());
            view.activity_action(Action::Day(old_day), window, cx);
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| view.open(0, window, cx));
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            let detail = view.detail.as_ref().unwrap().read(cx);
            assert!(detail.read_only);
            assert!(!detail.player.as_ref().unwrap().status().opened);
            view.back(window, cx);
            assert_eq!(view.page, Page::Activity);
            assert_eq!(view.activity_day, Some(old_day));
            assert_eq!(view.activity_month, Some(old_day.month_start()));
        });
    }

    #[gpui::test]
    fn saved_record_opens_read_only_with_audio_but_without_device_access(
        cx: &mut gpui::TestAppContext,
    ) {
        let directory = tempfile::Builder::new()
            .prefix("pitchee-history-ui-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let store = HistoryStore::new(directory.path().join("history"));
        let result = crate::result::AnalysisResult::parse(include_str!(
            "../../tests/fixtures/native-feminization.json"
        ))
        .unwrap();
        let audio = crate::recording::Recording {
            samples: vec![0.; 100],
            sample_rate: 100,
            channels: 1,
        };
        store.append(&result, &audio, 1000).unwrap();
        let (view, cx) = cx.add_window_view(|_, cx| History::new(cx));
        view.update(cx, |view, cx| {
            view.store = Some(Ok(store));
            view.range = crate::dashboard::Range::All;
            view.refresh(cx);
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            assert_eq!(view.entries[0].variation_hz, Some(10.));
            view.route_dashboard(
                super::super::dashboard::Page::Metric(crate::dashboard::Metric::Pitch),
                window,
                cx,
            );
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            assert_eq!(view.entries.len(), 1);
            view.open(0, window, cx);
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            let detail = view.detail.as_ref().unwrap().read(cx);
            assert!(detail.read_only);
            assert!(detail.player.is_some());
            assert!(!detail.player.as_ref().unwrap().status().opened);
            view.back(window, cx);
            assert!(view.detail.is_none());
            assert_eq!(
                view.page,
                super::super::dashboard::Page::Metric(crate::dashboard::Metric::Pitch)
            );
        });
    }
}
