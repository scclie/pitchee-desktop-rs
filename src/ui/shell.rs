use crate::{
    design::{
        layout::{SCREEN_COLUMN_HORIZONTAL_PADDING_DP, SCREEN_COLUMN_VERTICAL_PADDING_DP},
        navigation::*,
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
        typography::{BODY_LARGE, HEADLINE_MEDIUM},
    },
    navigation::{Destination, ShellLayout, appearance_mode},
    passages::{PassageChange, PassageSettings},
    preferences::VoicePreference,
};
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, FontWeight, KeyDownEvent, Render, Subscription,
    Window, div, prelude::*, px, rgba, svg,
};

pub struct Shell {
    realtime: Entity<super::realtime::Realtime>,
    history: Entity<super::history::History>,
    _history_subscription: Subscription,
    _live_history_subscription: Subscription,
    analysis: Entity<super::analysis::Analysis>,
    selected: Destination,
    root_focus: FocusHandle,
    focus: [FocusHandle; 4],
    more: Option<Entity<super::more::More>>,
    more_subscription: Option<Subscription>,
    palette_subscription: Option<Subscription>,
    passage_subscription: Option<Subscription>,
    passages: PassageSettings,
    passage_pending: bool,
    passage_error: Option<String>,
    palette: Palette,
    palette_pending: Option<Palette>,
    palette_error: Option<String>,
    goal: VoicePreference,
    pending: Option<VoicePreference>,
    error: Option<String>,
    request: u64,
    advanced: crate::advanced::AdvancedSettings,
    thread_cap: usize,
    advanced_defaults: crate::advanced::AdvancedSettings,
    advanced_subscription: Option<Subscription>,
    advanced_pending: super::advanced::Pending,
    advanced_active: Option<(u64, crate::advanced::AdvancedUpdate)>,
    advanced_error: Option<String>,
    _appearance: Subscription,
}

#[derive(Clone)]
pub enum SettingsChange {
    Goal(VoicePreference),
    Palette(Palette),
    Passage(PassageChange),
    Advanced(crate::advanced::AdvancedUpdate),
}

pub struct SettingsUpdate {
    pub request: u64,
    pub change: SettingsChange,
}

impl EventEmitter<SettingsUpdate> for Shell {}

impl Shell {
    pub fn new(selected: Destination, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root_focus = cx.focus_handle().tab_index(-1).tab_stop(false);
        root_focus.focus(window);
        let history = cx.new(super::history::History::new);
        let analysis = cx.new(super::analysis::Analysis::new);
        let realtime = cx.new(super::realtime::Realtime::new);
        let subscription = cx.subscribe(
            &analysis,
            |shell, _, _: &super::analysis::HistoryChanged, cx| {
                shell.history.update(cx, |history, cx| history.refresh(cx))
            },
        );
        let live_subscription = cx.subscribe(
            &realtime,
            |shell, _, _: &super::analysis::HistoryChanged, cx| {
                shell.history.update(cx, |history, cx| history.refresh(cx))
            },
        );
        let mut shell = Self {
            realtime,
            analysis,
            history,
            _history_subscription: subscription,
            _live_history_subscription: live_subscription,
            selected,
            root_focus,
            focus: std::array::from_fn(|index| {
                cx.focus_handle().tab_index(index as isize).tab_stop(true)
            }),
            more: None,
            more_subscription: None,
            palette_subscription: None,
            passage_subscription: None,
            passages: PassageSettings::default(),
            passage_pending: false,
            passage_error: None,
            palette: Palette::default(),
            palette_pending: None,
            palette_error: None,
            goal: VoicePreference::Feminine,
            pending: None,
            error: None,
            request: 0,
            advanced: crate::advanced::AdvancedSettings::default(),
            thread_cap: 1,
            advanced_defaults: crate::advanced::AdvancedSettings::default(),
            advanced_subscription: None,
            advanced_pending: super::advanced::Pending::default(),
            advanced_active: None,
            advanced_error: None,
            _appearance: cx.observe_window_appearance(window, |shell, _, cx| {
                shell.refresh_more(cx);
                cx.notify();
            }),
        };
        if selected == Destination::More {
            shell.mount_more(cx);
        }
        shell
    }

    pub(crate) fn set_goal(&mut self, goal: VoicePreference, cx: &mut Context<Self>) {
        self.goal = goal;
        self.refresh_more(cx);
    }

    pub(crate) fn set_history(
        &mut self,
        history: Option<Result<crate::history::HistoryStore, String>>,
        cx: &mut Context<Self>,
    ) {
        self.history.update(cx, |view, cx| {
            view.store = history.clone();
            view.refresh(cx);
        });
        self.analysis
            .update(cx, |view, _| view.history = history.clone());
        self.realtime.update(cx, |view, _| {
            view.store = history.map(|store| store.map(|store| store.live_store()))
        });
    }

    pub(crate) fn set_advanced(
        &mut self,
        settings: crate::advanced::AdvancedSettings,
        cap: usize,
        defaults: crate::advanced::AdvancedSettings,
        cx: &mut Context<Self>,
    ) {
        self.advanced = settings;
        self.thread_cap = cap;
        self.advanced_defaults = defaults;
        self.refresh_more(cx);
    }

