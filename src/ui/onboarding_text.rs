use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, LineLayout, Pixels, ShapedLine, TextStyle, Window, point, px, size,
};
use std::{cell::RefCell, rc::Rc, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;

fn line(
    text: &str,
    spacing: f32,
    style: &TextStyle,
    font_size: Pixels,
    window: &Window,
) -> ShapedLine {
    let mut line = window.text_system().shape_line(
        text.to_owned().into(),
        font_size,
        &[style.to_run(text.len())],
        None,
    );
    let mut runs = line.runs.clone();
    let clusters: Vec<_> = text
        .grapheme_indices(true)
        .map(|(index, _)| index)
        .collect();
    // shaping indices are byte offsets, tracking belongs to visible clusters
    for glyph in runs.iter_mut().flat_map(|run| &mut run.glyphs) {
        let cluster = clusters
            .partition_point(|index| *index <= glyph.index)
            .saturating_sub(1);
        glyph.position.x += px((cluster as f32 + 0.5) * spacing);
    }
    *line = Arc::new(LineLayout {
        font_size: line.font_size,
        width: line.width + px(clusters.len() as f32 * spacing),
        ascent: line.ascent,
        descent: line.descent,
        runs,
        len: line.len(),
    });
    line
}

fn wrap(
    text: &str,
    spacing: f32,
    style: &TextStyle,
    font_size: Pixels,
    width: Option<Pixels>,
    window: &Window,
) -> Vec<ShapedLine> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = text.len();
        if let Some(width) = width {
            let mut last_space = None;
            let mut previous_end = start;
            for (offset, cluster) in text[start..].grapheme_indices(true) {
                let candidate_end = start + offset + cluster.len();
                if cluster == " " {
                    last_space = Some(start + offset);
                }
                if line(
                    &text[start..candidate_end],
                    spacing,
                    style,
                    font_size,
                    window,
                )
                .width
                    > width
                {
                    end = last_space.filter(|space| *space > start).unwrap_or(
                        if previous_end > start {
                            previous_end
                        } else {
                            candidate_end
                        },
                    );
                    break;
                }
                previous_end = candidate_end;
            }
        }
        lines.push(line(&text[start..end], spacing, style, font_size, window));
        start = end;
        while text.as_bytes().get(start) == Some(&b' ') {
            start += 1;
        }
    }
    lines
}

pub(super) struct OnboardingText<T = &'static str>(pub T, pub f32);

impl<T: AsRef<str> + Clone + 'static> IntoElement for OnboardingText<T> {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl<T: AsRef<str> + Clone + 'static> Element for OnboardingText<T> {
    type RequestLayoutState = (Rc<RefCell<Vec<ShapedLine>>>, Pixels);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let height = style
            .line_height
            .to_pixels(font_size.into(), window.rem_size());
        let lines = Rc::new(RefCell::new(Vec::new()));
        let state = lines.clone();
        let text = self.0.clone();
        let spacing = self.1;
        let layout = window.request_measured_layout(
            Default::default(),
            move |known, available, window, _| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                });
                let wrapped = wrap(text.as_ref(), spacing, &style, font_size, width, window);
                let measured = size(
                    wrapped
                        .iter()
                        .map(|line| line.width)
                        .max()
                        .unwrap_or_default(),
                    height * wrapped.len(),
                );
                *state.borrow_mut() = wrapped;
                measured
            },
        );
        (layout, (lines, height))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for (index, line) in state.0.borrow().iter().enumerate() {
            line.paint(
                bounds.origin + point(px(0.), state.1 * index),
                state.1,
                window,
                cx,
            )
            .expect("failed to paint onboarding text");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, TextStyle};

    #[gpui::test]
    fn unicode_titles_wrap_at_grapheme_boundaries_even_at_zero_width(cx: &mut TestAppContext) {
        use unicode_segmentation::UnicodeSegmentation;
        let cx = cx.add_empty_window();
        cx.update(|window, _| {
            let style = TextStyle::default();
            for title in ["Natural Voice: “Cis Male Voice”", "e\u{301}👩‍💻中文"] {
                let expected: Vec<_> = title.graphemes(true).filter(|text| *text != " ").collect();
                let lines = wrap(title, 0.1, &style, px(16.), Some(px(0.)), window);
                assert_eq!(lines.len(), expected.len());
            }
        });
    }

    #[gpui::test]
    fn tracking_keeps_glyphs_and_wraps_with_source_spacing(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|window, _| {
            let style = TextStyle::default();
            let plain = line("Finish Setup", 0., &style, px(16.), window);
            let tracked = line("Finish Setup", 0.15, &style, px(16.), window);
            assert!((f32::from(tracked.width - plain.width) - 1.8).abs() < 0.001);
            for (plain, tracked) in plain
                .runs
                .iter()
                .flat_map(|run| &run.glyphs)
                .zip(tracked.runs.iter().flat_map(|run| &run.glyphs))
            {
                assert_eq!(plain.id, tracked.id);
                assert!(
                    (f32::from(tracked.position.x - plain.position.x)
                        - (plain.index as f32 + 0.5) * 0.15)
                        .abs()
                        < 0.001
                );
            }
            let lines = wrap(
                "Explore a lower, fuller sound",
                0.25,
                &style,
                px(14.),
                Some(px(100.)),
                window,
            );
            assert!(lines.len() > 1);
            assert!(lines.iter().all(|line| line.width <= px(100.)));
        });
    }
}
