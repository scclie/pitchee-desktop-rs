use crate::{
    design::{
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
    },
    navigation::appearance_mode,
    piano::{NOTES, PianoEngine, ToneOutput},
};
use gpui::{
    Context, DispatchPhase, FocusHandle, FontWeight, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Render, ScrollHandle, Subscription, Task, Window,
    canvas, div, prelude::*, px, rgba,
};
use std::{collections::BTreeMap, time::Duration};

const KEYS: [&str; 24] = [
    "a", "w", "s", "e", "d", "f", "t", "g", "y", "h", "u", "j", "k", "o", "l", "p", ";", "'", "z",
    "x", "c", "v", "b", "n",
];

pub(super) struct Piano {
    pub palette: Palette,
    pub parent_scroll: ScrollHandle,
    output: Box<dyn ToneOutput>,
    held: BTreeMap<String, usize>,
    focus: [FocusHandle; 24],
    group: FocusHandle,
    grid: gpui::Bounds<gpui::Pixels>,
    columns: usize,
    activation: Option<Subscription>,
    blur: Option<Subscription>,
    lost: Option<Subscription>,
    poll: Option<Task<()>>,
    error: Option<String>,
}
impl Piano {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::with_output(Box::new(PianoEngine::default()), cx)
    }
    fn with_output(output: Box<dyn ToneOutput>, cx: &mut Context<Self>) -> Self {
        Self {
            palette: Default::default(),
            parent_scroll: ScrollHandle::new(),
            output,
            held: BTreeMap::new(),
            focus: std::array::from_fn(|_| cx.focus_handle()),
            group: cx.focus_handle().tab_stop(false),
            grid: Default::default(),
            columns: 1,
            activation: None,
            blur: None,
            lost: None,
            poll: None,
            error: None,
        }
    }
    fn press(&mut self, source: &str, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= NOTES.len() || self.held.get(source) == Some(&index) {
            return;
        }
        self.release(source, cx);
        self.error = None;
        if let Err(error) = self.output.note_on(index) {
            self.error = Some(error);
            cx.notify();
            return;
        }
        self.held.insert(source.to_owned(), index);
        if self.poll.is_none() {
            self.poll = Some(cx.spawn_in(window, async move |view, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                    let done = view
                        .update_in(cx, |view, _, cx| {
                            if let Some(error) = view.output.error() {
                                view.stop(cx);
                                view.error = Some(error);
                                cx.notify();
                                return true;
                            }
                            view.held.is_empty()
                        })
                        .unwrap_or(true);
                    if done {
                        let _ = view.update(cx, |view, _| view.poll = None);
                        break;
                    }
                }
            }));
        }
        cx.notify();
    }
    fn release(&mut self, source: &str, cx: &mut Context<Self>) {
        if let Some(index) = self.held.remove(source) {
            if !self.held.values().any(|other| *other == index) {
                self.output.note_off(index);
            }
            cx.notify();
        }
    }
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.held.clear();
        self.output.all_off();
        self.poll = None;
        cx.notify();
    }
    fn reveal(&self, index: usize) {
        let viewport = self.parent_scroll.bounds();
        if viewport.size.height <= px(0.) {
            return;
        }
        let top = self.grid.top() + px((index / self.columns) as f32 * 100.);
        let bottom = top + px(88.);
        let mut offset = self.parent_scroll.offset();
        if top < viewport.top() {
            offset.y += viewport.top() - top;
        }
        if bottom > viewport.bottom() {
            offset.y -= bottom - viewport.bottom();
        }
        self.parent_scroll.set_offset(offset);
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.to_lowercase();
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt {
            return;
        }
        let current = self
            .focus
            .iter()
            .position(|focus| focus.is_focused(window))
            .unwrap_or(0);
        if key == "escape" {
            self.stop(cx);
            return;
        }
        if key == "tab" {
            if modifiers.shift {
                window.focus_prev();
            } else {
                window.focus_next();
            }
            if let Some(index) = self.focus.iter().position(|focus| focus.is_focused(window)) {
                self.reveal(index);
            } else {
                self.parent_scroll.scroll_to_item(0);
            }
        } else if let Some(next) = match key.as_str() {
            "left" => Some(current.saturating_sub(1)),
            "right" => Some((current + 1).min(23)),
            "up" => Some(current.saturating_sub(self.columns)),
            "down" => Some((current + self.columns).min(23)),
            "home" => Some(0),
            "end" => Some(23),
            _ => None,
        } {
            self.focus[next].focus(window);
            self.reveal(next);
        } else if matches!(key.as_str(), "enter" | "space") {
            if !event.is_held {
                self.press(&key, current, window, cx);
            }
        } else if let Some(index) = KEYS.iter().position(|note_key| *note_key == key) {
            if !event.is_held {
                self.press(&key, index, window, cx);
            }
        } else {
            return;
        }
        cx.notify();
        cx.stop_propagation();
    }
}
impl Render for Piano {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |view, window, cx| {
                if !window.is_window_active() {
                    view.stop(cx);
                }
            }));
        }
        if self.blur.is_none() {
            self.blur =
                Some(
                    cx.on_focus_out(&self.group.clone(), window, |view, _, window, cx| {
                        if !view.group.contains_focused(window, cx) {
                            view.stop(cx);
                        }
                    }),
                );
        }
        if self.lost.is_none() {
            self.lost = Some(cx.on_focus_lost(window, |view, _, cx| view.stop(cx)));
        }
        let scheme = ThemeScheme::new(self.palette, appearance_mode(window.appearance()));
        let columns = ((f32::from(self.grid.size.width.max(px(132.))) + 12.) / 144.)
            .floor()
            .clamp(1., 24.) as usize;
        self.columns = columns;
        let weak = cx.entity().downgrade();
        let paint = weak.clone();
        let mut grid = div()
            .relative()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let _ = weak.update(cx, |view, cx| {
                            if view.grid.size.width != bounds.size.width {
                                view.grid = bounds;
                                cx.notify();
                            } else {
                                view.grid = bounds;
                            }
                        });
                    },
                    move |_, _, window, _| {
                        let mouse = paint.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && event.button == MouseButton::Left
                            {
                                let _ = mouse.update(cx, |view, cx| view.release("mouse", cx));
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            );
        for indices in (0..24).collect::<Vec<_>>().chunks(columns) {
            let mut row = div().flex().gap(px(12.)).w_full().flex_none();
            for index in indices.iter().copied() {
                let note = NOTES[index];
                let active = self.held.values().any(|held| *held == index);
                let tint = rgba(match note.midi {
                    42..=49 => crate::design::colors::MASCULINE.to_rgba(),
                    54..=61 => crate::design::colors::FEMININE.to_rgba(),
                    _ => scheme.color(ThemeRole::OnSurfaceVariant).to_rgba(),
                });
                row = row.child(
                    div()
                        .id(("piano-note", index))
                        .debug_selector(move || format!("piano-note-{index}"))
                        .track_focus(&self.focus[index])
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(88.))
                        .rounded(px(16.))
                        .px(px(16.))
                        .py(px(14.))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(5.))
                        .bg(super::source_card::with_alpha(
                            tint,
                            if active { 0.30 } else { 0.15 },
                        ))
                        .when(self.focus[index].is_focused(window), |view| {
                            view.border_2()
                                .border_color(rgba(scheme.color(ThemeRole::Primary).to_rgba()))
                        })
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(22.))
                                        .font_weight(FontWeight::BOLD)
                                        .child(note.name),
                                )
                                .child(div().text_size(px(11.)).child(KEYS[index].to_uppercase())),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgba(
                                    scheme.color(ThemeRole::OnSurfaceVariant).to_rgba(),
                                ))
                                .child(format!("{:.1} Hz", note.frequency())),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |view, _: &MouseDownEvent, window, cx| {
                                view.focus[index].focus(window);
                                view.press("mouse", index, window, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_move(cx.listener(
                            move |view, event: &MouseMoveEvent, window, cx| {
                                if event.pressed_button == Some(MouseButton::Left)
                                    && view.held.contains_key("mouse")
                                {
                                    view.press("mouse", index, window, cx);
                                }
                            },
                        )),
                );
            }
            for _ in indices.len()..columns {
                row = row.child(div().flex_1().min_w(px(0.)));
            }
            grid = grid.child(row);
        }
        let mut body = div()
            .id("piano-keys")
            .track_focus(&self.group)
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.))
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(|view, event: &KeyUpEvent, _, cx| {
                let key = event.keystroke.key.to_lowercase();
                if view.held.contains_key(&key) {
                    view.release(&key, cx);
                    cx.stop_propagation();
                }
            }));
        if let Some(error) = &self.error {
            body = body.child(
                div()
                    .text_color(rgba(scheme.color(ThemeRole::Error).to_rgba()))
                    .child(error.clone()),
            );
        }
        body.child(grid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct Silent(Arc<Mutex<Vec<(bool, usize)>>>);
    impl ToneOutput for Silent {
        fn note_on(&mut self, index: usize) -> Result<(), String> {
            self.0.lock().unwrap().push((true, index));
            Ok(())
        }
        fn note_off(&mut self, index: usize) {
            self.0.lock().unwrap().push((false, index));
        }
        fn all_off(&mut self) {
            self.0.lock().unwrap().push((false, 24));
        }
        fn error(&self) -> Option<String> {
            None
        }
    }

    #[gpui::test]
    fn releasing_pointer_outside_the_grid_and_blurring_release_all_notes(
        cx: &mut gpui::TestAppContext,
    ) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (view, cx) =
            cx.add_window_view(|_, cx| Piano::with_output(Box::new(Silent(log.clone())), cx));
        cx.simulate_resize(gpui::size(px(600.), px(900.)));
        cx.run_until_parked();
        let bounds = cx.debug_bounds("piano-note-0").unwrap();
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: bounds.center(),
            ..Default::default()
        });
        cx.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: gpui::point(px(-10.), px(-10.)),
            ..Default::default()
        });
        cx.run_until_parked();
        assert!(log.lock().unwrap().contains(&(true, 0)));
        assert!(log.lock().unwrap().contains(&(false, 0)));
        cx.simulate_event(KeyDownEvent {
            keystroke: gpui::Keystroke::parse("a").unwrap(),
            is_held: false,
        });
        view.update_in(cx, |_, window, _| window.blur());
        cx.refresh().unwrap();
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(view.held.is_empty()));
        assert!(log.lock().unwrap().contains(&(false, 24)));
    }

    #[gpui::test]
    fn held_keyboard_sources_release_the_original_note_after_focus_moves(
        cx: &mut gpui::TestAppContext,
    ) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (view, cx) =
            cx.add_window_view(|_, cx| Piano::with_output(Box::new(Silent(log.clone())), cx));
        cx.simulate_resize(gpui::size(px(600.), px(900.)));
        view.update_in(cx, |view, window, _| view.focus[0].focus(window));
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
            is_held: false,
        });
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
            is_held: true,
        });
        cx.simulate_keystrokes("right");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        cx.run_until_parked();
        assert_eq!(log.lock().unwrap().iter().filter(|(on, _)| *on).count(), 1);
        assert!(
            log.lock().unwrap().contains(&(false, 0)),
            "output events: {:?}",
            *log.lock().unwrap()
        );
        view.update(cx, |view, _| assert!(view.held.is_empty()));
    }

    #[gpui::test]
    fn pointer_and_keyboard_can_hold_one_note_independently_and_stop_all_is_safe(
        cx: &mut gpui::TestAppContext,
    ) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (view, cx) =
            cx.add_window_view(|_, cx| Piano::with_output(Box::new(Silent(log.clone())), cx));
        view.update_in(cx, |view, window, cx| {
            view.press("mouse", 3, window, cx);
            view.press("space", 3, window, cx);
            view.release("mouse", cx);
            assert!(view.held.values().any(|note| *note == 3));
            assert!(!log.lock().unwrap().contains(&(false, 3)));
            view.release("space", cx);
            assert!(log.lock().unwrap().contains(&(false, 3)));
            view.press("a", 0, window, cx);
            view.press("w", 1, window, cx);
            view.stop(cx);
            assert!(view.held.is_empty());
        });
        assert!(log.lock().unwrap().contains(&(false, 24)));
    }
}
