use super::analysis::Analysis;
use crate::design::theme::{ThemeRole, ThemeScheme};
use gpui::{
    Context, Div, KeyDownEvent, Pixels, TextAlign, Window, WrappedLine, canvas, div, point,
    prelude::*, px, rgba,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
pub(super) struct Pager {
    text: String,
    width: Pixels,
    pages: Vec<String>,
    index: usize,
}

fn paginate(text: &str, mut visible_end: impl FnMut(&str) -> usize) -> Vec<String> {
    if text.trim().is_empty() {
        return vec![text.to_owned()];
    }
    let mut remaining = text;
    let mut pages = Vec::new();
    while !remaining.is_empty() {
        let measured = visible_end(remaining).min(remaining.len());
        let end = if measured == remaining.len() {
            measured
        } else {
            let grapheme_end = remaining
                .grapheme_indices(true)
                .map(|(index, _)| index)
                .take_while(|index| *index <= measured)
                .last()
                .unwrap_or(0);
            remaining
                .split_word_bound_indices()
                .map(|(index, _)| index)
                .take_while(|index| *index <= grapheme_end)
                .last()
                .filter(|index| *index > 0)
                .unwrap_or(grapheme_end)
        };
        let end = if end == 0 {
            remaining.graphemes(true).next().unwrap().len()
        } else {
            end
        };
        pages.push(remaining[..end].trim_end().to_owned());
        remaining = remaining[end..].trim_start();
    }
    pages
}

fn shape(text: &str, width: Pixels, window: &Window) -> Vec<WrappedLine> {
    let style = window.text_style();
    window
        .text_system()
        .shape_text(
            text.to_owned().into(),
            px(14.),
            &[style.to_run(text.len())],
            Some(width.max(px(1.))),
            None,
        )
        .unwrap_or_default()
        .into_vec()
}

fn measured_pages(text: &str, width: Pixels, window: &Window) -> Vec<String> {
    if width <= px(0.) {
        return vec![text.to_owned()];
    }
    paginate(text, |remaining| {
        let mut rows = 0;
        let mut start = 0;
        for line in shape(remaining, width, window) {
            for boundary in line.wrap_boundaries() {
                rows += 1;
                if rows == 3 {
                    return start + line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix].index;
                }
            }
            rows += 1;
            if rows == 3 {
                return (start + line.len()).min(remaining.len());
            }
            start += line.len() + 1;
        }
        remaining.len()
    })
}

