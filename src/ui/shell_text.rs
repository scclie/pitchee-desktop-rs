use crate::design::typography::{LABEL_MEDIUM, TypeStyle};
use gpui::{Hsla, LineLayout, ShapedLine, TextStyle, Window, canvas, prelude::*, px};
use std::sync::Arc;

// gpui resolves literal family names rather than css generic family aliases
pub(super) const FONT_FAMILY: &str = "DejaVu Sans";

fn base_line(text: &'static str, style: TypeStyle, color: Hsla, window: &Window) -> ShapedLine {
    let text_style = TextStyle {
        font_family: FONT_FAMILY.into(),
        font_weight: gpui::FontWeight(f32::from(style.weight)),
        color,
        ..Default::default()
    };
    window.text_system().shape_line(
        text.into(),
        px(f32::from(style.font_size_sp)),
        &[text_style.to_run(text.len())],
        None,
    )
}

fn tracked_line(text: &'static str, style: TypeStyle, color: Hsla, window: &Window) -> ShapedLine {
    let mut line = base_line(text, style, color, window);
    let tracking = style.letter_spacing_sp as f32;
    let mut runs = line.runs.clone();
    // these fixed english labels are ascii so byte offsets are character offsets
    // retain the shaper's kerning and glyph choices when adding source tracking
    for glyph in runs.iter_mut().flat_map(|run| &mut run.glyphs) {
        glyph.position.x += px((glyph.index as f32 + 0.5) * tracking);
    }
    *line = Arc::new(LineLayout {
        font_size: line.font_size,
        width: line.width + px(text.len() as f32 * tracking),
        ascent: line.ascent,
        descent: line.descent,
        runs,
        len: line.len(),
    });
    line
}

pub(super) fn label(text: &'static str, color: Hsla, window: &Window) -> impl IntoElement {
    let line = tracked_line(text, LABEL_MEDIUM, color, window);
    let width = line.width;
    let height = px(f32::from(LABEL_MEDIUM.line_height_sp));
    canvas(
        move |_, _, _| line,
        move |bounds, line, window, cx| {
            line.paint(bounds.origin, height, window, cx)
                .expect("failed to paint navigation label");
        },
    )
    .w(width)
    .h(height)
    .flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, black};

    #[gpui::test]
    fn label_medium_tracking_preserves_shaping_and_adds_half_space_at_edges(
        cx: &mut TestAppContext,
    ) {
        let cx = cx.add_empty_window();
        cx.update(|window, _| {
            let plain = base_line("Dashboard", LABEL_MEDIUM, black(), window);
            let tracked = tracked_line("Dashboard", LABEL_MEDIUM, black(), window);
            assert_eq!(tracked.width - plain.width, px(4.5));
            for (plain, tracked) in plain
                .runs
                .iter()
                .flat_map(|run| &run.glyphs)
                .zip(tracked.runs.iter().flat_map(|run| &run.glyphs))
            {
                assert_eq!(tracked.id, plain.id);
                assert_eq!(
                    tracked.position.x - plain.position.x,
                    px(plain.index as f32 * 0.5 + 0.25)
                );
            }
        });
    }
}