    fn advanced_busy(&self) -> bool {
        self.advanced_active.is_some() || self.advanced_pending.len() > 0
    }

    fn dispatch_advanced(&mut self, cx: &mut Context<Self>) {
        if self.advanced_active.is_some()
            || self.advanced_error.is_some()
            || self.pending.is_some()
            || self.palette_pending.is_some()
            || self.passage_pending
        {
            self.refresh_more(cx);
            return;
        }
        if let Some(update) = self.advanced_pending.pop() {
            self.request += 1;
            self.advanced_active = Some((self.request, update));
            cx.emit(SettingsUpdate {
                request: self.request,
                change: SettingsChange::Advanced(update),
            });
        }
        self.refresh_more(cx);
    }

    pub(crate) fn advanced_saved(
        &mut self,
        request: u64,
        result: Result<crate::advanced::AdvancedSettings, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((active, update)) = self.advanced_active else {
            return false;
        };
        if active != request {
            return false;
        }
        self.advanced_active = None;
        match result {
            Ok(settings) => self.advanced = settings,
            Err(error) => {
                self.advanced_pending.restore(update);
                self.advanced_error = Some(error);
            }
        }
        self.dispatch_advanced(cx);
        cx.notify();
        true
    }

    pub(crate) fn set_passages(&mut self, passages: PassageSettings, cx: &mut Context<Self>) {
        self.passages = passages;
        self.refresh_more(cx);
    }

    pub fn palette(&self) -> Palette {
        self.palette
    }