impl Analysis {
    pub(super) fn reading_passage(
        &self,
        scheme: &ThemeScheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let entity = cx.entity();
        let color = rgba(scheme.color(ThemeRole::OnSurface).to_rgba());
        div()
            .id("reading-passage")
            .debug_selector(|| "reading-passage".to_owned())
            .track_focus(&self.passage_focus)
            .w_full()
            .h(px(72.))
            .flex_none()
            .overflow_hidden()
            .cursor_pointer()
            .text_size(px(14.))
            .text_color(color)
            .when(self.passage_focus.is_focused(window), |view| {
                view.border_1()
                    .border_color(rgba(scheme.color(ThemeRole::Primary).to_rgba()))
            })
            .on_click(cx.listener(|view, event, window, cx| {
                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                    view.passage_focus.focus(window);
                    view.next_passage_page(cx);
                }
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "enter" | "space" if !event.is_held => view.next_passage_page(cx),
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
            }))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        entity.update(cx, |view, _| {
                            let text = view.passages.active(None).text;
                            let pager = &mut view.passage_pager;
                            if pager.text != text
                                || pager.width != bounds.size.width
                                || pager.pages.is_empty()
                            {
                                if pager.text != text {
                                    pager.index = 0;
                                }
                                pager.pages = measured_pages(text, bounds.size.width, window);
                                pager.index = pager.index.min(pager.pages.len() - 1);
                                pager.text = text.to_owned();
                                pager.width = bounds.size.width;
                            }
                            shape(&pager.pages[pager.index], bounds.size.width, window)
                        })
                    },
                    move |bounds, lines, window, cx| {
                        let height = lines
                            .iter()
                            .map(|line| line.wrap_boundaries().len() + 1)
                            .sum::<usize>() as f32
                            * 20.;
                        let mut origin = bounds.origin
                            + point(px(0.), ((bounds.size.height - px(height)) / 2.).max(px(0.)));
                        for line in lines {
                            let _ = line.paint(origin, px(20.), TextAlign::Left, None, window, cx);
                            origin.y += px(20.) * (line.wrap_boundaries().len() + 1) as f32;
                        }
                    },
                )
                .size_full(),
            )
    }

    fn next_passage_page(&mut self, cx: &mut Context<Self>) {
        if self.passage_pager.pages.len() > 1 {
            self.passage_pager.index =
                (self.passage_pager.index + 1) % self.passage_pager.pages.len();
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagination_keeps_words_and_all_nonwhitespace_text() {
        let pages = paginate("one two three four five", |text| text.len().min(9));
        assert_eq!(pages, ["one two", "three", "four five"]);
        assert_eq!(paginate("   ", |_| 0), ["   "]);
        assert_eq!(paginate("", |_| 0), [""]);
    }

    #[test]
    fn tiny_layouts_advance_by_grapheme_without_losing_unicode() {
        for text in ["é界👩‍🔬e\u{301}", "abcdefgh", "你好世界", "a\nb\n\nc"] {
            let pages = paginate(text, |_| 1);
            assert!(pages.iter().all(|page| !page.is_empty()));
            assert_eq!(pages.concat(), text.split_whitespace().collect::<String>());
        }
        assert_eq!(paginate("👩‍🔬e\u{301}", |_| 0), ["👩‍🔬", "e\u{301}"]);
    }

    #[gpui::test]
    fn passage_click_and_keyboard_cycle_without_starting_capture(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| Analysis::new(cx));
        cx.simulate_resize(gpui::size(px(420.), px(900.)));
        cx.run_until_parked();
        let count = view.update(cx, |view, _| {
            assert_eq!(view.passage_pager.index, 0);
            assert!(view.passage_pager.pages.len() > 1);
            view.passage_pager.pages.len()
        });
        let bounds = cx.debug_bounds("reading-passage").unwrap();
        assert_eq!(bounds.size.height, px(72.));
        cx.simulate_click(bounds.center(), Default::default());
        cx.run_until_parked();
        view.update(cx, |view, _| assert_eq!(view.passage_pager.index, 1));
        for _ in 1..count {
            cx.simulate_keystrokes("space");
            cx.run_until_parked();
        }
        view.update(cx, |view, _| {
            assert_eq!(view.passage_pager.index, 0);
            assert!(view.state.is_none());
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert_eq!(view.passage_pager.index, 1);
            view.passages.source = crate::passages::PassageSource::Custom;
            view.passages.custom_text = "hello 👩‍🔬".to_owned();
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert_eq!(view.passage_pager.pages, ["hello 👩‍🔬"]);
            assert_eq!(view.passage_pager.index, 0);
            assert_eq!(view.passages.custom_text, "hello 👩‍🔬");
            assert!(view.state.is_none());
        });
    }

    #[gpui::test]
    fn measured_pages_fit_three_lines_and_reflow_without_changing_text(
        cx: &mut gpui::TestAppContext,
    ) {
        let cx = cx.add_empty_window();
        cx.update(|window, _| {
            let text = crate::passages::OFFICIAL[0].text;
            let narrow = measured_pages(text, gpui::px(220.), window);
            let wide = measured_pages(text, gpui::px(700.), window);
            assert!(narrow.len() > wide.len());
            assert_eq!(narrow.join(" "), text);
            for page in narrow {
                assert!(
                    shape(&page, gpui::px(220.), window)
                        .iter()
                        .map(|line| line.wrap_boundaries().len() + 1)
                        .sum::<usize>()
                        <= 3
                );
            }
        });
    }
}
