use crate::advanced::{
    AdvancedSettings, AdvancedUpdate, PitchChartStyle, gap_sensitivity, gap_threshold_ms,
};
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Pending(VecDeque<AdvancedUpdate>);

impl Pending {
    pub fn push(&mut self, update: AdvancedUpdate) {
        // reset removes only earlier resettable work so queued chart style survives
        if update == AdvancedUpdate::Reset {
            self.0
                .retain(|u| matches!(u, AdvancedUpdate::ChartStyle(_)));
        } else {
            self.0
                .retain(|u| std::mem::discriminant(u) != std::mem::discriminant(&update));
        }
        self.0.push_back(update);
    }

    pub fn pop(&mut self) -> Option<AdvancedUpdate> {
        self.0.pop_front()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn restore(&mut self, failed: AdvancedUpdate) {
        // replay newer intents over the failed write without reviving superseded fields
        let newer = std::mem::take(self);
        self.push(failed);
        for update in newer.0 {
            self.push(update);
        }
    }
}

pub(super) const LABELS: [&str; 6] = [
    "Minimum pitch",
    "Maximum pitch",
    "Minimum confidence",
    "Break sensitivity",
    "F0 sample rate (per second)",
    "Analysis threads",
];
pub(super) const IDS: [&str; 6] = [
    "advanced-min",
    "advanced-max",
    "advanced-confidence",
    "advanced-gap",
    "advanced-rate",
    "advanced-threads",
];

pub(super) struct Draft {
    pub values: [f32; 6],
    pub style: PitchChartStyle,
}

impl Draft {
    pub fn new(settings: AdvancedSettings) -> Self {
        Self {
            values: [
                settings.core.min_f0_hz(),
                settings.core.max_f0_hz(),
                settings.core.min_confidence(),
                gap_sensitivity(settings.pitch.gap_ms()),
                settings.pitch.f0_rate() as f32,
                settings.core.threads() as f32,
            ],
            style: settings.pitch.chart_style(),
        }
    }

    pub fn set(&mut self, field: usize, value: f32, cap: usize) -> Option<AdvancedUpdate> {
        let (min, max) = range(field, cap);
        let value = value.clamp(min, max);
        let value = if matches!(field, 0 | 1 | 4 | 5) {
            value.round()
        } else {
            value
        };
        if self.values[field] == value {
            return None;
        }
        self.values[field] = value;
        Some(match field {
            0 => AdvancedUpdate::MinF0(value),
            1 => AdvancedUpdate::MaxF0(value),
            2 => AdvancedUpdate::Confidence(value),
            3 => AdvancedUpdate::GapMs(gap_threshold_ms(value).expect("finite slider value")),
            4 => AdvancedUpdate::F0Rate(value as i64),
            5 => AdvancedUpdate::Threads(value as i64),
            _ => unreachable!(),
        })
    }

