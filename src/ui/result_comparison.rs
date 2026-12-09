use super::analysis::Analysis;
use crate::design::theme::{ThemeRole, ThemeScheme};
use crate::{history::HistoryEntry, session::SessionState};
use gpui::{Context, Div, KeyDownEvent, Window, div, prelude::*, px, rgba};

pub(super) fn previous_entry(
    entries: &[HistoryEntry],
    profile: &str,
    before: u64,
) -> Option<HistoryEntry> {
    entries
        .iter()
        .filter(|entry| entry.profile == profile && entry.timestamp_ms < before)
        .max_by(|a, b| {
            a.timestamp_ms
                .cmp(&b.timestamp_ms)
                .then_with(|| a.id.cmp(&b.id))
        })
        .cloned()
}

pub(super) fn delta_text(previous: Option<f64>, current: Option<f64>, hz: bool) -> String {
    let Some(delta) = previous
        .zip(current)
        .map(|(previous, current)| current - previous)
        .filter(|delta| delta.is_finite())
    else {
        return "vs. last —".into();
    };
    let (arrow, delta) = if delta > 0.05 {
        ("↑", delta)
    } else if delta < -0.05 {
        ("↓", -delta)
    } else {
        ("→", 0.)
    };
    if hz {
        format!("vs. last {arrow} {delta:.0} Hz")
    } else {
        format!("vs. last {arrow} {delta:.1}")
    }
}

impl Analysis {
    pub(super) fn comparison_control(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(previous) = &self.previous else {
            return div();
        };
        let color = rgba(scheme.color(ThemeRole::Primary).to_rgba());
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .id("compare-result")
                    .debug_selector(|| "compare-result".to_owned())
                    .track_focus(&self.comparison_focus)
                    .cursor_pointer()
                    .p(px(12.))
                    .rounded(px(12.))
                    .text_color(color)
                    .when(self.comparison_focus.is_focused(window), |view| {
                        view.border_2().border_color(color)
                    })
                    .child(if self.compare_previous {
                        "My metrics"
                    } else {
                        "Compare with last"
                    })
                    .on_click(cx.listener(|view, event, window, cx| {
                        if matches!(event, gpui::ClickEvent::Mouse(_)) {
                            view.comparison_focus.focus(window);
                            view.compare_previous = !view.compare_previous;
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }))
                    .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "enter" | "space" if !event.is_held => {
                                view.compare_previous = !view.compare_previous
                            }
                            "escape" => view.compare_previous = false,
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
                    })),
            )
            .when(self.compare_previous, |view| {
                view.child(format!(
                    "Previous assessment · {}",
                    crate::history::format_timestamp(previous.timestamp_ms)
                ))
            })
    }

    pub(super) fn load_comparison(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.comparison_loaded || self.read_only {
            return;
        }
        let Some(SessionState::Complete(result)) = &self.state else {
            return;
        };
        let Some(Ok(store)) = self.history.clone() else {
            return;
        };
        let Some(before) = self
            .session
            .as_ref()
            .and_then(|session| session.timestamp_ms())
        else {
            return;
        };
        let profile = result.score_profile.clone();
        self.comparison_loaded = true;
        let work = cx.background_executor().spawn(async move {
            store
                .list()
                .map(|listing| previous_entry(&listing.entries, &profile, before))
                .map_err(|error| error.to_string())
        });
        self.comparison_task = Some(cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            let _ = view.update(cx, |view, cx| {
                match result {
                    Ok(previous) => view.previous = previous,
                    Err(error) => view.comparison_error = Some(error),
                }
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn completed_result_loads_prior_metrics_from_isolated_store(cx: &mut gpui::TestAppContext) {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let store = crate::history::HistoryStore::new(directory.path().join("history"));
        let session = crate::session::tests::completed_fixture();
        let SessionState::Complete(result) = session.state() else {
            panic!()
        };
        let prior = store
            .append(&result, &session.audio().unwrap(), 1000)
            .unwrap();
        store
            .append(&result, &session.audio().unwrap(), 1234)
            .unwrap();
        let (view, cx) = cx.add_window_view(|_, cx| Analysis::new(cx));
        view.update_in(cx, |view, window, cx| {
            view.state = Some(session.state());
            view.session = Some(session);
            view.history = Some(Ok(store));
            view.load_comparison(window, cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert_eq!(view.previous.as_ref().unwrap().id, prior.id);
            assert!(view.comparison_error.is_none());
            assert_eq!(view.session.as_ref().unwrap().timestamp_ms(), Some(1234));
        });
        view.update_in(cx, |view, window, _| view.comparison_focus.focus(window));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(view.compare_previous);
            assert!(matches!(view.state, Some(SessionState::Complete(ref current)) if *current == result));
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(!view.compare_previous));
    }

    #[test]
    fn previous_result_is_strictly_older_same_profile_and_not_pin_order() {
        let entry = |id: &str, timestamp_ms, profile: &str, pinned| crate::history::HistoryEntry {
            id: id.into(),
            timestamp_ms,
            profile: profile.into(),
            pinned,
            duration_seconds: 1.,
            score: 60.,
            timbre: 50.,
            naturalness: 70.,
            mean_hz: None,
            variation_hz: None,
        };
        let rows = [
            entry("old", 10, "feminization", true),
            entry("wrong", 29, "masculinization", false),
            entry("previous", 20, "feminization", false),
            entry("current", 30, "feminization", false),
        ];
        assert_eq!(
            previous_entry(&rows, "feminization", 30).unwrap().id,
            "previous"
        );
        assert!(previous_entry(&rows, "feminization", 10).is_none());
        assert_eq!(delta_text(Some(50.), Some(52.), false), "vs. last ↑ 2.0");
        assert_eq!(delta_text(Some(52.), Some(50.), false), "vs. last ↓ 2.0");
        assert_eq!(delta_text(Some(50.), Some(50.01), false), "vs. last → 0.0");
        assert_eq!(delta_text(None, Some(50.), true), "vs. last —");
    }
}
