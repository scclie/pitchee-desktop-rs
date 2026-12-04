use crate::{
    design::{
        palette::Palette,
        theme::{ThemeRole, ThemeScheme},
        typography::*,
    },
    navigation::appearance_mode,
    preferences::VoicePreference,
};
use gpui::{
    Context, EventEmitter, FocusHandle, FontWeight, KeyDownEvent, Render, ScrollHandle,
    Subscription, Window, div, prelude::*, px, rgba,
};

pub const TITLE: &str = "Help Us Get to Know You Better";
pub const SUBTITLE: &str = "Pick a direction to explore. You can change this anytime.";
pub const PROMPT: &str = "What kind of voice are you aiming for?";
pub const FINISH: &str = "Finish Setup";
pub const CHOICES: [(&str, &str); 2] = [
    ("Masculine-Leaning Voice", "Explore a lower, fuller sound"),
    ("Feminine-Leaning Voice", "Explore a brighter, softer sound"),
];

pub struct FinishSetup(pub VoicePreference);

pub struct Onboarding {
    palette: Palette,
    selected: Option<VoicePreference>,
    saving: bool,
    error: Option<String>,
    root_focus: FocusHandle,
    focus: [FocusHandle; 3],
    scroll: ScrollHandle,
    _appearance: Subscription,
}

impl EventEmitter<FinishSetup> for Onboarding {}