    pub fn label(&self, field: usize) -> String {
        let value = self.values[field];
        match field {
            0 | 1 => format!("{value:.0} Hz"),
            2 => format!("{value:.2}"),
            3 => format!(
                "{} ms",
                gap_threshold_ms(value).expect("finite slider value")
            ),
            4 => format!("{value:.0}/s"),
            _ => format!("{value:.0}"),
        }
    }
}

pub(super) fn range(field: usize, cap: usize) -> (f32, f32) {
    match field {
        0 => (50., 980.),
        1 => (50., 1000.),
        2 => (0.3, 0.99),
        3 => (0., 1.),
        4 => (20., 60.),
        _ => (1., cap.clamp(1, 8) as f32),
    }
}

pub(super) fn fraction(value: f32, min: f32, max: f32) -> f32 {
    if max <= min {
        0.
    } else {
        ((value - min) / (max - min)).clamp(0., 1.)
    }
}

pub(super) fn value_at(x: f32, width: f32, min: f32, max: f32) -> f32 {
    min + (x / width.max(1.)).clamp(0., 1.) * (max - min)
}

use super::{
    more::{AdvancedRequested, More},
    source_card::{spacer, text},
};
use crate::design::{
    theme::{ThemeRole, ThemeScheme},
    typography::*,
};
use gpui::{
    AnyElement, Bounds, Context, FontWeight, MouseButton, MouseMoveEvent, MouseUpEvent, Window,
    canvas, div, fill, point, prelude::*, px, rgba, size,
};

fn slider_parts(
    bounds: Bounds<gpui::Pixels>,
    value: f32,
    threads: usize,
    pressed: bool,
    primary: gpui::Rgba,
    inactive: gpui::Rgba,
) -> Vec<gpui::PaintQuad> {
    let handle_width = if pressed { 2. } else { 4. };
    let half_thumb = handle_width / 2.;
    let width = (f32::from(bounds.size.width) - handle_width).max(0.);
    let offset = if threads > 2 && value > 0. && value < 1. {
        8. + (width - 16.).max(0.) * value
    } else {
        width * value
    };
    let track_value = half_thumb + offset;
    let thumb_x = half_thumb + offset.round();
    let gap = half_thumb + 6.;
    let mut parts = Vec::new();
    let mut draw =
        |x: f32, y: f32, w: f32, h: f32, radius: gpui::Corners<gpui::Pixels>, color: gpui::Rgba| {
            if w > 0. {
                parts.push(
                    fill(
                        Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h))),
                        color,
                    )
                    .corner_radii(radius),
                );
            }
        };
    draw(
        half_thumb,
        16.,
        if offset - gap > 8. { offset - gap } else { 0. },
        16.,
        gpui::Corners {
            top_left: px(8.),
            bottom_left: px(8.),
            top_right: px(2.),
            bottom_right: px(2.),
        },
        primary,
    );
    let inactive_width = if offset < width - gap - 8. {
        width - offset - gap
    } else {
        0.
    };
    draw(
        track_value + gap,
        16.,
        inactive_width,
        16.,
        gpui::Corners {
            top_left: px(2.),
            bottom_left: px(2.),
            top_right: px(8.),
            bottom_right: px(8.),
        },
        inactive,
    );
    if threads > 2 {
        for step in 0..threads - 1 {
            let f = step as f32 / (threads - 1) as f32;
            let x = half_thumb + 8. + (width - 16.).max(0.) * f;
            if (x - track_value).abs() > gap {
                draw(
                    x - 2.,
                    22.,
                    4.,
                    4.,
                    px(2.).into(),
                    if f <= value { inactive } else { primary },
                );
            }
        }
    }
    if inactive_width > 0. {
        draw(
            half_thumb + width - 10.,
            22.,
            4.,
            4.,
            px(2.).into(),
            primary,
        );
    }
    draw(
        thumb_x - half_thumb,
        2.,
        handle_width,
        44.,
        px(2.).into(),
        primary,
    );
    parts
}

