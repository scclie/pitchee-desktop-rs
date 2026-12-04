use super::{
    onboarding::{FinishSetup, Onboarding},
    shell::{SettingsChange, SettingsUpdate, Shell},
};
use crate::{
    design::{
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
    },
    navigation::{Destination, appearance_mode},
    passages::{PassageChange, PassageSettings},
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
    palette: Palette,
    passages: PassageSettings,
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
            palette: Palette::default(),
            passages: PassageSettings::default(),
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

    pub fn selected_palette(&self) -> Palette {
        self.palette
    }

    pub fn selected_passages(&self) -> &PassageSettings {
        &self.passages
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
                        root.palette = snapshot.theme_palette;
                        root.passages = snapshot.passages.clone();
                        if snapshot.has_completed_onboarding() {
                            root.show_shell(snapshot.effective_preference(), window, cx);
                        } else {
                            let onboarding = cx.new(|cx| {
                                let mut view = Onboarding::new(window, cx);
                                view.set_palette(root.palette, cx);
                                view
                            });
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
        let shell = cx.new(|cx| {
            let mut shell = Shell::new(Destination::default(), window, cx);
            shell.set_goal(preference, cx);
            shell.set_palette(self.palette, cx);
            shell.set_passages(self.passages.clone(), cx);
            shell
        });
        self.finish_subscription = Some(cx.subscribe_in(
            &shell,
            window,
            |root, shell, event: &SettingsUpdate, window, cx| {
                if matches!(&root.page, Page::Shell(current) if current == shell) {
                    root.update_settings(event, window, cx);
                }
            },
        ));
        self.page = Page::Shell(shell);
    }

    fn update_settings(
        &mut self,
        event: &SettingsUpdate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.saving {
            return;
        }
        let Page::Shell(shell) = &self.page else {
            return;
        };
        let Some(store) = self.store.clone() else {
            return;
        };
        let shell_id = shell.entity_id();
        let request = event.request;
        let change = event.change.clone();
        self.saving = true;
        self.generation += 1;
        let generation = self.generation;
        let work_change = change.clone();
        let work = cx.background_executor().spawn(async move {
            match work_change {
                SettingsChange::Goal(preference) => store.update_preference(preference),
                SettingsChange::Palette(palette) => store.update_palette(palette),
                SettingsChange::Passage(PassageChange::Source(source)) => {
                    store.update_passage_source(source)
                }
                SettingsChange::Passage(PassageChange::OfficialIndex(index)) => {
                    store.update_passage_index(index)
                }
                SettingsChange::Passage(PassageChange::CustomText(text)) => {
                    store.update_passage_custom(&text)
                }
            }
        });
        self.task = Some(cx.spawn_in(window, async move |root, cx| {
            let result = work.await.map_err(|error| error.to_string());
            let _ = root.update_in(cx, |root, _, cx| {
                if root.generation != generation {
                    return;
                }
                let Page::Shell(shell) = &root.page else {
                    return;
                };
                if shell.entity_id() != shell_id {
                    return;
                }
                let confirmed = result.as_ref().ok().cloned();
                let accepted = shell.update(cx, |shell, cx| match change {
                    SettingsChange::Goal(_) => {
                        shell.goal_saved(request, result.map(|s| s.effective_preference()), cx)
                    }
                    SettingsChange::Palette(_) => {
                        shell.palette_saved(request, result.map(|s| s.theme_palette), cx)
                    }
                    SettingsChange::Passage(_) => {
                        shell.passages_saved(request, result.map(|s| s.passages), cx)
                    }
                });
                if accepted {
                    root.saving = false;
                    if let Some(snapshot) = confirmed {
                        root.selected_goal = Some(snapshot.effective_preference());
                        root.palette = snapshot.theme_palette;
                        root.passages = snapshot.passages.clone();
                        shell.update(cx, |shell, cx| {
                            shell.set_goal(snapshot.effective_preference(), cx);
                            shell.set_palette(snapshot.theme_palette, cx);
                            shell.set_passages(snapshot.passages.clone(), cx);
                        });
                    }
                    cx.notify();
                }
            });
        }));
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
                    Ok(snapshot) => {
                        root.palette = snapshot.theme_palette;
                        root.passages = snapshot.passages.clone();
                        root.show_shell(snapshot.effective_preference(), window, cx);
                    }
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
                let scheme = ThemeScheme::new(self.palette, appearance_mode(window.appearance()));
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
    fn passages_real_route_source_editor_save_restart_and_failure(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(directory.path().join("private/preferences.json"));
        store.complete(VoicePreference::Feminine).unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in ["nav_more", "more-settings", "settings-passages"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        for (index, id) in super::super::passages::ROW_IDS.into_iter().enumerate() {
            let bounds = cx.debug_bounds(id).expect("official passage row");
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
            assert_eq!(store.load().unwrap().passages.official_index, index);
        }
        let bounds = cx.debug_bounds("passage-custom").unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(
            store.load().unwrap().passages.source,
            crate::passages::PassageSource::Custom
        );
        let editor = cx.debug_bounds("passage-editor").unwrap();
        cx.simulate_click(editor.center(), Default::default());
        cx.simulate_input("  声 🎵\nsecond  ");
        assert_eq!(store.load().unwrap().passages.custom_text, "");
        let save = cx.debug_bounds("passage-save").unwrap();
        cx.simulate_click(save.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(store.load().unwrap().passages.custom_text, "声 🎵\nsecond");
        assert!(cx.debug_bounds("passage-saved").is_some());
        assert_eq!(
            root.read_with(cx, |r, _| r.selected_passages().custom_text.clone()),
            "声 🎵\nsecond"
        );
        cx.simulate_click(editor.center(), Default::default());
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("  captured 声  ");
        let more_entity = root.read_with(cx, |r, cx| match &r.page {
            Page::Shell(s) => crate::ui::shell::tests::mounted_more(s.read(cx)),
            _ => panic!("shell mounted"),
        });
        let input_entity =
            more_entity.read_with(cx, |m, _| crate::ui::more::tests::mounted_editor(m));
        let editor_focus = cx.update(|window, cx| window.focused(cx).unwrap());
        cx.update(|window, cx| {
            keys_without_parking(window, cx, "tab enter shift-tab end");
        });
        cx.update(|window, cx| {
            assert!(
                editor_focus.is_focused(window),
                "pending edits return to the editor"
            );
            keys_without_parking(window, cx, "backspace backspace backspace");
        });
        assert!(root.read_with(cx, |r, _| r.saving));
        assert_eq!(
            input_entity.read_with(cx, |i, _| i.content.to_string()),
            "  captured "
        );
        cx.run_until_parked();
        assert_eq!(store.load().unwrap().passages.custom_text, "captured 声");
        assert_eq!(
            input_entity.read_with(cx, |i, _| i.content.to_string()),
            "  captured "
        );
        assert!(
            !more_entity.read_with(cx, crate::ui::more::tests::saved_status),
            "a newer draft is not the captured save"
        );
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        assert_eq!(store.load().unwrap().passages.custom_text, "captured");
        let confirmed_bytes = std::fs::read(store.path()).unwrap();
        std::fs::write(store.path(), b"broken").unwrap();
        cx.simulate_click(editor.center(), Default::default());
        cx.simulate_input("new");
        cx.simulate_click(save.center(), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("passage-error").is_some());
        assert_eq!(std::fs::read(store.path()).unwrap(), b"broken");
        std::fs::write(store.path(), confirmed_bytes).unwrap();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(more_entity.read_with(cx, |m, _| {
            crate::ui::more::tests::passage_error(m).is_none()
        }));
        assert!(cx.debug_bounds("passage-saved").is_some());
        let confirmed = store.load().unwrap().passages;
        let (restarted, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        assert_eq!(
            restarted.read_with(cx, |r, _| r.selected_passages().clone()),
            confirmed
        );
    }

    #[gpui::test]
    fn pending_passage_close_releases_root_shell_and_editor(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(directory.path().join("private/preferences.json"));
        store.complete(VoicePreference::Feminine).unwrap();
        store
            .update_passage_source(crate::passages::PassageSource::Custom)
            .unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in [
            "nav_more",
            "more-settings",
            "settings-passages",
            "passage-editor",
        ] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        cx.simulate_input("closing 声");
        let (weak_shell, weak_editor) = root.read_with(cx, |r, cx| match &r.page {
            Page::Shell(s) => {
                let more = crate::ui::shell::tests::mounted_more(s.read(cx));
                let editor = crate::ui::more::tests::mounted_editor(more.read(cx));
                (s.downgrade(), editor.downgrade())
            }
            _ => panic!("shell mounted"),
        });
        cx.update(|window, cx| keys_without_parking(window, cx, "tab enter"));
        assert!(root.read_with(cx, |r, _| r.saving));
        let weak_root = root.downgrade();
        cx.update(|window, _| window.remove_window());
        drop(root);
        cx.run_until_parked();
        cx.cx.update(|_| {});
        assert!(weak_root.upgrade().is_none());
        assert!(weak_shell.upgrade().is_none());
        assert!(weak_editor.upgrade().is_none());
    }

    #[gpui::test]
    fn pending_passage_nav_away_confirms_without_reopening_or_refocusing(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(directory.path().join("private/preferences.json"));
        store.complete(VoicePreference::Feminine).unwrap();
        store
            .update_passage_source(crate::passages::PassageSource::Custom)
            .unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in [
            "nav_more",
            "more-settings",
            "settings-passages",
            "passage-editor",
        ] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        cx.simulate_input("departing 声");
        let weak_more = root.read_with(cx, |r, cx| match &r.page {
            Page::Shell(s) => crate::ui::shell::tests::mounted_more(s.read(cx)).downgrade(),
            _ => panic!("shell mounted"),
        });
        cx.update(|window, cx| keys_without_parking(window, cx, "tab enter"));
        assert!(root.read_with(cx, |r, _| r.saving));
        cx.update(|window, cx| {
            keys_without_parking(
                window,
                cx,
                "shift-tab shift-tab shift-tab shift-tab shift-tab up up up enter",
            )
        });
        let nav_focus = cx.update(|window, cx| window.focused(cx).unwrap());
        cx.run_until_parked();
        assert!(cx.update(|window, _| nav_focus.is_focused(window)));
        assert_eq!(store.load().unwrap().passages.custom_text, "departing 声");
        assert_eq!(
            root.read_with(cx, |r, _| r.selected_passages().custom_text.clone()),
            "departing 声"
        );
        cx.cx.update(|_| {});
        assert!(weak_more.upgrade().is_none());
    }

    fn keys_without_parking(window: &mut Window, cx: &mut gpui::App, keys: &str) {
        for key in keys.split_whitespace() {
            window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
        }
    }

    #[gpui::test]
    fn palette_real_selection_roundtrips_all_ids_and_preserves_focus_and_noop(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Feminine).unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in ["nav_more", "more-settings", "settings-theme"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        for (id, palette) in [
            ("theme-rose", Palette::Rose),
            ("theme-ocean", Palette::Ocean),
            ("theme-forest", Palette::Forest),
            ("theme-indigo", Palette::Indigo),
            ("theme-amber", Palette::Amber),
            ("theme-coral", Palette::Coral),
        ] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
            assert_eq!(root.read_with(cx, |r, _| r.palette), palette);
            assert_eq!(store.load().unwrap().theme_palette, palette);
            let confirmed_file = std::fs::File::open(store.path()).unwrap();
            use std::os::unix::fs::MetadataExt;
            let inode = confirmed_file.metadata().unwrap().ino();
            let focused = cx.update(|window, cx| window.focused(cx).unwrap());
            cx.simulate_keystrokes("enter space");
            assert!(cx.update(|window, _| focused.is_focused(window)));
            assert!(!root.read_with(cx, |r, _| r.saving));
            assert_eq!(std::fs::metadata(store.path()).unwrap().ino(), inode);
            assert_eq!(
                root.read_with(cx, |r, cx| match &r.page {
                    Page::Shell(s) => s.read(cx).palette(),
                    _ => panic!("shell retained"),
                }),
                palette
            );
        }
        cx.simulate_keystrokes("down down enter");
        cx.run_until_parked();
        assert_eq!(root.read_with(cx, |r, _| r.palette), Palette::Ocean);
        let (restarted, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        assert_eq!(restarted.read_with(cx, |r, _| r.palette), Palette::Ocean);
    }

    #[gpui::test]
    fn palette_failure_retry_pending_cross_setting_and_discarded_page(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Feminine).unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in ["nav_more", "more-settings", "settings-theme"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        std::fs::write(store.path(), b"broken").unwrap();
        cx.simulate_keystrokes("down down down enter");
        cx.run_until_parked();
        assert_eq!(root.read_with(cx, |r, _| r.palette), Palette::Coral);
        assert!(cx.debug_bounds("theme-error").is_some());
        assert_eq!(std::fs::read(store.path()).unwrap(), b"broken");
        std::fs::write(
            store.path(),
            br#"{"voice_preference":"feminine","onboarding_completed_version":99,"extra":true}"#,
        )
        .unwrap();
        cx.update(|window, cx| {
            keys_without_parking(window, cx, "enter enter escape down enter down down enter")
        });
        assert!(root.read_with(cx, |r, _| r.saving));
        assert_eq!(root.read_with(cx, |r, _| r.palette), Palette::Coral);
        cx.run_until_parked();
        assert_eq!(root.read_with(cx, |r, _| r.palette), Palette::Ocean);
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Feminine
        );
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Masculine
        );
        assert_eq!(store.load().unwrap().theme_palette, Palette::Ocean);
        cx.update(|window, cx| {
            keys_without_parking(window, cx, "up enter escape up enter down down enter")
        });
        cx.run_until_parked();
        assert_eq!(store.load().unwrap().theme_palette, Palette::Ocean);
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Feminine
        );
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(store.load().unwrap().theme_palette, Palette::Ocean);
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(store.load().unwrap().theme_palette, Palette::Forest);
        cx.update(|window, cx| keys_without_parking(window, cx, "down enter"));
        assert!(root.read_with(cx, |r, _| r.saving));
        cx.update(|window, cx| {
            keys_without_parking(
                window,
                cx,
                "shift-tab shift-tab shift-tab shift-tab shift-tab shift-tab up up up enter",
            )
        });
        let navigation_focus = cx.update(|window, cx| window.focused(cx).unwrap());
        cx.run_until_parked();
        assert_eq!(root.read_with(cx, |r, _| r.palette), Palette::Indigo);
        assert!(cx.update(|window, _| navigation_focus.is_focused(window)));
        cx.simulate_keystrokes("down enter");
        assert!(cx.debug_bounds("nav_pitch").is_some());
        assert_eq!(store.load().unwrap().onboarding_completed_version, 99);
    }

    #[gpui::test]
    fn palette_load_retains_onboarding_and_error_state_without_startup_writes(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.update_palette(Palette::Forest).unwrap();
        let before = std::fs::read(store.path()).unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        assert_eq!(
            root.read_with(cx, |r, _| r.selected_palette()),
            Palette::Forest
        );
        assert!(root.read_with(cx, |r, _| matches!(r.page, Page::Onboarding(_))));
        assert_eq!(
            root.read_with(cx, |r, cx| match &r.page {
                Page::Onboarding(view) => view.read(cx).palette(),
                _ => panic!("onboarding retained"),
            }),
            Palette::Forest
        );
        assert_eq!(std::fs::read(store.path()).unwrap(), before);
        cx.simulate_resize(size(px(640.), px(720.)));
        cx.simulate_keystrokes("tab space tab tab enter");
        cx.run_until_parked();
        assert!(root.read_with(cx, |r, _| matches!(r.page, Page::Shell(_))));
        assert_eq!(store.load().unwrap().theme_palette, Palette::Forest);
        std::fs::write(store.path(), b"broken").unwrap();
        cx.update(|window, cx| root.update(cx, |r, cx| r.load(window, cx)));
        cx.run_until_parked();
        assert!(root.read_with(cx, |r, _| matches!(r.page, Page::LoadError(_))));
        assert_eq!(
            root.read_with(cx, |r, _| r.selected_palette()),
            Palette::Forest
        );
        assert_eq!(std::fs::read(store.path()).unwrap(), b"broken");
    }

    #[gpui::test]
    fn stale_palette_save_cannot_update_replaced_shell_and_pending_close_is_weak(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Feminine).unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in ["nav_more", "more-settings", "settings-theme"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        let old_shell = root.read_with(cx, |r, _| match &r.page {
            Page::Shell(s) => s.downgrade(),
            _ => panic!("shell retained"),
        });
        cx.update(|window, cx| keys_without_parking(window, cx, "down down down enter"));
        assert!(root.read_with(cx, |r, _| r.saving));
        cx.update(|window, cx| {
            root.update(cx, |r, cx| {
                r.task.take().unwrap().detach();
                r.generation += 1;
                r.show_shell(VoicePreference::Feminine, window, cx);
            })
        });
        cx.run_until_parked();
        assert_eq!(store.load().unwrap().theme_palette, Palette::Ocean);
        assert_eq!(
            root.read_with(cx, |r, _| r.selected_palette()),
            Palette::Coral
        );
        cx.cx.update(|_| {});
        assert!(old_shell.upgrade().is_none());
        for id in ["nav_more", "more-settings", "settings-theme"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        cx.update(|window, cx| keys_without_parking(window, cx, "down down enter"));
        assert!(root.read_with(cx, |r, _| r.saving));
        let weak = root.downgrade();
        let weak_shell = root.read_with(cx, |r, _| match &r.page {
            Page::Shell(s) => s.downgrade(),
            _ => panic!("shell retained"),
        });
        cx.update(|window, _| window.remove_window());
        drop(root);
        cx.run_until_parked();
        cx.cx.update(|_| {});
        assert!(weak.upgrade().is_none());
        assert!(weak_shell.upgrade().is_none());
    }

    #[gpui::test]
    fn goal_save_nav_away_completes_without_stealing_focus_or_reopening_routes(
        cx: &mut TestAppContext,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Feminine).unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in ["nav_more", "more-settings", "settings-voice-goal"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        cx.update(|window, cx| keys_without_parking(window, cx, "down down enter enter"));
        assert!(root.read_with(cx, |root, _| root.saving));
        assert_eq!(
            root.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Feminine)
        );
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Feminine
        );
        cx.update(|window, cx| {
            keys_without_parking(window, cx, "shift-tab shift-tab shift-tab up up up enter")
        });
        cx.run_until_parked();
        assert_eq!(
            root.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Masculine)
        );
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Masculine
        );
        // tab from dashboard focus reaches pitch only if completion did not move focus into more
        cx.simulate_keystrokes("down enter");
        cx.simulate_keystrokes("down down enter tab down down down down enter");
        cx.run_until_parked();
        assert!(cx.debug_bounds("settings-language").is_some());
        let goal = cx.debug_bounds("settings-voice-goal").unwrap();
        cx.simulate_click(goal.center(), Default::default());
        cx.run_until_parked();
        cx.update(|window, cx| keys_without_parking(window, cx, "down enter"));
        assert!(root.read_with(cx, |root, _| root.saving));
        let weak = root.downgrade();
        let weak_shell = root.read_with(cx, |root, _| match &root.page {
            Page::Shell(shell) => shell.downgrade(),
            _ => panic!("shell retained"),
        });
        cx.update(|window, _| window.remove_window());
        drop(root);
        cx.run_until_parked();
        assert!(weak.upgrade().is_none());
        cx.cx.update(|_| {});
        assert!(weak_shell.upgrade().is_none());
    }

    #[gpui::test]
    fn stale_goal_save_cannot_update_a_replaced_shell(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Feminine).unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in ["nav_more", "more-settings", "settings-voice-goal"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        let old_shell = root.read_with(cx, |root, _| match &root.page {
            Page::Shell(shell) => shell.downgrade(),
            _ => panic!("completed store opens shell"),
        });
        cx.update(|window, cx| keys_without_parking(window, cx, "down down enter"));
        cx.update(|window, cx| {
            root.update(cx, |root, cx| {
                assert!(root.saving);
                root.task.take().unwrap().detach();
                root.generation += 1;
                root.show_shell(VoicePreference::Feminine, window, cx);
            })
        });
        cx.run_until_parked();
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Masculine
        );
        assert_eq!(
            root.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Feminine)
        );
        assert!(!root.read_with(cx, |root, _| root.saving));
        cx.cx.update(|_| {});
        assert!(old_shell.upgrade().is_none());
    }

    #[gpui::test]
    fn settings_goal_updates_root_after_disk_success_and_retries_failure(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(
            directory
                .path()
                .join("pitchee-desktop/voice_preferences.json"),
        );
        store.complete(VoicePreference::Feminine).unwrap();
        let (root, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in ["nav_more", "more-settings", "settings-voice-goal"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            cx.run_until_parked();
        }
        std::fs::write(store.path(), b"broken").unwrap();
        let masculine = cx.debug_bounds("goal-masculine").unwrap();
        cx.simulate_click(masculine.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(
            root.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Feminine)
        );
        assert!(cx.debug_bounds("goal-error").is_some());
        assert_eq!(std::fs::read(store.path()).unwrap(), b"broken");
        std::fs::write(
            store.path(),
            br#"{"voice_preference":"feminine","onboarding_completed_version":9,"extra":true}"#,
        )
        .unwrap();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            root.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Masculine)
        );
        assert_eq!(store.load().unwrap().onboarding_completed_version, 9);
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(store.path()).unwrap()).unwrap();
        assert_eq!(value["extra"], true);
        let feminine = cx.debug_bounds("goal-feminine").unwrap();
        cx.simulate_click(feminine.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(
            root.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Feminine)
        );
        assert_eq!(
            store.load().unwrap().effective_preference(),
            VoicePreference::Feminine
        );
        let (restarted, cx) =
            cx.add_window_view(|window, cx| AppRoot::with_store(store.clone(), window, cx));
        cx.run_until_parked();
        assert_eq!(
            restarted.read_with(cx, |root, _| root.selected_goal()),
            Some(VoicePreference::Feminine)
        );
    }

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