    pub(crate) fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        self.refresh_more(cx);
        cx.notify();
    }

    fn refresh_more(&self, cx: &mut Context<Self>) {
        if let Some(more) = &self.more {
            more.update(cx, |more, cx| {
                more.advanced_defaults = self.advanced_defaults;
                more.advanced_saved(
                    self.advanced,
                    self.thread_cap,
                    self.advanced_busy(),
                    self.advanced_error.clone(),
                    cx,
                );
                more.saved(self.goal, self.pending, self.error.clone(), cx);
                more.palette_saved(
                    self.palette,
                    self.palette_pending,
                    self.palette_error.clone(),
                    cx,
                );
                more.passages_saved(
                    self.passages.clone(),
                    self.passage_pending,
                    self.passage_error.clone(),
                    cx,
                );
            });
        }
    }

    fn mount_more(&mut self, cx: &mut Context<Self>) {
        let more = cx.new(|cx| {
            let mut more = super::more::More::new(self.goal, self.pending, self.error.clone(), cx);
            more.advanced_defaults = self.advanced_defaults;
            more.advanced_saved(
                self.advanced,
                self.thread_cap,
                self.advanced_busy(),
                self.advanced_error.clone(),
                cx,
            );
            more.palette_saved(
                self.palette,
                self.palette_pending,
                self.palette_error.clone(),
                cx,
            );
            more.passages_saved(
                self.passages.clone(),
                self.passage_pending,
                self.passage_error.clone(),
                cx,
            );
            more
        });
        self.more_subscription = Some(cx.subscribe(
            &more,
            |shell, view, event: &super::more::PreferenceRequested, cx| {
                if shell.more.as_ref() != Some(&view)
                    || shell.pending.is_some()
                    || shell.palette_pending.is_some()
                    || shell.passage_pending
                    || shell.advanced_busy()
                {
                    return;
                }
                shell.request += 1;
                shell.pending = Some(event.0);
                shell.error = None;
                cx.emit(SettingsUpdate {
                    request: shell.request,
                    change: SettingsChange::Goal(event.0),
                });
            },
        ));
        self.palette_subscription = Some(cx.subscribe(
            &more,
            |shell, view, event: &super::more::PaletteRequested, cx| {
                if shell.more.as_ref() != Some(&view)
                    || shell.pending.is_some()
                    || shell.palette_pending.is_some()
                    || shell.passage_pending
                    || shell.advanced_busy()
                {
                    return;
                }
                if event.0 == shell.palette {
                    return;
                }
                shell.request += 1;
                shell.palette_pending = Some(event.0);
                shell.palette_error = None;
                cx.emit(SettingsUpdate {
                    request: shell.request,
                    change: SettingsChange::Palette(event.0),
                });
            },
        ));
        self.more = Some(more);
        self.advanced_subscription = Some(cx.subscribe(
            self.more.as_ref().unwrap(),
            |shell, view, event: &super::more::AdvancedRequested, cx| {
                if shell.more.as_ref() != Some(&view)
                    || shell.pending.is_some()
                    || shell.palette_pending.is_some()
                    || shell.passage_pending
                {
                    return;
                }
                if let Some(update) = event.0 {
                    shell.advanced_pending.push(update);
                } else {
                    shell.advanced_error = None;
                }
                shell.dispatch_advanced(cx);
                cx.notify();
            },
        ));
        self.passage_subscription = Some(cx.subscribe(
            self.more.as_ref().unwrap(),
            |shell, view, event: &super::more::PassageRequested, cx| {
                if shell.more.as_ref() != Some(&view)
                    || shell.pending.is_some()
                    || shell.palette_pending.is_some()
                    || shell.passage_pending
                    || shell.advanced_busy()
                {
                    return;
                }
                shell.request += 1;
                shell.passage_pending = true;
                shell.passage_error = None;
                cx.emit(SettingsUpdate {
                    request: shell.request,
                    change: SettingsChange::Passage(event.0.clone()),
                });
            },
        ));
    }

    pub(crate) fn passages_saved(
        &mut self,
        request: u64,
        result: Result<PassageSettings, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.request != request || !self.passage_pending {
            return false;
        }
        self.passage_pending = false;
        match result {
            Ok(passages) => {
                self.passages = passages;
                self.passage_error = None;
            }
            Err(error) => self.passage_error = Some(error),
        }
        self.refresh_more(cx);
        cx.notify();
        true
    }

    pub(crate) fn goal_saved(
        &mut self,
        request: u64,
        result: Result<VoicePreference, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.request != request || self.pending.is_none() {
            return false;
        }
        self.pending = None;
        match result {
            Ok(goal) => {
                self.goal = goal;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        self.refresh_more(cx);
        cx.notify();
        true
    }

    pub(crate) fn palette_saved(
        &mut self,
        request: u64,
        result: Result<Palette, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.request != request || self.palette_pending.is_none() {
            return false;
        }
        self.palette_pending = None;
        match result {
            Ok(palette) => {
                self.palette = palette;
                self.palette_error = None;
            }
            Err(error) => self.palette_error = Some(error),
        }
        self.refresh_more(cx);
        cx.notify();
        true
    }

    fn select(&mut self, destination: Destination, cx: &mut Context<Self>) {
        if self.selected != destination {
            if self.selected == Destination::Dashboard {
                self.history.update(cx, |view, cx| view.stop(cx));
            }
            if self.selected == Destination::Analysis {
                self.analysis.update(cx, |view, cx| view.cancel(cx));
            }
            if self.selected == Destination::Pitch {
                self.realtime.update(cx, |view, cx| view.pause(cx));
            }
            self.more = None;
            self.more_subscription = None;
            self.palette_subscription = None;
            self.passage_subscription = None;
            self.advanced_subscription = None;
            self.selected = destination;
            if destination == Destination::Dashboard {
                self.history.update(cx, |view, cx| view.refresh(cx));
            }
            if destination == Destination::More {
                self.mount_more(cx);
            }
        }
    }

    fn key(
        &mut self,
        index: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rail = ShellLayout::new(window.viewport_size().width.into()).rail;
        let key = event.keystroke.key.as_str();
        match key {
            "tab" => {
                if event.keystroke.modifiers.shift {
                    window.focus_prev();
                } else {
                    window.focus_next();
                }
                if let Some(more) = &self.more {
                    more.update(cx, |more, cx| more.reveal_focused_control(window, cx));
                }
            }
            "enter" | "space" if !event.is_held => self.select(Destination::ALL[index], cx),
            "left" if !rail => self.focus[(index + 3) % 4].focus(window),
            "right" if !rail => self.focus[(index + 1) % 4].focus(window),
            "up" if rail => self.focus[(index + 3) % 4].focus(window),
            "down" if rail => self.focus[(index + 1) % 4].focus(window),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = ShellLayout::new(window.viewport_size().width.into());
        let scheme = ThemeScheme::new(self.palette, appearance_mode(window.appearance()));
        let color = |role| rgba(scheme.color(role).to_rgba());
        let mut nav = div()
            .id("primary-navigation")
            .flex()
            .flex_none()
            .tab_group()
            .bg(color(ThemeRole::SurfaceContainer));
        if layout.rail {
            nav = nav
                .flex_col()
                .w(px(RAIL_WIDTH))
                .h_full()
                .py(px(RAIL_PADDING))
                .gap(px(RAIL_PADDING));
        } else {
            nav = nav
                .flex_row()
                .w_full()
                .h(px(BAR_HEIGHT))
                .gap(px(BAR_ITEM_GAP));
        }
        for (index, destination) in Destination::ALL.into_iter().enumerate() {
            let selected = self.selected == destination;
            let mut item = div()
                .id(destination.label_key())
                .track_focus(&self.focus[index])
                .tab_index(index as isize)
                .debug_selector(move || destination.label_key().into())
                .flex()
                .flex_col()
                .items_center()
                .gap(px(LABEL_GAP))
                .pt(px(if layout.rail {
                    RAIL_INDICATOR_TOP
                } else {
                    BAR_INDICATOR_TOP
                }))
                .min_w(px(0.))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select(destination, cx);
                    this.focus[index].focus(window);
                    cx.notify();
                }))
                .on_key_down(
                    cx.listener(move |this, event, window, cx| this.key(index, event, window, cx)),
                );
            if layout.rail {
                item = item.w(px(RAIL_WIDTH)).h(px(RAIL_ITEM_HEIGHT)).flex_none();
            } else {
                item = item.flex_1().h_full();
            }
            let mut pill = div()
                .id(("indicator", index))
                .debug_selector(move || format!("indicator-{}", destination.label().to_lowercase()))
                .w(px(INDICATOR_WIDTH))
                .h(px(INDICATOR_HEIGHT))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center();
            if selected {
                pill = pill.bg(color(ThemeRole::PrimaryContainer));
            }
            // focus is independent of selection and stays on the same node across resize
            if self.focus[index].is_focused(window) {
                pill = pill.border_2().border_color(color(ThemeRole::Primary));
            }
            nav = nav.child(
                item.child(
                    pill.child(
                        svg()
                            .path(destination.icon().path())
                            .size(px(ICON_SIZE))
                            .text_color(color(if selected {
                                ThemeRole::OnPrimaryContainer
                            } else {
                                ThemeRole::OnSurfaceVariant
                            })),
                    ),
                )
                .child(super::shell_text::label(
                    destination.label(),
                    color(if selected {
                        ThemeRole::OnSurface
                    } else {
                        ThemeRole::OnSurfaceVariant
                    })
                    .into(),
                    window,
                )),
            );
        }
        let body_content = if self.selected == Destination::Analysis {
            self.analysis.update(cx, |view, _| {
                view.palette = self.palette;
                view.goal = self.goal;
                view.advanced = self.advanced;
                view.passages = self.passages.clone();
            });
            div()
                .size_full()
                .child(self.analysis.clone())
                .into_any_element()
        } else if self.selected == Destination::Dashboard {
            self.history.update(cx, |view, _| {
                view.palette = self.palette;
                view.advanced = self.advanced;
            });
            div()
                .size_full()
                .child(self.history.clone())
                .into_any_element()
        } else if self.selected == Destination::Pitch {
            self.realtime.update(cx, |view, _| {
                view.palette = self.palette;
                view.advanced = self.advanced;
                view.passages = self.passages.clone();
            });
            div()
                .size_full()
                .child(self.realtime.clone())
                .into_any_element()
        } else if let Some(more) = &self.more {
            div().size_full().child(more.clone()).into_any_element()
        } else {
            div()
                .px(px(f32::from(SCREEN_COLUMN_HORIZONTAL_PADDING_DP)))
                .py(px(f32::from(SCREEN_COLUMN_VERTICAL_PADDING_DP)))
                .child(
                    div()
                        .text_size(px(f32::from(HEADLINE_MEDIUM.font_size_sp)))
                        .line_height(px(f32::from(HEADLINE_MEDIUM.line_height_sp)))
                        .font_weight(FontWeight::BOLD)
                        .child(self.selected.label()),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .text_size(px(f32::from(BODY_LARGE.font_size_sp)))
                        .line_height(px(f32::from(BODY_LARGE.line_height_sp)))
                        .text_color(color(ThemeRole::OnSurfaceVariant))
                        .child("this screen is being ported"),
                )
                .into_any_element()
        };
        let body = div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .h_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("screen-body")
                    .debug_selector(|| "screen-body".into())
                    .w(px(layout.body_width))
                    .max_w_full()
                    .h_full()
                    .child(body_content),
            );
        // keep the navigation subtree in one position in the dispatch tree
        let root = div()
            .id("shell")
            .track_focus(&self.root_focus)
            .size_full()
            .flex()
            .font_family(super::shell_text::FONT_FAMILY)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" && this.root_focus.is_focused(window) {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev();
                    } else {
                        window.focus_next();
                    }
                    cx.stop_propagation();
                }
            }))
            .bg(color(ThemeRole::Background))
            .text_color(color(ThemeRole::OnSurface));
        if layout.rail {
            root.flex_row()
        } else {
            root.flex_col_reverse()
        }
        .child(nav)
        .child(body)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn advanced_pending_len(shell: &Shell) -> usize {
        shell.advanced_pending.len()
    }
    use gpui::{KeyDownEvent, Keystroke, TestAppContext, point, size};
    use std::{cell::Cell, rc::Rc};

    pub(crate) fn mounted_more(shell: &Shell) -> Entity<super::super::more::More> {
        shell.more.clone().unwrap()
    }

    #[gpui::test]
    fn advanced_active_id_survives_queued_edits_and_stale_acknowledgments(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::advanced::{AdvancedSettings, AdvancedUpdate as U};
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                shell.advanced_pending.push(U::MinF0(100.));
                shell.dispatch_advanced(cx);
                let first = shell.advanced_active.unwrap().0;
                for value in 100..1000 {
                    shell.advanced_pending.push(U::MaxF0(value as f32));
                }
                assert_eq!(shell.advanced_pending.len(), 1);
                assert_eq!(shell.advanced_active.unwrap().0, first);
                assert!(!shell.advanced_saved(first + 1, Ok(AdvancedSettings::default()), cx));
                assert_eq!(shell.advanced_active.unwrap().0, first);
                assert!(shell.advanced_saved(first, Ok(AdvancedSettings::default()), cx));
                let second = shell.advanced_active.unwrap().0;
                assert!(second > first);
                assert!(!shell.advanced_saved(first, Ok(AdvancedSettings::default()), cx));
                assert_eq!(shell.advanced_active.unwrap(), (second, U::MaxF0(999.)));
                assert!(shell.advanced_saved(second, Err("injected save failure".into()), cx));
                assert!(shell.advanced_active.is_none());
                assert_eq!(shell.advanced_pending.len(), 1);
                shell.dispatch_advanced(cx);
                assert!(shell.advanced_active.is_none());
            })
        });
    }

    fn assert_navbar_entry_reveals(page: &str, reverse: bool, cx: &mut TestAppContext) {
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.simulate_resize(size(px(320.), px(480.)));
        cx.run_until_parked();
        cx.simulate_keystrokes("tab tab tab tab tab");
        if page != "more" {
            cx.simulate_keystrokes("down down down down enter");
            if page == "goal" {
                cx.simulate_keystrokes("down down down enter");
            } else if page == "theme" {
                cx.simulate_keystrokes("down down enter");
            } else if page == "about" {
                cx.simulate_keystrokes("down down down down down down down enter");
            } else if page == "passages" {
                cx.simulate_keystrokes("down down down down enter");
            }
        }
        let first = cx.update(|window, cx| window.focused(cx).unwrap());
        let (first_id, last_id, steps) = match page {
            "more" => ("more-spectrum", "more-settings", 4),
            "settings" => ("more-back", "settings-about", 7),
            "goal" => ("more-back", "goal-masculine", 2),
            "theme" => ("more-back", "theme-amber", 6),
            "about" => ("more-back", "about-port-repository", 6),
            "passages" => ("more-back", "passage-5", 8),
            _ => unreachable!(),
        };
        for _ in 0..steps {
            cx.simulate_keystrokes("down");
        }
        let last = cx.update(|window, cx| window.focused(cx).unwrap());
        if reverse {
            for _ in 0..steps {
                cx.simulate_keystrokes("up");
            }
        }
        let target = if reverse { last_id } else { first_id };
        let before = cx.debug_bounds(target).unwrap();
        assert!(
            before.top() < px(0.) || before.bottom() > px(400.),
            "fixture must start with an offscreen target: {page} {reverse} {before:?}"
        );
        let mounted = shell.read_with(cx, |shell, _| shell.more.clone().unwrap());
        let navbar = cx.debug_bounds("nav_more").unwrap();
        cx.simulate_click(navbar.center(), Default::default());
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.more.clone().unwrap()),
            mounted
        );
        assert_eq!(cx.debug_bounds(target).unwrap(), before);
        if reverse {
            cx.simulate_keystrokes("shift-tab shift-tab shift-tab");
            assert!(cx.update(|window, cx| shell.read(cx).focus[0].is_focused(window)));
            cx.simulate_keystrokes("shift-tab");
        } else {
            cx.simulate_keystrokes("tab");
        }
        let expected = if reverse { last } else { first };
        assert!(cx.update(|window, _| expected.is_focused(window)));
        let focused = cx.debug_bounds(target).unwrap();
        let viewport = cx.debug_bounds("more-scroll").unwrap();
        assert!(
            focused.top() >= viewport.top().max(px(0.))
                && focused.bottom() <= viewport.bottom().min(navbar.top()),
            "incoming focus must be visible without a movement key: {page} {reverse} {focused:?} {viewport:?}"
        );
        assert_eq!(cx.debug_bounds("nav_more").unwrap(), navbar);
        if page == "about" {
            assert_eq!(cx.opened_url(), None);
            if reverse {
                cx.simulate_keystrokes("enter");
                assert_eq!(
                    cx.opened_url().as_deref(),
                    Some("https://github.com/scclie/pitchee-desktop-rs")
                );
                cx.simulate_keystrokes("alt-left");
            } else {
                cx.simulate_keystrokes("escape");
            }
            let about = cx.debug_bounds("settings-about").unwrap();
            assert!(about.top() >= px(0.) && about.bottom() <= navbar.top());
            return;
        }
        cx.simulate_keystrokes("enter");
        if reverse && page == "theme" {
            assert_eq!(
                shell.read_with(cx, |shell, _| shell.palette_pending),
                Some(Palette::Amber)
            );
        } else if reverse && page == "passages" {
            assert!(shell.read_with(cx, |shell, _| shell.passage_pending));
        } else if reverse && page == "goal" {
            assert_eq!(
                shell.read_with(cx, |shell, _| shell.pending),
                Some(VoicePreference::Masculine)
            );
        } else if !reverse && page != "more" {
            cx.simulate_keystrokes("enter");
        } else {
            cx.simulate_keystrokes("escape");
        }
        assert!(cx.update(|window, _| expected.is_focused(window)));
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::More
        );
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_more_without_movement(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("more", false, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_settings_without_movement(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("settings", false, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_goal_without_movement(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("goal", false, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_more_on_reverse_boundary(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("more", true, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_settings_on_reverse_boundary(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("settings", true, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_goal_on_reverse_boundary(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("goal", true, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_theme_without_movement(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("theme", false, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_theme_on_reverse_boundary(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("theme", true, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_about_without_movement(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("about", false, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_about_on_reverse_boundary(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("about", true, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_passages_without_movement(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("passages", false, cx);
    }

    #[gpui::test]
    fn navbar_tab_entry_reveals_prescrolled_passages_on_reverse_boundary(cx: &mut TestAppContext) {
        assert_navbar_entry_reveals("passages", true, cx);
    }

    #[gpui::test]
    fn custom_editor_focus_selection_and_draft_survive_palette_and_rail_resize(
        cx: &mut TestAppContext,
    ) {
        use gpui::EntityInputHandler;
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.simulate_resize(size(px(599.), px(480.)));
        cx.run_until_parked();
        cx.simulate_keystrokes("tab tab tab tab tab down down down down enter down down down down enter down down enter");
        cx.update(|_, cx| {
            shell.update(cx, |s, cx| {
                assert!(s.passages_saved(
                    1,
                    Ok(PassageSettings {
                        source: crate::passages::PassageSource::Custom,
                        ..Default::default()
                    }),
                    cx
                ));
            })
        });
        cx.simulate_keystrokes("tab");
        cx.simulate_input("draft 声 e\u{301} 🎵\nline");
        cx.simulate_keystrokes("ctrl-home shift-right shift-right");
        let editor = shell.read_with(cx, |s, cx| {
            super::super::more::tests::mounted_editor(s.more.as_ref().unwrap().read(cx))
        });
        let selected = cx.update(|window, cx| {
            editor.update(cx, |i, cx| {
                i.selected_text_range(false, window, cx).unwrap()
            })
        });
        let focus = cx.update(|window, cx| window.focused(cx).unwrap());
        for width in [600., 320., 1200., 599.] {
            cx.update(|_, cx| shell.update(cx, |s, cx| s.set_palette(Palette::Ocean, cx)));
            cx.simulate_resize(size(px(width), px(400.)));
            cx.run_until_parked();
            let bounds = cx.debug_bounds("passage-editor").unwrap();
            let viewport = cx.debug_bounds("more-scroll").unwrap();
            assert!(
                bounds.top() >= viewport.top() && bounds.bottom() <= viewport.bottom(),
                "{width}: {bounds:?} {viewport:?}"
            );
            assert!(cx.update(|window, _| focus.is_focused(window)));
            let current = cx.update(|window, cx| {
                editor.update(cx, |i, cx| {
                    i.selected_text_range(false, window, cx).unwrap()
                })
            });
            assert_eq!(current.range, selected.range);
            assert_eq!(current.reversed, selected.reversed);
            assert_eq!(
                editor.read_with(cx, |i, _| i.content.to_string()),
                "draft 声 e\u{301} 🎵\nline"
            );
        }
    }

    #[gpui::test]
    fn focused_about_core_stays_above_footer_across_rail_resize(cx: &mut TestAppContext) {
        let (_shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.simulate_resize(size(px(1000.), px(600.)));
        cx.run_until_parked();
        cx.simulate_keystrokes("tab tab tab tab tab down down down down enter down down down down down down down enter down down down down");
        for width in [420., 1000., 320., 600., 599.] {
            cx.simulate_resize(size(px(width), px(600.)));
            cx.run_until_parked();
            let core = cx.debug_bounds("about-core").unwrap();
            let viewport = cx.debug_bounds("more-scroll").unwrap();
            assert!(
                core.top() >= viewport.top() && core.bottom() <= viewport.bottom(),
                "{width}: {core:?} {viewport:?}"
            );
            assert_eq!(cx.opened_url(), None);
        }
        for id in ["about-port-author", "about-port-repository"] {
            cx.simulate_keystrokes("down");
            for width in [1000., 320., 600., 599.] {
                cx.simulate_resize(size(px(width), px(600.)));
                cx.run_until_parked();
                let port = cx.debug_bounds(id).unwrap();
                let viewport = cx.debug_bounds("more-scroll").unwrap();
                assert!(
                    port.top() >= viewport.top() && port.bottom() <= viewport.bottom(),
                    "{width}: {port:?} {viewport:?}"
                );
                assert_eq!(cx.opened_url(), None);
            }
        }
    }

    #[gpui::test]
    fn palette_confirmation_keeps_mounted_page_scroll_focus_and_resize_boundary(
        cx: &mut TestAppContext,
    ) {
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.simulate_resize(size(px(599.), px(480.)));
        cx.run_until_parked();
        cx.simulate_keystrokes("tab tab tab tab tab down down down down enter down down enter");
        cx.simulate_keystrokes("down down down down down enter");
        let mounted = shell.read_with(cx, |s, _| s.more.clone().unwrap());
        let focused = cx.update(|window, cx| window.focused(cx).unwrap());
        let bounds = cx.debug_bounds("theme-indigo").unwrap();
        cx.update(|_, cx| {
            shell.update(cx, |s, cx| {
                assert!(!s.palette_saved(0, Ok(Palette::Rose), cx));
                assert!(s.palette_saved(1, Ok(Palette::Indigo), cx));
                assert!(!s.palette_saved(1, Ok(Palette::Rose), cx));
            })
        });
        cx.run_until_parked();
        assert_eq!(shell.read_with(cx, |s, _| s.more.clone().unwrap()), mounted);
        assert_eq!(cx.debug_bounds("theme-indigo").unwrap(), bounds);
        assert!(cx.update(|window, _| focused.is_focused(window)));
        for width in [600., 599.] {
            cx.simulate_resize(size(px(width), px(480.)));
            cx.run_until_parked();
            assert!(cx.update(|window, _| focused.is_focused(window)));
            assert_eq!(shell.read_with(cx, |s, _| s.more.clone().unwrap()), mounted);
        }
        cx.simulate_keystrokes("enter");
        assert!(shell.read_with(cx, |s, _| s.palette_pending.is_none()));
    }

    #[gpui::test]
    fn palette_flows_to_existing_and_remounted_more_across_every_current_child(
        cx: &mut TestAppContext,
    ) {
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.simulate_resize(size(px(1200.), px(1000.)));
        cx.run_until_parked();
        let original = shell.read_with(cx, |s, _| s.more.clone().unwrap());
        for id in ["more-spectrum", "more-library", "more-piano", "more-health"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            let back = cx.debug_bounds("more-back").unwrap();
            cx.update(|_, cx| shell.update(cx, |s, cx| s.set_palette(Palette::Indigo, cx)));
            cx.run_until_parked();
            assert_eq!(
                shell.read_with(cx, |s, _| s.more.clone().unwrap()),
                original
            );
            assert_eq!(original.read_with(cx, |m, _| m.palette()), Palette::Indigo);
            assert_eq!(cx.debug_bounds("more-back").unwrap(), back);
            cx.simulate_keystrokes("escape");
        }
        let settings = cx.debug_bounds("more-settings").unwrap();
        cx.simulate_click(settings.center(), Default::default());
        for (_, id, _, _) in super::super::settings::MENU {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            let back = cx.debug_bounds("more-back").unwrap();
            for palette in [Palette::Rose, Palette::Ocean] {
                cx.update(|_, cx| shell.update(cx, |s, cx| s.set_palette(palette, cx)));
                cx.run_until_parked();
                assert_eq!(original.read_with(cx, |m, _| m.palette()), palette);
                assert_eq!(
                    shell.read_with(cx, |s, _| s.more.clone().unwrap()),
                    original
                );
                assert_eq!(cx.debug_bounds("more-back").unwrap(), back);
            }
            cx.simulate_keystrokes("escape");
        }
        cx.update(|_, cx| {
            shell.update(cx, |s, cx| {
                s.select(Destination::Dashboard, cx);
                s.set_palette(Palette::Forest, cx);
                s.select(Destination::Pitch, cx);
                s.select(Destination::Analysis, cx);
                s.select(Destination::More, cx);
            })
        });
        cx.run_until_parked();
        let remounted = shell.read_with(cx, |s, _| s.more.clone().unwrap());
        assert_ne!(original, remounted);
        assert_eq!(remounted.read_with(cx, |m, _| m.palette()), Palette::Forest);
    }

    #[gpui::test]
    fn keyboard_enters_newly_mounted_more_content_from_primary_navigation(cx: &mut TestAppContext) {
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::Dashboard, window, cx));
        cx.simulate_resize(size(px(1200.), px(1000.)));
        cx.run_until_parked();
        cx.simulate_keystrokes("tab down down down enter");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::More
        );
        cx.simulate_keystrokes("tab down down down down enter");
        assert!(cx.debug_bounds("settings-language").is_some());
    }

    #[gpui::test]
    fn tab_disposal_resets_routes_but_keeps_pending_and_rejects_stale_completions(
        cx: &mut TestAppContext,
    ) {
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        for id in ["more-settings", "settings-voice-goal", "goal-masculine"] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
        }
        let old_more = shell.read_with(cx, |shell, _| shell.more.as_ref().unwrap().downgrade());
        assert_eq!(
            shell.read_with(cx, |shell, _| (shell.goal, shell.pending, shell.request)),
            (
                VoicePreference::Feminine,
                Some(VoicePreference::Masculine),
                1
            )
        );
        let dashboard = cx.debug_bounds("nav_dashboard").unwrap();
        cx.simulate_click(dashboard.center(), Default::default());
        cx.cx.update(|_| {});
        assert!(old_more.upgrade().is_none());
        assert!(shell.read_with(cx, |shell, _| shell.more.is_none()));
        let more = cx.debug_bounds("nav_more").unwrap();
        cx.simulate_click(more.center(), Default::default());
        assert!(shell.read_with(cx, |shell, _| shell.more.is_some()));
        // the new more menu must be active instead of retaining the discarded goal child
        let settings = cx.debug_bounds("more-settings").unwrap();
        cx.simulate_click(settings.center(), Default::default());
        let goal = cx.debug_bounds("settings-voice-goal").unwrap();
        cx.simulate_click(goal.center(), Default::default());
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                assert!(!shell.goal_saved(0, Ok(VoicePreference::Masculine), cx));
                assert_eq!(shell.goal, VoicePreference::Feminine);
                assert!(shell.goal_saved(1, Ok(VoicePreference::Masculine), cx));
                assert!(!shell.goal_saved(1, Err("late error".into()), cx));
                assert_eq!(shell.goal, VoicePreference::Masculine);
                assert!(shell.error.is_none());
            })
        });
        cx.simulate_keystrokes("tab enter");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.pending),
            Some(VoicePreference::Feminine)
        );
        cx.update(|_, cx| {
            shell.update(cx, |shell, cx| {
                assert!(!shell.goal_saved(1, Ok(VoicePreference::Masculine), cx));
                assert_eq!(shell.pending, Some(VoicePreference::Feminine));
            })
        });
    }

    #[gpui::test]
    fn more_settings_goal_pointer_and_nested_keyboard_back(cx: &mut TestAppContext) {
        let (_shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.run_until_parked();
        let settings = cx
            .debug_bounds("more-settings")
            .expect("source settings link");
        cx.simulate_click(settings.center(), Default::default());
        cx.run_until_parked();
        let goal = cx
            .debug_bounds("settings-voice-goal")
            .expect("source voice goal row");
        cx.simulate_click(goal.center(), Default::default());
        cx.run_until_parked();
        let feminine = cx.debug_bounds("goal-feminine").expect("feminine first");
        let masculine = cx.debug_bounds("goal-masculine").expect("masculine second");
        assert!(feminine.top() < masculine.top());
        assert_eq!(feminine.size.height, px(176.));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("settings-language").is_some());
        cx.simulate_keystrokes("alt-left");
        cx.run_until_parked();
        assert!(cx.debug_bounds("more-spectrum").is_some());
    }

    #[gpui::test]
    fn narrow_keyboard_reveals_settings_and_resize_retains_focused_child(cx: &mut TestAppContext) {
        let (_shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::More, window, cx));
        cx.simulate_resize(size(px(320.), px(480.)));
        cx.run_until_parked();
        cx.simulate_keystrokes("tab tab tab tab tab down down down down enter");
        cx.run_until_parked();
        assert!(cx.debug_bounds("settings-language").is_some());
        cx.simulate_keystrokes("down down down down down down down");
        cx.run_until_parked();
        let about = cx.debug_bounds("settings-about").unwrap();
        assert!(
            about.bottom() <= px(400.),
            "focused row must scroll clear of navigation: {about:?}"
        );
        cx.simulate_resize(size(px(900.), px(480.)));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        cx.simulate_keystrokes("escape enter");
        cx.run_until_parked();
        assert!(cx.debug_bounds("more-back").is_some());
    }

    #[gpui::test]
    fn one_pointer_click_notifies_once_and_held_enter_does_not_activate(cx: &mut TestAppContext) {
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::Dashboard, window, cx));
        cx.simulate_resize(size(px(320.), px(480.)));
        cx.run_until_parked();
        let changes = Rc::new(Cell::new(0));
        let count = changes.clone();
        let _subscription =
            cx.update(|_, cx| cx.observe(&shell, move |_, _| count.set(count.get() + 1)));
        cx.simulate_click(point(px(120.), px(440.)), Default::default());
        assert_eq!(changes.get(), 1);
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::Pitch
        );
        cx.simulate_keystrokes("right");
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
            is_held: true,
        });
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::Pitch
        );
        cx.simulate_keystrokes("enter");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::Analysis
        );
    }

    #[gpui::test]
    fn keyboard_can_enter_navigation_without_pointer(cx: &mut TestAppContext) {
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::Dashboard, window, cx));
        cx.simulate_keystrokes("tab down enter");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::Pitch
        );
    }

    #[gpui::test]
    fn navigation_pointer_keys_and_focused_resize(cx: &mut TestAppContext) {
        let (shell, cx) =
            cx.add_window_view(|window, cx| Shell::new(Destination::Dashboard, window, cx));
        cx.simulate_resize(size(px(320.), px(480.)));
        cx.run_until_parked();
        for key in ["nav_dashboard", "nav_pitch", "nav_analysis", "nav_more"] {
            let bounds = cx.debug_bounds(key).expect("navigation item is laid out");
            assert!(bounds.left() >= px(0.) && bounds.right() <= px(320.));
            assert_eq!(bounds.top(), px(400.));
            assert_eq!(bounds.size.height, px(80.));
        }
        let pill = cx
            .debug_bounds("indicator-dashboard")
            .expect("indicator is laid out");
        assert_eq!(pill.top(), px(412.));
        assert_eq!(pill.size, size(px(56.), px(32.)));
        for (index, destination) in Destination::ALL.into_iter().enumerate() {
            cx.simulate_click(
                point(px(40. + index as f32 * 80.), px(440.)),
                Default::default(),
            );
            assert_eq!(shell.read_with(cx, |shell, _| shell.selected), destination);
        }
        cx.update(|window, cx| shell.read(cx).focus[0].focus(window));
        cx.simulate_keystrokes("right");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::More
        );
        cx.simulate_keystrokes("enter");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::Pitch
        );
        for width in [599., 600., 601., 320., 600.] {
            cx.simulate_resize(size(px(width), px(480.)));
            cx.run_until_parked();
            assert!(cx.update(|window, cx| shell.read(cx).focus[1].is_focused(window)));
            assert_eq!(
                shell.read_with(cx, |shell, _| shell.selected),
                Destination::Pitch
            );
            let pill = cx.debug_bounds("indicator-dashboard").unwrap();
            assert_eq!(pill.top(), if width >= 600. { px(4.) } else { px(412.) });
        }
        cx.simulate_keystrokes("down space");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::Analysis
        );
        cx.simulate_keystrokes("tab enter");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::More
        );
        cx.simulate_keystrokes("shift-tab enter");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::Analysis
        );
        cx.simulate_keystrokes("up enter");
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.selected),
            Destination::Pitch
        );
        cx.simulate_resize(size(px(1600.), px(480.)));
        cx.run_until_parked();
        let body = cx.debug_bounds("screen-body").unwrap();
        assert_eq!(body.size.width, px(1040.));
        assert_eq!(body.left(), px(320.));
    }
}
