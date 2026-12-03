use super::{
    onboarding::{FinishSetup, Onboarding},
    shell::Shell,
};
use crate::{
    design::{
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
    },
    navigation::{Destination, appearance_mode},
    preferences::{ConfigStore, Snapshot, VoicePreference},
};
use gpui::{
    Context, Entity, FocusHandle, KeyDownEvent, Render, Subscription, Task, Window, div,
    prelude::*, px, rgba,
};
use std::io;

enum Page {
    Loading,
    LoadError(String),
    Onboarding(Entity<Onboarding>),
    Shell(Entity<Shell>),
}

pub struct AppRoot {
    page: Page,
    store: Option<ConfigStore>,
    selected_goal: Option<VoicePreference>,
    generation: u64,
    saving: bool,
    task: Option<Task<()>>,
    finish_subscription: Option<Subscription>,
    focus: FocusHandle,
    _appearance: Subscription,
}

impl AppRoot {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::start(None, window, cx)
    }

    pub fn with_store(store: ConfigStore, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::start(Some(store), window, cx)
    }

    fn start(store: Option<ConfigStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_index(-1).tab_stop(false);
        focus.focus(window);
        let mut root = Self {
            page: Page::Loading,
            store,
            selected_goal: None,
            generation: 0,
            saving: false,
            task: None,
            finish_subscription: None,
            focus,
            _appearance: cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        };
        root.load(window, cx);
        root
    }

    // this choice is retained for later native profile wiring and does not alter the analyzer
    pub fn selected_goal(&self) -> Option<VoicePreference> {
        self.selected_goal
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.page = Page::Loading;
        let explicit = self.store.clone();
        let work = cx.background_executor().spawn(async move {
            let store = explicit
                .map(Ok)
                .unwrap_or_else(ConfigStore::from_environment)?;
            store.load().map(|snapshot| (store, snapshot))
        });
        self.task = Some(cx.spawn_in(window, async move |root, cx| {
            let result: io::Result<(ConfigStore, Snapshot)> = work.await;
            let _ = root.update_in(cx, |root, window, cx| {
                if root.generation != generation || !matches!(root.page, Page::Loading) { return; }
                match result {
                    Ok((store, snapshot)) => {
                        root.store = Some(store);
                        if snapshot.has_completed_onboarding() {
                            root.show_shell(snapshot.effective_preference(), window, cx);
                        } else {
                            let onboarding = cx.new(|cx| Onboarding::new(window, cx));
                            root.finish_subscription = Some(cx.subscribe_in(&onboarding, window, |root, view, event: &FinishSetup, window, cx| {
                                if matches!(&root.page, Page::Onboarding(current) if current == view) {
                                    root.save(event.0, window, cx);
                                }
                            }));
                            root.page = Page::Onboarding(onboarding);
                        }
                    }
                    Err(error) => {
                        root.page = Page::LoadError(error.to_string());
                        root.focus.focus(window);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn show_shell(
        &mut self,
        preference: VoicePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_goal = Some(preference);
        self.finish_subscription = None;
        self.saving = false;
        self.page = Page::Shell(cx.new(|cx| Shell::new(Destination::default(), window, cx)));
    }

    fn save(&mut self, preference: VoicePreference, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Page::Onboarding(view) = &self.page else {
            return;
        };
        let view_id = view.entity_id();
        let Some(store) = self.store.clone() else {
            return;
        };
        self.saving = true;
        self.generation += 1;
        let generation = self.generation;
        let work = cx
            .background_executor()
            .spawn(async move { store.complete(preference) });
        self.task = Some(cx.spawn_in(window, async move |root, cx| {
            let result = work.await;
            let _ = root.update_in(cx, |root, window, cx| {
                if root.generation != generation
                    || !matches!(&root.page, Page::Onboarding(view) if view.entity_id() == view_id)
                {
                    return;
                }
                root.saving = false;
                match result {
                    Ok(snapshot) => root.show_shell(snapshot.effective_preference(), window, cx),
                    Err(error) => {
                        if let Page::Onboarding(view) = &root.page {
                            view.update(cx, |view, cx| view.save_failed(error.to_string(), cx));
                        }
                    }
                }
                cx.notify();
            });
        }));
    }
}

impl Render for AppRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.page {
            Page::Onboarding(view) => div().size_full().child(view.clone()).into_any_element(),
            Page::Shell(view) => div().size_full().child(view.clone()).into_any_element(),
            Page::Loading | Page::LoadError(_) => {
                let scheme = ThemeScheme::new(Palette::Coral, appearance_mode(window.appearance()));
                let mut root = div()
                    .id("startup")
                    .track_focus(&self.focus)
                    .size_full()
                    .flex()
                    .flex_col()
                    .p(px(24.))
                    .font_family(super::shell_text::FONT_FAMILY)
                    .bg(rgba(scheme.color(ThemeRole::Background).to_rgba()))
                    .text_color(rgba(scheme.color(ThemeRole::OnBackground).to_rgba()));
                if let Page::LoadError(error) = &self.page {
                    root = root
                        .child(format!("could not load voice preferences: {error}"))
                        .on_key_down(cx.listener(|root, event: &KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "tab" => {
                                    root.focus.focus(window);
                                    cx.stop_propagation();
                                }
                                "enter" | "space" if !event.is_held => {
                                    root.load(window, cx);
                                    cx.stop_propagation();
                                }
                                _ => {}
                            }
                        }))
                        .child(
                            div()
                                .id("retry-preferences")
                                .debug_selector(|| "retry-preferences".into())
                                .mt(px(18.))
                                .p(px(16.))
                                .cursor_pointer()
                                .border_2()
                                .border_color(rgba(scheme.color(ThemeRole::Primary).to_rgba()))
                                .on_click(cx.listener(|root, _, window, cx| root.load(window, cx)))
                                .child("retry"),
                        );
                } else {
                    root = root.child("loading voice preferences");
                }
                root.into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, size};

    #[gpui::test]
    fn startup_finish_restart_retains_choice_and_focus(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        let (root, cx) = cx.add_window_view(|window, cx| {
            let root = AppRoot::with_store(store.clone(), window, cx);
            assert!(matches!(root.page, Page::Loading));
            root
        });
        cx.run_until_parked();
        assert!(root.read_with(cx, |root, _| matches!(root.page, Page::Onboarding(_))));
        assert!(!store.path().exists());
        cx.simulate_resize(size(px(640.), px(720.)));
        cx.run_until_parked();
        cx.simulate_keystrokes("tab down tab enter enter");
        cx.run_until_parked();
        assert!(root.read_with(cx, |root, _| matches!(root.page, Page::Shell(_))));
        assert_eq!(
            root.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Feminine)
        );
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Feminine
        );
        cx.simulate_keystrokes("tab down enter");
        assert!(cx.debug_bounds("nav_pitch").is_some());
        let (restarted, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        assert!(restarted.read_with(cx, |root, _| matches!(root.page, Page::Shell(_))));
        assert_eq!(
            restarted.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Feminine)
        );
    }

    #[gpui::test]
    fn malformed_load_retry_and_failed_save_keep_existing_bytes(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Masculine).unwrap();
        std::fs::write(store.path(), b"broken").unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        assert!(root.read_with(cx, |root, _| matches!(root.page, Page::LoadError(_))));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(std::fs::read(store.path()).unwrap(), b"broken");
        std::fs::remove_file(store.path()).unwrap();
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        assert!(root.read_with(cx, |root, _| matches!(root.page, Page::Onboarding(_))));
        std::fs::write(store.path(), b"broken").unwrap();
        cx.simulate_keystrokes("tab space tab tab enter");
        cx.run_until_parked();
        let view = root.read_with(cx, |root, _| match &root.page {
            Page::Onboarding(view) => view.clone(),
            _ => panic!("onboarding retained"),
        });
        assert_eq!(
            view.read_with(cx, |view, _| view.selected_preference()),
            Some(VoicePreference::Masculine)
        );
        assert_eq!(std::fs::read(store.path()).unwrap(), b"broken");
        std::fs::remove_file(store.path()).unwrap();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(root.read_with(cx, |root, _| matches!(root.page, Page::Shell(_))));
    }

    #[gpui::test]
    fn completed_unknown_goal_uses_source_fallback_and_old_version_still_onboards(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Masculine).unwrap();
        std::fs::write(
            store.path(),
            br#"{"voice_preference":"unknown","onboarding_completed_version":7}"#,
        )
        .unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        assert!(root.read_with(cx, |root, _| matches!(root.page, Page::Shell(_))));
        assert_eq!(
            root.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Feminine)
        );
        std::fs::write(
            store.path(),
            br#"{"voice_preference":"masculine","onboarding_completed_version":1}"#,
        )
        .unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        let view = root.read_with(cx, |root, _| match &root.page {
            Page::Onboarding(view) => view.clone(),
            _ => panic!("old version requires onboarding"),
        });
        assert_eq!(
            view.read_with(cx, |view, _| view.selected_preference()),
            None
        );
    }

    #[gpui::test]
    fn stale_real_load_and_save_cannot_replace_newer_ui(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            root.update(cx, |root, cx| {
                root.load(window, cx);
                root.task.take().unwrap().detach();
                root.generation += 1;
                root.page = Page::LoadError("newer request".into());
                root.focus.focus(window);
            })
        });
        cx.run_until_parked();
        assert!(root.read_with(
            cx,
            |root, _| matches!(&root.page, Page::LoadError(error) if error == "newer request")
        ));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.update(|window, cx| {
            root.update(cx, |root, cx| {
                root.save(VoicePreference::Masculine, window, cx);
                assert!(root.saving);
                root.save(VoicePreference::Feminine, window, cx);
                root.task.take().unwrap().detach();
                root.generation += 1;
            })
        });
        cx.run_until_parked();
        assert!(root.read_with(cx, |root, _| matches!(root.page, Page::Onboarding(_))));
        assert_eq!(root.read_with(cx, |root, _| root.selected_goal()), None);
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Masculine
        );
    }

    #[gpui::test]
    fn closing_window_with_inflight_save_does_not_retain_root_or_child(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        let (root, cx) = cx.add_window_view(|window, cx| AppRoot::with_store(store, window, cx));
        cx.run_until_parked();
        let weak_root = root.downgrade();
        let weak_child = root.read_with(cx, |root, _| match &root.page {
            Page::Onboarding(view) => view.downgrade(),
            _ => panic!("onboarding shown"),
        });
        cx.update(|window, cx| {
            root.update(cx, |root, cx| {
                root.save(VoicePreference::Feminine, window, cx)
            });
            window.remove_window();
        });
        drop(root);
        cx.run_until_parked();
        assert!(weak_root.upgrade().is_none());
        cx.cx.update(|_| {});
        assert!(weak_child.upgrade().is_none());
    }
}