impl Onboarding {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root_focus = cx.focus_handle().tab_index(-1).tab_stop(false);
        root_focus.focus(window);
        Self {
            palette: Palette::default(),
            selected: None,
            saving: false,
            error: None,
            root_focus,
            focus: std::array::from_fn(|index| {
                cx.focus_handle().tab_index(index as isize).tab_stop(true)
            }),
            scroll: ScrollHandle::new(),
            _appearance: cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        }
    }

    pub fn selected_preference(&self) -> Option<VoicePreference> {
        self.selected
    }

    pub fn palette(&self) -> Palette {
        self.palette
    }

    pub(crate) fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    pub(crate) fn set_saving(&mut self, saving: bool, cx: &mut Context<Self>) {
        self.saving = saving;
        self.error = None;
        cx.notify();
    }

    pub(crate) fn save_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.saving = false;
        self.error = Some(error);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.selected = Some(VoicePreference::ALL[index]);
        self.focus[index].focus(window);
        self.scroll.scroll_to_item(4 + index);
        cx.notify();
    }

    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        if let Some(selected) = self.selected {
            self.focus[2].focus(window);
            self.set_saving(true, cx);
            cx.emit(FinishSetup(selected));
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.focus.iter().position(|focus| focus.is_focused(window));
        let key = event.keystroke.key.as_str();
        match key {
            "tab" => {
                if !self.saving {
                    let count = if self.selected.is_some() { 3 } else { 2 };
                    let next = match (focused, event.keystroke.modifiers.shift) {
                        (Some(index), true) => (index + count - 1) % count,
                        (Some(index), false) => (index + 1) % count,
                        (None, true) => count - 1,
                        (None, false) => 0,
                    };
                    self.focus[next].focus(window);
                    if next < 2 {
                        self.scroll.scroll_to_item(4 + next);
                    }
                }
            }
            "up" | "down" | "left" | "right"
                if focused.is_some_and(|index| index < 2) && !event.is_held =>
            {
                self.select(1 - focused.unwrap(), window, cx);
            }
            "enter" | "space" if !event.is_held => match focused {
                Some(index @ 0..=1) => self.select(index, window, cx),
                Some(2) => self.finish(window, cx),
                _ => return,
            },
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

fn text(content: &'static str, style: TypeStyle, bold: bool) -> gpui::Div {
    div()
        .text_size(px(f32::from(style.font_size_sp)))
        .line_height(px(f32::from(style.line_height_sp)))
        .font_weight(if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        })
        .child(super::onboarding_text::OnboardingText(
            content,
            style.letter_spacing_sp as f32,
        ))
}

impl Render for Onboarding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = ThemeScheme::new(self.palette, appearance_mode(window.appearance()));
        let color = |role| rgba(scheme.color(role).to_rgba());
        let mut body = div()
            .id("onboarding-body")
            .debug_selector(|| "onboarding-body".into())
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(24.))
            .flex()
            .flex_col()
            .child(div().h(px(20.)).flex_none())
            .child(
                text(TITLE, HEADLINE_LARGE, true)
                    .id("onboarding-title")
                    .debug_selector(|| "onboarding-title".into())
                    .text_color(color(ThemeRole::OnSurface))
                    .flex_none(),
            )
            .child(
                text(SUBTITLE, BODY_LARGE, false)
                    .id("onboarding-subtitle")
                    .debug_selector(|| "onboarding-subtitle".into())
                    .mt(px(2.))
                    .text_color(color(ThemeRole::OnSurfaceVariant))
                    .flex_none(),
            )
            .child(
                text(PROMPT, TITLE_LARGE, true)
                    .id("onboarding-prompt")
                    .debug_selector(|| "onboarding-prompt".into())
                    .mt(px(34.))
                    .mb(px(14.))
                    .flex_none(),
            );
        for (index, option) in VoicePreference::ALL.into_iter().enumerate() {
            let selected = self.selected == Some(option);
            let radio_color = color(if selected {
                ThemeRole::Primary
            } else {
                ThemeRole::OnSurfaceVariant
            });
            let mut radio = div()
                .size(px(20.))
                .rounded_full()
                .border_2()
                .border_color(radio_color)
                .flex()
                .items_center()
                .justify_center();
            if selected {
                radio = radio.child(div().size(px(10.)).rounded_full().bg(radio_color));
            }
            let card = div()
                .id(option.raw_value())
                .debug_selector(move || option.raw_value().into())
                .track_focus(&self.focus[index])
                .w_full()
                .flex_none()
                .flex()
                .items_center()
                .rounded(px(16.))
                .px(px(14.))
                .py(px(12.))
                .mb(px(12.))
                .bg(color(if selected {
                    ThemeRole::PrimaryContainer
                } else {
                    ThemeRole::SurfaceContainerLow
                }))
                .border_2()
                .border_color(if self.focus[index].is_focused(window) {
                    color(ThemeRole::Primary)
                } else {
                    rgba(0)
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.select(index, window, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(text(CHOICES[index].0, TITLE_MEDIUM, true).text_color(color(
                            if selected {
                                ThemeRole::OnPrimaryContainer
                            } else {
                                ThemeRole::OnSurface
                            },
                        )))
                        .child(
                            text(CHOICES[index].1, BODY_MEDIUM, false)
                                .mt(px(3.))
                                .text_color(color(ThemeRole::OnSurfaceVariant)),
                        ),
                )
                // the radio shares the card hit target so one pointer activation has one handler
                .child(
                    div()
                        .id(("radio", index))
                        .debug_selector(move || format!("radio-{}", option.raw_value()))
                        .size(px(48.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(radio),
                );
            body = body.child(card);
        }
        body = body.child(div().h(px(16.)).flex_none());
        if let Some(error) = &self.error {
            body = body.child(
                div()
                    .id("save-error")
                    .debug_selector(|| "save-error".into())
                    .flex_none()
                    .text_color(color(ThemeRole::Error))
                    .child(format!("could not save voice preference: {error}")),
            );
        }
        if self.saving {
            body = body.child(div().flex_none().child("saving voice preference"));
        }
        let enabled = self.selected.is_some() && !self.saving;
        let mut background = color(if enabled {
            ThemeRole::Primary
        } else {
            ThemeRole::OnSurface
        });
        let mut foreground = color(if enabled {
            ThemeRole::OnPrimary
        } else {
            ThemeRole::OnSurfaceVariant
        });
        if !enabled {
            background.a = 0.1;
            foreground.a = 0.38;
        }
        let mut finish = div()
            .id("finish-setup")
            .debug_selector(|| "finish-setup".into())
            .w_full()
            .h(px(56.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(16.))
            .bg(background)
            .text_color(foreground)
            .border_2()
            .border_color(if self.focus[2].is_focused(window) {
                color(ThemeRole::Primary)
            } else {
                rgba(0)
            })
            .child(text(FINISH, TITLE_MEDIUM, true));
        if enabled {
            finish = finish
                .track_focus(&self.focus[2])
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| this.finish(window, cx)));
        } else if self.saving {
            // keep the focused finish node mounted while the write is pending
            finish = finish.track_focus(&self.focus[2]);
        }
        div()
            .id("onboarding")
            .track_focus(&self.root_focus)
            .size_full()
            .flex()
            .flex_col()
            .font_family(super::shell_text::FONT_FAMILY)
            .bg(color(ThemeRole::Background))
            .text_color(color(ThemeRole::OnBackground))
            .on_key_down(cx.listener(Self::key))
            .child(
                div()
                    .px(px(24.))
                    .py(px(18.))
                    .flex_none()
                    .child(text("PITCHEE", TITLE_MEDIUM, false).font_weight(FontWeight::BLACK)),
            )
            .child(body)
            .child(
                div()
                    .px(px(24.))
                    .py(px(18.))
                    .w_full()
                    .flex_none()
                    .child(finish),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, size};

    #[gpui::test]
    fn keyboard_selection_disabled_finish_and_pending_retry(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Onboarding::new);
        cx.simulate_resize(size(px(320.), px(360.)));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.selected), None);
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(view.read_with(cx, |view, _| view.selected), None);
        cx.simulate_keystrokes("tab space");
        assert_eq!(
            view.read_with(cx, |view, _| view.selected),
            Some(VoicePreference::Masculine)
        );
        cx.simulate_keystrokes("down left right up down");
        assert_eq!(
            view.read_with(cx, |view, _| view.selected),
            Some(VoicePreference::Feminine)
        );
        assert!(cx.update(|window, cx| view.read(cx).focus[1].is_focused(window)));
        cx.simulate_keystrokes("tab");
        assert!(cx.update(|window, cx| view.read(cx).focus[2].is_focused(window)));
        let finish = cx.debug_bounds("finish-setup").unwrap();
        assert_eq!(finish.size.height, px(56.));
        assert_eq!(finish.bottom(), px(342.));
        assert!(finish.left() >= px(0.) && finish.right() <= px(320.));
        view.update(cx, |view, cx| view.set_saving(true, cx));
        cx.simulate_keystrokes("shift-tab space");
        assert_eq!(
            view.read_with(cx, |view, _| view.selected),
            Some(VoicePreference::Feminine)
        );
        view.update(cx, |view, cx| view.save_failed("save failed".into(), cx));
        assert_eq!(
            view.read_with(cx, |view, _| view.selected),
            Some(VoicePreference::Feminine)
        );
        assert!(cx.update(|window, cx| view.read(cx).focus[2].is_focused(window)));
    }

    #[gpui::test]
    fn actual_pointer_cards_and_radio_share_one_activation(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Onboarding::new);
        cx.simulate_resize(size(px(640.), px(720.)));
        cx.run_until_parked();
        let disabled_finish = cx.debug_bounds("finish-setup").unwrap();
        cx.simulate_click(disabled_finish.center(), Default::default());
        assert_eq!(view.read_with(cx, |view, _| view.selected), None);
        assert!(!view.read_with(cx, |view, _| view.saving));
        for (id, expected) in [
            ("masculine", VoicePreference::Masculine),
            ("radio-feminine", VoicePreference::Feminine),
        ] {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Default::default());
            assert_eq!(view.read_with(cx, |view, _| view.selected), Some(expected));
        }
        let finishes = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = finishes.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, _: &FinishSetup, _| {
                count.set(count.get() + 1)
            })
        });
        let finish = cx.debug_bounds("finish-setup").unwrap();
        cx.simulate_click(finish.center(), Default::default());
        cx.simulate_click(finish.center(), Default::default());
        cx.simulate_keystrokes("enter space");
        assert_eq!(finishes.get(), 1);
        assert!(view.read_with(cx, |view, _| view.saving));
    }

    #[gpui::test]
    fn narrow_focus_scrolls_cards_into_body_without_moving_finish(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Onboarding::new);
        cx.simulate_resize(size(px(280.), px(300.)));
        cx.run_until_parked();
        let finish = cx.debug_bounds("finish-setup").unwrap();
        cx.simulate_keystrokes("tab down space");
        cx.run_until_parked();
        let card = cx.debug_bounds("feminine").unwrap();
        let body = cx.debug_bounds("onboarding-body").unwrap();
        assert!(card.bottom() <= body.bottom());
        assert!(card.top() >= body.top());
        assert_eq!(cx.debug_bounds("finish-setup").unwrap(), finish);
        assert_eq!(
            view.read_with(cx, |view, _| view.selected),
            Some(VoicePreference::Feminine)
        );
    }

    #[gpui::test]
    fn source_fixture_geometry_reaches_rendered_layout(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(Onboarding::new);
        cx.simulate_resize(size(px(800.), px(720.)));
        cx.run_until_parked();
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/android_onboarding.json"))
                .unwrap();
        let dp = |name: &str| px(fixture["layout_dp"][name].as_f64().unwrap() as f32);
        let title = cx.debug_bounds("onboarding-title").unwrap();
        let subtitle = cx.debug_bounds("onboarding-subtitle").unwrap();
        let prompt = cx.debug_bounds("onboarding-prompt").unwrap();
        let masculine = cx.debug_bounds("masculine").unwrap();
        let feminine = cx.debug_bounds("feminine").unwrap();
        let finish = cx.debug_bounds("finish-setup").unwrap();
        assert_eq!(title.left(), dp("body_horizontal"));
        assert_eq!(
            title.top(),
            dp("header_vertical") * 2 + px(24.) + dp("pretitle")
        );
        assert_eq!(subtitle.top() - title.bottom(), dp("subtitle_top"));
        assert_eq!(prompt.top() - subtitle.bottom(), dp("prompt_top"));
        assert_eq!(
            masculine.top() - subtitle.bottom(),
            dp("prompt_top") + px(28.) + dp("prompt_bottom")
        );
        assert_eq!(feminine.top() - masculine.bottom(), dp("card_gap"));
        let radio_height = px(fixture["material3"]["minimum_interactive_dp"]
            .as_f64()
            .unwrap() as f32);
        assert_eq!(
            masculine.size.height,
            radio_height + dp("card_vertical") * 2
        );
        assert_eq!(finish.left(), dp("finish_horizontal"));
        assert_eq!(finish.size.height, dp("finish_height"));
        assert_eq!(px(720.) - finish.bottom(), dp("finish_vertical"));
    }
}
