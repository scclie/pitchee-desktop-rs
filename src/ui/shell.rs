use crate::{
    design::{
        layout::{SCREEN_COLUMN_HORIZONTAL_PADDING_DP, SCREEN_COLUMN_VERTICAL_PADDING_DP},
        navigation::*,
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
        typography::{BODY_LARGE, HEADLINE_MEDIUM},
    },
    navigation::{Destination, ShellLayout, appearance_mode},
};
use gpui::{
    Context, FocusHandle, FontWeight, KeyDownEvent, Render, Subscription, Window, div, prelude::*,
    px, rgba, svg,
};

pub struct Shell {
    selected: Destination,
    root_focus: FocusHandle,
    focus: [FocusHandle; 4],
    _appearance: Subscription,
}

impl Shell {
    pub fn new(selected: Destination, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root_focus = cx.focus_handle().tab_index(-1).tab_stop(false);
        root_focus.focus(window);
        Self {
            selected,
            root_focus,
            focus: std::array::from_fn(|index| {
                cx.focus_handle().tab_index(index as isize).tab_stop(true)
            }),
            _appearance: cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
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
            }
            "enter" | "space" if !event.is_held => self.selected = Destination::ALL[index],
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
        let scheme = ThemeScheme::new(Palette::Coral, appearance_mode(window.appearance()));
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
                    this.selected = destination;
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
        let body = div()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("screen-body")
                    .debug_selector(|| "screen-body".into())
                    .w(px(layout.body_width))
                    .max_w_full()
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
                    ),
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
mod tests {
    use super::*;
    use gpui::{KeyDownEvent, Keystroke, TestAppContext, point, size};
    use std::{cell::Cell, rc::Rc};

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