impl More {
    pub(super) fn cancel_advanced_drag(&mut self, cx: &mut Context<Self>) {
        if self.advanced_drag.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn advanced_value(&mut self, field: usize, value: f32, cx: &mut Context<Self>) {
        if !self.advanced_enabled() {
            return;
        }
        if let Some(update) = self
            .advanced_draft
            .as_mut()
            .and_then(|draft| draft.set(field, value, self.thread_cap))
        {
            self.advanced_local_edits[field] = true;
            self.advanced_busy = true;
            cx.emit(AdvancedRequested(Some(update)));
            cx.notify();
        }
    }

    fn advanced_pointer(&mut self, field: usize, x: gpui::Pixels, cx: &mut Context<Self>) {
        let bounds = self.advanced_bounds[field];
        let (min, max) = range(field, self.thread_cap);
        let half_thumb = if self.advanced_drag == Some(field) {
            1.
        } else {
            2.
        };
        self.advanced_value(
            field,
            value_at(
                (x - bounds.left() - px(half_thumb)).into(),
                (bounds.size.width - px(half_thumb * 2.)).into(),
                min,
                max,
            ),
            cx,
        );
    }

    pub(super) fn advanced_content(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let color = |role| rgba(scheme.color(role).to_rgba());
        let draft = self
            .advanced_draft
            .as_ref()
            .expect("settings composition draft");
        let button = |label| {
            div().h(px(48.)).flex().items_center().child(
                div()
                    .h(px(40.))
                    .min_w(px(58.))
                    .px(px(24.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(color(ThemeRole::SecondaryContainer))
                    .text_color(color(ThemeRole::OnSecondaryContainer))
                    .child(text(label, LABEL_LARGE, FontWeight::MEDIUM)),
            )
        };
        let mut content = vec![
            spacer(24.).into_any_element(),
            div()
                .flex_none()
                .flex()
                .items_center()
                .child(text("Pitch", TITLE_LARGE, FontWeight::BOLD).flex_1())
                .child(self.control(button("Reset"), "advanced-reset", 1, window, cx))
                .into_any_element(),
            spacer(8.).into_any_element(),
        ];
        let mut segments = div()
            .w_full()
            .flex_none()
            .rounded(px(16.))
            .p(px(4.))
            .gap(px(4.))
            .flex()
            .bg(color(ThemeRole::SurfaceContainerHigh));
        for (index, label, style, id) in [
            (2, "Curve", PitchChartStyle::Curve, "advanced-curve"),
            (3, "Dots", PitchChartStyle::Dots, "advanced-dots"),
        ] {
            let selected = draft.style == style;
            let segment = div()
                .flex_1()
                .min_w(px(0.))
                .h(px(48.))
                .rounded(px(12.))
                .px(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(color(if selected {
                    ThemeRole::OnPrimaryContainer
                } else {
                    ThemeRole::OnSurfaceVariant
                }))
                .when(selected, |d| d.bg(color(ThemeRole::PrimaryContainer)))
                .child(text(
                    label,
                    LABEL_LARGE,
                    if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    },
                ));
            segments = segments.child(self.control(segment, id, index, window, cx));
        }
        content.push(segments.into_any_element());
        content.push(spacer(12.).into_any_element());
        for field in 0..6 {
            if field == 4 {
                content.extend([
                    spacer(24.).into_any_element(),
                    text("Performance", TITLE_LARGE, FontWeight::BOLD)
                        .flex_none()
                        .into_any_element(),
                    spacer(8.).into_any_element(),
                ]);
            }
            let (min, max) = range(field, self.thread_cap);
            let value = fraction(draft.values[field], min, max);
            let enabled = self.advanced_enabled() && min < max;
            let dragging = self.advanced_drag == Some(field);
            let primary = if enabled {
                color(ThemeRole::Primary)
            } else {
                gpui::Rgba {
                    a: 0.38,
                    ..color(ThemeRole::OnSurface)
                }
            };
            let inactive = if enabled {
                color(ThemeRole::SecondaryContainer)
            } else {
                gpui::Rgba {
                    a: 0.12,
                    ..color(ThemeRole::OnSurface)
                }
            };
            let weak = cx.entity().downgrade();
            let paint_weak = weak.clone();
            let track = div()
                .id(IDS[field])
                .debug_selector(move || IDS[field].into())
                .w_full()
                .h(px(48.))
                .flex_none()
                .track_focus(&self.focus[field + 4])
                .cursor_pointer()
                .focus(|d| d.bg(color(ThemeRole::SurfaceContainerHigh)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        if this.advanced_enabled() && min < max {
                            this.focus[field + 4].focus(window);
                            this.advanced_drag = Some(field);
                            this.advanced_pointer(field, event.position.x, cx);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }),
                )
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            let _ = weak.update(cx, |this, _| this.advanced_bounds[field] = bounds);
                        },
                        move |bounds, _, window, _| {
                            for part in slider_parts(
                                bounds,
                                value,
                                if field == 5 { max as usize } else { 0 },
                                dragging,
                                primary,
                                inactive,
                            ) {
                                window.paint_quad(part);
                            }
                            let weak = paint_weak.clone();
                            window.on_mouse_event(move |_: &gpui::MouseDownEvent, phase, _, cx| {
                                if phase.capture() {
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.advanced_drag == Some(field) {
                                            this.cancel_advanced_drag(cx);
                                        }
                                    });
                                }
                            });
                            let weak = paint_weak.clone();
                            window.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
                                // an exit cannot establish that the platform retained pointer capture
                                if phase.capture() {
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.advanced_drag == Some(field) {
                                            this.cancel_advanced_drag(cx);
                                        }
                                    });
                                }
                            });
                            let weak = paint_weak.clone();
                            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                                if phase.capture()
                                    && event.pressed_button != Some(MouseButton::Left)
                                {
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.advanced_drag == Some(field) {
                                            this.cancel_advanced_drag(cx);
                                        }
                                    });
                                } else if phase.bubble()
                                    && event.pressed_button == Some(MouseButton::Left)
                                {
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.advanced_drag == Some(field) {
                                            this.advanced_pointer(field, event.position.x, cx);
                                        }
                                    });
                                }
                            });
                            let weak = paint_weak.clone();
                            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                                if phase.bubble() && event.button == MouseButton::Left {
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.advanced_drag == Some(field) {
                                            this.advanced_pointer(field, event.position.x, cx);
                                            this.advanced_drag = None;
                                            cx.notify();
                                        }
                                    });
                                }
                            });
                        },
                    )
                    .size_full(),
                );
            let row = div()
                .w_full()
                .flex_none()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .child(
                            text(LABELS[field], BODY_LARGE, FontWeight::NORMAL)
                                .flex_1()
                                .min_w(px(0.)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(BODY_LARGE.font_size_sp as f32))
                                .line_height(px(BODY_LARGE.line_height_sp as f32))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(super::onboarding_text::OnboardingText(
                                    draft.label(field),
                                    BODY_LARGE.letter_spacing_sp as f32,
                                ))
                                .text_color(color(ThemeRole::Primary)),
                        ),
                )
                .child(track);
            content.push(row.into_any_element());
        }
        if let Some(error) = &self.advanced_error {
            content.push(
                div()
                    .id("advanced-error")
                    .debug_selector(|| "advanced-error".into())
                    .mt(px(12.))
                    .text_color(color(ThemeRole::Error))
                    .child(format!("could not save advanced settings: {error}"))
                    .into_any_element(),
            );
            content.push(
                self.control(button("retry"), "advanced-retry", 10, window, cx)
                    .into_any_element(),
            );
        } else if self.advanced_busy {
            content.push(
                div()
                    .id("advanced-pending")
                    .child("saving advanced settings")
                    .into_any_element(),
            );
        }
        content
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advanced::{AdvancedUpdate as U, PitchChartStyle};

    #[gpui::test]
    fn interrupted_drag_cancels_without_accepting_later_gesture(cx: &mut gpui::TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let (more, cx) = cx.add_window_view(|_, cx| {
            More::new(
                crate::preferences::VoicePreference::Feminine,
                None,
                None,
                cx,
            )
        });
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.advanced_saved(
                    AdvancedSettings::defaults_for_processors(8),
                    8,
                    false,
                    None,
                    cx,
                );
                super::super::more::tests::open_advanced(m, window, cx);
                window.activate_window();
            })
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let events = events.clone();
            cx.subscribe(&more, move |_, event: &AdvancedRequested, _| {
                events.borrow_mut().push(event.0)
            })
        });
        cx.run_until_parked();
        for interruption in 0..5 {
            let slider = cx.debug_bounds("advanced-min").unwrap();
            cx.simulate_mouse_down(slider.center(), MouseButton::Left, Default::default());
            assert_eq!(more.read_with(cx, |m, _| m.advanced_drag), Some(0));
            let before = more.read_with(cx, |m, _| m.advanced_draft.as_ref().unwrap().values);
            let count = events.borrow().len();
            match interruption {
                0 => cx.simulate_mouse_move(slider.bottom_right(), None, Default::default()),
                1 => cx.simulate_event(gpui::MouseExitEvent {
                    position: slider.bottom_right(),
                    pressed_button: None,
                    modifiers: Default::default(),
                }),
                2 => cx.deactivate_window(),
                3 => cx.simulate_mouse_down(
                    point(px(5.), px(5.)),
                    MouseButton::Right,
                    Default::default(),
                ),
                _ => cx.simulate_event(gpui::MouseExitEvent {
                    position: slider.bottom_right(),
                    pressed_button: Some(MouseButton::Left),
                    modifiers: Default::default(),
                }),
            }
            assert!(
                more.read_with(cx, |m, _| m.advanced_drag.is_none()),
                "interruption {interruption} cancels the initiating gesture"
            );
            cx.update(|window, _| window.activate_window());
            cx.run_until_parked();
            cx.simulate_mouse_down(point(px(5.), px(5.)), MouseButton::Left, Default::default());
            cx.simulate_mouse_move(slider.bottom_right(), MouseButton::Left, Default::default());
            cx.simulate_mouse_up(slider.bottom_right(), MouseButton::Left, Default::default());
            assert_eq!(
                events.borrow().len(),
                count,
                "unrelated gesture emits no stale slider work"
            );
            assert_eq!(
                more.read_with(cx, |m, _| m.advanced_draft.as_ref().unwrap().values),
                before
            );
        }
    }

    #[test]
    fn source_fixture_drives_actual_painter_track_handle_ticks_and_roles() {
        use crate::design::{palette::Palette, theme::ThemeMode};
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/advanced_screen.json"))
                .unwrap();
        let metric = |key| fixture["slider"][key].as_f64().unwrap() as f32;
        for palette in Palette::ALL {
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                let scheme = ThemeScheme::new(palette, mode);
                let primary = rgba(scheme.color(ThemeRole::Primary).to_rgba());
                let inactive = rgba(scheme.color(ThemeRole::SecondaryContainer).to_rgba());
                for pressed in [false, true] {
                    let parts = slider_parts(
                        Bounds::new(point(px(0.), px(0.)), size(px(300.), px(48.))),
                        0.5,
                        0,
                        pressed,
                        primary,
                        inactive,
                    );
                    let thumb = parts.last().unwrap();
                    assert_eq!(f32::from(thumb.bounds.size.height), metric("thumb_height"));
                    assert_eq!(
                        f32::from(thumb.bounds.size.width),
                        metric(if pressed {
                            "pressed_thumb_width"
                        } else {
                            "thumb_width"
                        })
                    );
                    assert_eq!(thumb.background, primary.into());
                    assert_eq!(
                        f32::from(parts[0].bounds.size.height),
                        metric("track_height")
                    );
                    assert_eq!(
                        f32::from(parts[1].bounds.size.height),
                        metric("track_height")
                    );
                    assert_eq!(parts[0].background, primary.into());
                    assert_eq!(parts[1].background, inactive.into());
                    assert_eq!(
                        f32::from(thumb.bounds.left() - parts[0].bounds.right()),
                        metric("thumb_track_gap")
                    );
                    assert_eq!(
                        f32::from(parts[0].corner_radii.top_right),
                        metric("inside_corner")
                    );
                    assert_eq!(
                        parts[2].bounds.size,
                        size(px(metric("stop_size")), px(metric("stop_size")))
                    );
                    let discrete = slider_parts(
                        Bounds::new(point(px(0.), px(0.)), size(px(300.), px(48.))),
                        0.,
                        8,
                        pressed,
                        primary,
                        inactive,
                    );
                    assert_eq!(
                        discrete.len(),
                        3 + metric(if pressed {
                            "pressed_ticks_at_8_thread_min"
                        } else {
                            "ticks_at_8_thread_min"
                        }) as usize,
                        "inactive track plus visible ticks plus stop plus handle"
                    );
                }
            }
        }
    }

    #[gpui::test]
    fn every_slider_pointer_drag_clamps_outside_and_keyboard_has_no_keyup_duplicate(
        cx: &mut gpui::TestAppContext,
    ) {
        use std::{cell::RefCell, rc::Rc};
        let (more, cx) = cx.add_window_view(|_, cx| {
            More::new(
                crate::preferences::VoicePreference::Feminine,
                None,
                None,
                cx,
            )
        });
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.update(|window, cx| {
            more.update(cx, |m, cx| {
                m.advanced_saved(
                    AdvancedSettings::defaults_for_processors(8),
                    8,
                    false,
                    None,
                    cx,
                );
                super::super::more::tests::open_advanced(m, window, cx);
            })
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let events = events.clone();
            cx.subscribe(&more, move |_, event: &AdvancedRequested, _| {
                events.borrow_mut().push(event.0)
            })
        });
        cx.run_until_parked();
        for (field, id) in IDS.into_iter().enumerate() {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_mouse_down(bounds.center(), MouseButton::Left, Default::default());
            let left = point(bounds.left() - px(200.), bounds.top() - px(100.));
            cx.simulate_mouse_move(left, MouseButton::Left, Default::default());
            assert_eq!(
                more.read_with(cx, |m, _| m.advanced_draft.as_ref().unwrap().values[field]),
                range(field, 8).0
            );
            let right = point(bounds.right() + px(200.), bounds.bottom() + px(100.));
            cx.simulate_mouse_move(right, MouseButton::Left, Default::default());
            cx.simulate_mouse_up(right, MouseButton::Left, Default::default());
            assert_eq!(
                more.read_with(cx, |m, _| m.advanced_draft.as_ref().unwrap().values[field]),
                range(field, 8).1
            );
            assert!(more.read_with(cx, |m, _| m.advanced_drag.is_none()));
            let count = events.borrow().len();
            cx.simulate_keystrokes("home");
            assert_eq!(
                events.borrow().len(),
                count + 1,
                "one update per home press"
            );
            if field == 4 {
                cx.simulate_keystrokes("right");
                assert_eq!(
                    more.read_with(cx, |m, _| m.advanced_draft.as_ref().unwrap().values[4]),
                    21.,
                    "integer sample rate arrows must not stall on a subunit increment"
                );
            }
        }
        for (index, id) in [(3, "advanced-dots"), (2, "advanced-curve")] {
            let bounds = cx.debug_bounds(id).unwrap();
            let count = events.borrow().len();
            cx.simulate_click(bounds.center(), Default::default());
            assert_eq!(events.borrow().len(), count + 1);
            assert!(cx.update(|window, cx| more.read(cx).focus[index].is_focused(window)));
        }
        cx.update(|window, cx| more.read(cx).focus[1].focus(window));
        let count = events.borrow().len();
        cx.simulate_keystrokes("enter");
        assert_eq!(
            events.borrow().len(),
            count + 1,
            "reset keyup does not duplicate reset"
        );
        cx.update(|_, cx| {
            more.update(cx, |m, _| {
                m.thread_cap = 1;
                m.advanced_draft = Some(Draft::new(AdvancedSettings::defaults_for_processors(1)));
            })
        });
        cx.run_until_parked();
        let bounds = cx.debug_bounds("advanced-threads").unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.update(|window, cx| more.read(cx).focus[9].focus(window));
        cx.simulate_keystrokes("home end left right");
        assert_eq!(
            more.read_with(cx, |m, _| m.advanced_draft.as_ref().unwrap().values[5]),
            1.
        );
    }

    #[gpui::test]
    fn source_fixture_geometry_and_incoming_tab_reveal(cx: &mut gpui::TestAppContext) {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/advanced_screen.json"))
                .unwrap();
        assert_eq!(fixture["labels"], serde_json::json!(LABELS));
        let draft = Draft::new(AdvancedSettings::defaults_for_processors(8));
        for field in 0..6 {
            let expected = &fixture["ranges_at_8_processors"][field];
            assert_eq!(
                range(field, 8),
                (
                    expected[0].as_f64().unwrap() as f32,
                    expected[1].as_f64().unwrap() as f32
                )
            );
            assert_eq!(
                draft.label(field),
                fixture["value_labels"][field].as_str().unwrap()
            );
        }
        let (more, cx) = cx.add_window_view(|_, cx| {
            More::new(
                crate::preferences::VoicePreference::Feminine,
                None,
                None,
                cx,
            )
        });
        cx.simulate_resize(size(px(640.), px(1000.)));
        cx.update(|window, cx| {
            more.update(cx, |more, cx| {
                more.advanced_saved(
                    AdvancedSettings::defaults_for_processors(8),
                    8,
                    false,
                    None,
                    cx,
                );
                super::super::more::tests::open_advanced(more, window, cx);
            })
        });
        cx.run_until_parked();
        let reset = cx.debug_bounds("advanced-reset").unwrap();
        assert_eq!(
            f32::from(reset.size.height),
            fixture["reset"]["touch_height"].as_f64().unwrap() as f32
        );
        let curve = cx.debug_bounds("advanced-curve").unwrap();
        let dots = cx.debug_bounds("advanced-dots").unwrap();
        let minimum = cx.debug_bounds("advanced-min").unwrap();
        let maximum = cx.debug_bounds("advanced-max").unwrap();
        let gap = cx.debug_bounds("advanced-gap").unwrap();
        let rate = cx.debug_bounds("advanced-rate").unwrap();
        let dp = |value: &serde_json::Value| px(value.as_f64().unwrap() as f32);
        let padding = dp(&fixture["segments"]["padding"]);
        let body_line = dp(&fixture["typography"]["threshold_line_height"]);
        assert_eq!(
            curve.top() - reset.bottom(),
            dp(&fixture["group_gaps"][1]) + padding
        );
        assert_eq!(dots.left() - curve.right(), dp(&fixture["segments"]["gap"]));
        assert_eq!(curve.size.height, dp(&fixture["segments"]["height"]));
        assert_eq!(
            minimum.top() - curve.bottom(),
            padding + dp(&fixture["group_gaps"][2]) + body_line
        );
        assert_eq!(maximum.top() - minimum.bottom(), body_line);
        assert_eq!(
            rate.top() - gap.bottom(),
            dp(&fixture["group_gaps"][3])
                + dp(&fixture["typography"]["group_line_height"])
                + dp(&fixture["group_gaps"][4])
                + body_line
        );
        cx.simulate_resize(size(px(320.), px(350.)));
        cx.run_until_parked();
        for id in ["advanced-reset", "advanced-curve", "advanced-dots"]
            .into_iter()
            .chain(IDS)
        {
            cx.simulate_keystrokes("tab");
            let viewport = cx.debug_bounds("more-scroll").unwrap();
            let bounds = cx.debug_bounds(id).unwrap();
            assert!(
                bounds.top() >= viewport.top() && bounds.bottom() <= viewport.bottom(),
                "{id} is revealed on incoming tab: {bounds:?} in {viewport:?}"
            );
        }
        for id in IDS[..5].iter().rev().copied().chain([
            "advanced-dots",
            "advanced-curve",
            "advanced-reset",
            "more-back",
        ]) {
            cx.simulate_keystrokes("shift-tab");
            let viewport = cx.debug_bounds("more-scroll").unwrap();
            let bounds = cx.debug_bounds(id).unwrap();
            assert!(
                bounds.top() >= viewport.top() && bounds.bottom() <= viewport.bottom(),
                "reverse tab reveals {id}"
            );
        }
    }

    #[test]
    fn pending_is_bounded_latest_per_field_with_reset_barrier() {
        let mut pending = Pending::default();
        for n in 0..10_000 {
            pending.push(U::MinF0(n as f32));
            pending.push(U::MaxF0(n as f32));
            assert!(pending.len() <= 2);
        }
        pending.push(U::ChartStyle(PitchChartStyle::Dots));
        pending.push(U::Reset);
        pending.push(U::MaxF0(50.));
        assert_eq!(pending.pop(), Some(U::ChartStyle(PitchChartStyle::Dots)));
        assert_eq!(pending.pop(), Some(U::Reset));
        assert_eq!(pending.pop(), Some(U::MaxF0(50.)));
        assert_eq!(pending.pop(), None);
        for n in 0..10_000 {
            pending.push(U::MinF0(n as f32));
            pending.push(U::ChartStyle(PitchChartStyle::Dots));
            pending.push(U::Reset);
            pending.push(U::F0Rate(n));
            pending.push(U::Confidence(0.9));
            pending.restore(U::MaxF0(350.));
            assert!(pending.len() <= 4);
        }
        assert_eq!(pending.pop(), Some(U::ChartStyle(PitchChartStyle::Dots)));
        assert_eq!(pending.pop(), Some(U::Reset));
        assert_eq!(pending.pop(), Some(U::F0Rate(9999)));
        assert_eq!(pending.pop(), Some(U::Confidence(0.9)));
        assert_eq!(pending.pop(), None);
    }

    #[test]
    fn raw_draft_does_not_normalize_maximum_or_couple_limits() {
        let mut draft = Draft::new(crate::advanced::AdvancedSettings::defaults_for_processors(
            8,
        ));
        assert_eq!(draft.set(1, 50., 8), Some(U::MaxF0(50.)));
        assert_eq!(draft.values[1], 50.);
        assert_eq!(draft.set(0, 980., 8), Some(U::MinF0(980.)));
        assert_eq!(draft.values[1], 50.);
        assert_eq!(draft.set(5, 8., 1), Some(U::Threads(1)));
        assert_eq!(fraction(1., 1., 1.), 0.);
        assert_eq!(value_at(-100., 100., 50., 980.), 50.);
        assert_eq!(value_at(500., 100., 50., 980.), 980.);
        assert_eq!(draft.set(3, 0.5, 8), Some(U::GapMs(525)));
    }
}
