use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, Pixels, Point, Render,
    SharedString, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine, canvas, div, fill,
    point, prelude::*, px, rgba, size,
};
// native input registration follows gpui 0.2.2 examples/input.rs under apache-2.0
use crate::design::{
    palette::Palette,
    theme::{ThemeRole, ThemeScheme},
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Edited;
pub(super) struct TextInput {
    pub(super) focus: FocusHandle,
    pub(super) content: SharedString,
    pub(super) revision: u64,
    anchor: usize,
    cursor: usize,
    marked: Option<Range<usize>>,
    lines: Vec<(usize, Pixels, WrappedLine)>,
    bounds: Option<Bounds<Pixels>>,
    scroll: Pixels,
    reveal: bool,
    selecting: bool,
    hovered: bool,
    preferred_column: Option<Pixels>,
    pub(super) palette: Palette,
}

impl EventEmitter<Edited> for TextInput {}
impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextInput {
    pub(super) fn new(text: String, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_index(7).tab_stop(true),
            content: text.into(),
            revision: 0,
            anchor: 0,
            cursor: 0,
            marked: None,
            lines: Vec::new(),
            bounds: None,
            scroll: px(0.),
            reveal: true,
            selecting: false,
            hovered: false,
            preferred_column: None,
            palette: Palette::default(),
        }
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
    fn indicator_role(&self, window: &Window) -> ThemeRole {
        if self.focus.is_focused(window) {
            ThemeRole::Primary
        } else if self.hovered {
            ThemeRole::OnSurface
        } else {
            ThemeRole::OnSurfaceVariant
        }
    }
    fn snap(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .chain([self.content.len()])
            .take_while(|i| *i <= offset)
            .last()
            .unwrap_or(0)
    }
    fn previous(&self) -> usize {
        self.content
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .take_while(|i| *i < self.cursor)
            .last()
            .unwrap_or(0)
    }
    fn snap_forward(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i >= offset)
            .unwrap_or(self.content.len())
    }
    fn align_committed_selection(&mut self) {
        let selection = self.selection();
        if selection.is_empty() {
            self.cursor = self.snap_forward(self.cursor);
            self.anchor = self.cursor;
        } else {
            let start = self.snap(selection.start);
            let end = self.snap_forward(selection.end);
            if self.cursor < self.anchor {
                self.cursor = start;
                self.anchor = end;
            } else {
                self.anchor = start;
                self.cursor = end;
            }
        }
    }
    fn next(&self) -> usize {
        self.content
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i > self.cursor)
            .unwrap_or(self.content.len())
    }
    fn from_utf16(text: &str, offset: usize) -> usize {
        let mut count = 0;
        for (byte, ch) in text.char_indices() {
            if count >= offset {
                return byte;
            }
            count += ch.len_utf16();
        }
        text.len()
    }
    fn to_utf16(&self, byte: usize) -> usize {
        self.content[..byte].encode_utf16().count()
    }
    fn utf16_range(&self, range: Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }
    fn byte_range(&self, range: Range<usize>) -> Range<usize> {
        let start = Self::from_utf16(&self.content, range.start);
        let end = Self::from_utf16(&self.content, range.end);
        start.min(end)..start.max(end)
    }
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.preferred_column = None;
        self.revision += 1;
        self.reveal = true;
        cx.emit(Edited);
        cx.notify();
    }
    pub(super) fn normalize_saved(&mut self, revision: u64, text: &str, cx: &mut Context<Self>) {
        if self.revision == revision && self.content.as_ref() != text {
            self.content = text.to_owned().into();
            self.cursor = self.snap(self.cursor.min(self.content.len()));
            self.anchor = self.snap(self.anchor.min(self.content.len()));
            self.marked = None;
            self.preferred_column = None;
            self.reveal = true;
            cx.notify();
        }
    }
    fn position(&self, byte: usize) -> Point<Pixels> {
        for (start, y, line) in &self.lines {
            if byte >= *start && byte <= *start + line.len() {
                let local = byte - start;
                let mut wrap_start = 0;
                let mut row = 0;
                for boundary in line.wrap_boundaries() {
                    let index = line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix].index;
                    if index > local {
                        break;
                    }
                    wrap_start = index;
                    row += 1;
                }
                return point(
                    line.unwrapped_layout.x_for_index(local)
                        - line.unwrapped_layout.x_for_index(wrap_start),
                    *y + px(24.) * row as f32,
                );
            }
        }
        point(px(0.), px(0.))
    }
    fn index_at(&self, position: Point<Pixels>) -> usize {
        let mut local = position;
        if let Some(bounds) = self.bounds {
            local -= bounds.origin;
        }
        local.y += self.scroll;
        for (start, y, line) in &self.lines {
            let height = px(24.) * (line.wrap_boundaries().len() + 1) as f32;
            if local.y < *y + height {
                let result = line.closest_index_for_position(
                    point(local.x, (local.y - *y).max(px(0.))),
                    px(24.),
                );
                return self.snap(start + result.unwrap_or_else(|i| i));
            }
        }
        self.content.len()
    }
    fn move_to(&mut self, byte: usize, shift: bool, cx: &mut Context<Self>) {
        self.preferred_column = None;
        self.cursor = self.snap(byte);
        if !shift {
            self.anchor = self.cursor;
        }
        self.marked = None;
        self.align_committed_selection();
        self.reveal = true;
        cx.notify();
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if key == "tab" || key == "escape" || (key == "left" && mods.alt) {
            return;
        }
        if mods.control || mods.platform {
            match key {
                "a" => {
                    self.preferred_column = None;
                    self.anchor = 0;
                    self.cursor = self.content.len();
                }
                "c" | "x" => {
                    let range = self.selection();
                    if !range.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.content[range].to_owned(),
                        ));
                        if key == "x" {
                            self.replace_text_in_range(None, "", window, cx);
                        }
                    }
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.replace_text_in_range(None, &text, window, cx);
                    }
                }
                "home" => self.move_to(0, mods.shift, cx),
                "end" => self.move_to(self.content.len(), mods.shift, cx),
                _ => return,
            }
        } else {
            match key {
                "left" => self.move_to(
                    if !mods.shift && !self.selection().is_empty() {
                        self.selection().start
                    } else {
                        self.previous()
                    },
                    mods.shift,
                    cx,
                ),
                "right" => self.move_to(
                    if !mods.shift && !self.selection().is_empty() {
                        self.selection().end
                    } else {
                        self.next()
                    },
                    mods.shift,
                    cx,
                ),
                "home" => self.move_to(
                    self.content[..self.cursor].rfind('\n').map_or(0, |i| i + 1),
                    mods.shift,
                    cx,
                ),
                "end" => self.move_to(
                    self.content[self.cursor..]
                        .find('\n')
                        .map_or(self.content.len(), |i| self.cursor + i),
                    mods.shift,
                    cx,
                ),
                "up" | "down" => {
                    let position = self.position(self.cursor);
                    let column = self.preferred_column.unwrap_or(position.x);
                    let p = point(
                        column,
                        position.y + if key == "up" { px(-24.) } else { px(24.) },
                    );
                    let origin = self.bounds.map_or_default(|b| b.origin);
                    self.move_to(
                        self.index_at(p + origin - point(px(0.), self.scroll)),
                        mods.shift,
                        cx,
                    );
                    self.preferred_column = Some(column);
                }
                "backspace" | "delete" => {
                    if self.selection().is_empty() {
                        self.anchor = if key == "backspace" {
                            self.previous()
                        } else {
                            self.next()
                        };
                    }
                    self.replace_text_in_range(None, "", window, cx);
                }
                "enter" => self.replace_text_in_range(None, "\n", window, cx),
                _ => return,
            }
        }
        self.reveal = true;
        cx.stop_propagation();
        cx.notify();
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let bytes = self.byte_range(range);
        *actual = Some(self.utf16_range(bytes.clone()));
        Some(self.content[bytes].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf16_range(self.selection()),
            reversed: self.cursor < self.anchor,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|r| self.utf16_range(r))
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.preferred_column = None;
        self.marked = None;
        self.align_committed_selection();
        self.reveal = true;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|r| self.byte_range(r))
            .or(self.marked.clone())
            .unwrap_or(self.selection());
        self.content =
            (self.content[..range.start].to_owned() + text + &self.content[range.end..]).into();
        self.cursor = range.start + text.len();
        self.anchor = self.cursor;
        self.marked = None;
        self.align_committed_selection();
        self.changed(cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|r| self.byte_range(r))
            .or(self.marked.clone())
            .unwrap_or(self.selection());
        let start = range.start;
        let utf16 = self.utf16_range(range);
        self.replace_text_in_range(Some(utf16), text, window, cx);
        self.marked = (!text.is_empty()).then_some(start..start + text.len());
        self.cursor = start + text.len();
        self.anchor = self.cursor;
        if let Some(selection) = selection {
            // composition selection is relative to the replacement text rather than the old document
            self.anchor = start + Self::from_utf16(text, selection.start);
            self.cursor = start + Self::from_utf16(text, selection.end);
        }
        if self.marked.is_none() {
            self.align_committed_selection();
        }
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let bytes = self.byte_range(range);
        let start = self.position(bytes.start);
        let end = self.position(bytes.end);
        let bounds = self.bounds?;
        let width = if start.y == end.y {
            end.x - start.x
        } else {
            bounds.size.width - start.x
        };
        Some(Bounds::new(
            bounds.origin + start - point(px(0.), self.scroll),
            size(width.max(px(2.)), px(24.)),
        ))
    }
    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.to_utf16(self.index_at(point)))
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = ThemeScheme::new(
            self.palette,
            crate::navigation::appearance_mode(window.appearance()),
        );
        let color = |role| rgba(scheme.color(role).to_rgba());
        let primary = color(ThemeRole::Primary);
        let focused = self.focus.is_focused(window);
        let minimized_label = focused || !self.content.is_empty();
        let entity = cx.entity();
        let paint_entity = entity.clone();
        div()
            .id("passage-editor")
            .debug_selector(|| "passage-editor".into())
            .track_focus(&self.focus)
            .w_full()
            .h(px(168.))
            .flex_none()
            .rounded_t(px(4.))
            .bg(color(ThemeRole::SurfaceContainerHighest))
            .text_color(color(ThemeRole::OnSurface))
            .border_b(if focused { px(2.) } else { px(1.) })
            .border_color(color(self.indicator_role(window)))
            .px(px(16.))
            .pt(px(if minimized_label { 8. } else { 16. }))
            .pb(px(8.))
            .flex()
            .flex_col()
            .cursor(CursorStyle::IBeam)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.focus.focus(window);
                    this.selecting = true;
                    this.move_to(this.index_at(event.position), event.modifiers.shift, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if this.selecting {
                    this.move_to(this.index_at(event.position), true, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_scroll_wheel(cx.listener(|this, event: &gpui::ScrollWheelEvent, _, cx| {
                this.scroll = (this.scroll - event.delta.pixel_delta(px(24.)).y).max(px(0.));
                this.reveal = false;
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                div()
                    .text_size(px(if minimized_label { 12. } else { 16. }))
                    .line_height(px(if minimized_label { 16. } else { 24. }))
                    .text_color(if focused {
                        primary
                    } else {
                        color(ThemeRole::OnSurfaceVariant)
                    })
                    .child("Custom"),
            )
            .child(
                div().h(px(96.)).w_full().overflow_hidden().child(
                    canvas(
                        move |bounds, window, cx| {
                            entity.update(cx, |input, _| {
                                let style = window.text_style();
                                let run = TextRun {
                                    len: input.content.len(),
                                    font: style.font(),
                                    color: style.color,
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                };
                                let runs = if let Some(marked) = &input.marked {
                                    vec![
                                        TextRun {
                                            len: marked.start,
                                            ..run.clone()
                                        },
                                        TextRun {
                                            len: marked.len(),
                                            underline: Some(UnderlineStyle {
                                                thickness: px(1.),
                                                color: None,
                                                wavy: false,
                                            }),
                                            ..run.clone()
                                        },
                                        TextRun {
                                            len: input.content.len() - marked.end,
                                            ..run
                                        },
                                    ]
                                } else {
                                    vec![run]
                                };
                                let shaped = window
                                    .text_system()
                                    .shape_text(
                                        input.content.clone(),
                                        px(16.),
                                        &runs,
                                        Some(bounds.size.width),
                                        None,
                                    )
                                    .unwrap_or_default();
                                let old_caret = input.position(input.cursor).y - input.scroll;
                                let caret_was_visible = input.bounds.is_some_and(|bounds| {
                                    old_caret >= px(0.) && old_caret + px(24.) <= bounds.size.height
                                });
                                let reflow = input
                                    .bounds
                                    .is_some_and(|previous| previous.size != bounds.size)
                                    || input.lines.len() != shaped.len()
                                    || input.lines.iter().zip(&shaped).any(
                                        |((_, _, previous), next)| {
                                            previous.wrap_boundaries() != next.wrap_boundaries()
                                        },
                                    );
                                input.lines.clear();
                                let mut start = 0;
                                let mut y = px(0.);
                                for line in shaped {
                                    let len = line.len();
                                    let height =
                                        px(24.) * (line.wrap_boundaries().len() + 1) as f32;
                                    input.lines.push((start, y, line));
                                    start += len + 1;
                                    y += height;
                                }
                                input.bounds = Some(bounds);
                                // retain a wheel-hidden caret until navigation while keeping a visible caret visible on reflow
                                if input.reveal
                                    || (reflow
                                        && caret_was_visible
                                        && input.focus.is_focused(window))
                                {
                                    let caret = input.position(input.cursor);
                                    if caret.y < input.scroll {
                                        input.scroll = caret.y;
                                    }
                                    if caret.y + px(24.) > input.scroll + bounds.size.height {
                                        input.scroll = caret.y + px(24.) - bounds.size.height;
                                    }
                                    input.reveal = false;
                                }
                                input.scroll =
                                    input.scroll.min((y - bounds.size.height).max(px(0.)));
                            });
                        },
                        move |bounds, _, window, cx| {
                            let input = paint_entity.read(cx);
                            window.handle_input(
                                &input.focus,
                                ElementInputHandler::new(bounds, paint_entity.clone()),
                                cx,
                            );
                            let origin = bounds.origin - point(px(0.), input.scroll);
                            let range = input.selection();
                            if input.focus.is_focused(window) {
                                for (byte, grapheme) in input.content.grapheme_indices(true) {
                                    if byte >= range.start && byte < range.end {
                                        let start = input.position(byte);
                                        let end = input.position(byte + grapheme.len());
                                        let width = if end.y == start.y {
                                            (end.x - start.x).max(px(2.))
                                        } else {
                                            (bounds.size.width - start.x).max(px(2.))
                                        };
                                        window.paint_quad(fill(
                                            Bounds::new(origin + start, size(width, px(24.))),
                                            gpui::Rgba { a: 0.4, ..primary },
                                        ));
                                    }
                                }
                            }
                            let lines = input.lines.clone();
                            let caret = input
                                .focus
                                .is_focused(window)
                                .then(|| origin + input.position(input.cursor));
                            for (_, y, line) in &lines {
                                let _ = line.paint(
                                    origin + point(px(0.), *y),
                                    px(24.),
                                    gpui::TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                );
                            }
                            if let Some(caret) = caret {
                                window.paint_quad(fill(
                                    Bounds::new(caret, size(px(2.), px(24.))),
                                    primary,
                                ));
                            }
                        },
                    )
                    .size_full(),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, size};

    #[gpui::test]
    fn field_indicator_uses_unfocused_hover_role_and_focus_precedence(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|_, cx| TextInput::new("text".into(), cx));
        cx.simulate_resize(size(px(320.), px(240.)));
        cx.run_until_parked();
        cx.simulate_mouse_move(point(px(300.), px(220.)), None, Default::default());
        assert_eq!(
            cx.update(|window, cx| input.read(cx).indicator_role(window)),
            ThemeRole::OnSurfaceVariant
        );
        cx.simulate_mouse_move(point(px(40.), px(40.)), None, Default::default());
        assert_eq!(
            cx.update(|window, cx| input.read(cx).indicator_role(window)),
            ThemeRole::OnSurface
        );
        cx.update(|window, cx| input.update(cx, |i, _| i.focus.focus(window)));
        assert_eq!(
            cx.update(|window, cx| input.read(cx).indicator_role(window)),
            ThemeRole::Primary
        );
        cx.simulate_mouse_move(point(px(300.), px(220.)), None, Default::default());
        assert_eq!(
            cx.update(|window, cx| input.read(cx).indicator_role(window)),
            ThemeRole::Primary
        );
        cx.update(|window, _| window.blur());
        assert_eq!(
            cx.update(|window, cx| input.read(cx).indicator_role(window)),
            ThemeRole::OnSurfaceVariant
        );
    }

    #[gpui::test]
    fn vertical_navigation_retains_preferred_column_across_short_lines(cx: &mut TestAppContext) {
        let (input, cx) =
            cx.add_window_view(|_, cx| TextInput::new("abcdefghij\nx\nabcdefghij".into(), cx));
        cx.simulate_resize(size(px(320.), px(168.)));
        cx.update(|window, cx| input.update(cx, |i, _| i.focus.focus(window)));
        cx.simulate_keystrokes(
            "ctrl-home right right right right right right right right down down",
        );
        assert_eq!(input.read_with(cx, |i, _| i.selection()), 21..21);
        cx.simulate_keystrokes("up up");
        assert_eq!(input.read_with(cx, |i, _| i.selection()), 8..8);
        cx.simulate_keystrokes("down home right down");
        assert_eq!(
            input.read_with(cx, |i, _| i.selection()),
            14..14,
            "horizontal navigation resets the preferred column"
        );
    }

    #[gpui::test]
    fn focused_end_caret_reveals_on_reflow_without_a_key_and_respects_wheel(
        cx: &mut TestAppContext,
    ) {
        let (input, cx) = cx.add_window_view(|_, cx| {
            TextInput::new("words 声 repeated across the paragraph ".repeat(12), cx)
        });
        cx.simulate_resize(size(px(1000.), px(168.)));
        cx.update(|window, cx| input.update(cx, |i, _| i.focus.focus(window)));
        cx.simulate_keystrokes("ctrl-end");
        cx.run_until_parked();
        assert!(!input.read_with(cx, |i, _| i.reveal));
        cx.simulate_resize(size(px(180.), px(168.)));
        cx.run_until_parked();
        input.read_with(cx, |i, _| {
            let row = i.position(i.cursor).y - i.scroll;
            assert!(
                row >= px(0.) && row + px(24.) <= i.bounds.unwrap().size.height,
                "reflowed caret row {row:?} at scroll {:?}",
                i.scroll
            );
        });
        let point = input.read_with(cx, |i, _| i.bounds.unwrap().center());
        cx.simulate_event(gpui::ScrollWheelEvent {
            position: point,
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(10000.))),
            ..Default::default()
        });
        cx.run_until_parked();
        assert_eq!(input.read_with(cx, |i, _| i.scroll), px(0.));
        cx.refresh().unwrap();
        cx.run_until_parked();
        cx.simulate_resize(size(px(220.), px(168.)));
        cx.run_until_parked();
        assert_eq!(
            input.read_with(cx, |i, _| i.scroll),
            px(0.),
            "intentional wheel-away survives repaint and reflow"
        );
        cx.simulate_keystrokes("left");
        input.read_with(cx, |i, _| {
            let row = i.position(i.cursor).y - i.scroll;
            assert!(row >= px(0.) && row + px(24.) <= i.bounds.unwrap().size.height);
        });
    }

    #[gpui::test]
    fn joined_grapheme_commits_align_caret_and_composition_selection(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|_, cx| TextInput::new("👩👧".into(), cx));
        cx.simulate_resize(size(px(320.), px(168.)));
        cx.update(|window, cx| input.update(cx, |i, _| i.focus.focus(window)));
        cx.simulate_keystrokes("ctrl-end left");
        cx.update(|window, cx| {
            input.update(cx, |i, cx| {
                i.replace_text_in_range(None, "\u{200d}", window, cx);
                assert_eq!(i.content, "👩‍👧");
                assert_eq!(
                    i.selected_text_range(false, window, cx).unwrap().range,
                    5..5,
                    "committed insertion advances past the joined grapheme"
                );
            })
        });
        cx.simulate_keystrokes("backspace");
        assert_eq!(input.read_with(cx, |i, _| i.content.to_string()), "");
        for keys in [
            "home delete",
            "home shift-right backspace",
            "shift-left delete",
        ] {
            cx.update(|window, cx| {
                input.update(cx, |i, cx| {
                    i.replace_text_in_range(None, "👩👧", window, cx);
                    i.replace_text_in_range(Some(2..2), "\u{200d}", window, cx);
                    assert_eq!(i.snap(i.anchor), i.anchor);
                    assert_eq!(i.snap(i.cursor), i.cursor);
                })
            });
            cx.simulate_keystrokes(keys);
            assert_eq!(
                input.read_with(cx, |i, _| i.content.to_string()),
                "",
                "{keys}"
            );
        }
        cx.update(|window, cx| {
            input.update(cx, |i, cx| {
                i.replace_text_in_range(None, "👩👧", window, cx);
                i.replace_and_mark_text_in_range(Some(2..2), "\u{200d}", None, window, cx);
                assert_eq!(i.marked_text_range(window, cx), Some(2..3));
                assert_eq!(
                    i.selected_text_range(false, window, cx).unwrap().range,
                    3..3,
                    "active composition retains scalar precision"
                );
                i.unmark_text(window, cx);
                assert_eq!(
                    i.selected_text_range(false, window, cx).unwrap().range,
                    5..5
                );
            })
        });
        cx.simulate_keystrokes("backspace");
        for selection in [0..3, Range { start: 3, end: 0 }] {
            cx.update(|window, cx| {
                input.update(cx, |i, cx| {
                    i.replace_and_mark_text_in_range(
                        None,
                        "👩‍👧",
                        Some(selection.clone()),
                        window,
                        cx,
                    );
                    let active = i.selected_text_range(false, window, cx).unwrap();
                    assert_eq!(active.range, 0..3);
                    assert_eq!(active.reversed, selection.start > selection.end);
                    i.unmark_text(window, cx);
                    let committed = i.selected_text_range(false, window, cx).unwrap();
                    assert_eq!(committed.range, 0..5);
                    assert_eq!(committed.reversed, active.reversed);
                })
            });
            cx.simulate_keystrokes("delete");
            assert_eq!(input.read_with(cx, |i, _| i.content.to_string()), "");
        }
        cx.update(|window, cx| {
            input.update(cx, |i, cx| {
                i.replace_text_in_range(None, "\u{301}X", window, cx);
                i.replace_text_in_range(Some(0..0), "e", window, cx);
                assert_eq!(
                    i.selected_text_range(false, window, cx).unwrap().range,
                    2..2
                );
            })
        });
        cx.simulate_keystrokes("backspace");
        assert_eq!(
            input.read_with(cx, |i, _| i.content.to_string()),
            "X",
            "a base inserted before an existing combining mark is deleted with the mark"
        );
    }

    #[gpui::test]
    fn wrapped_caret_hit_testing_drag_selection_and_internal_scroll(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|_, cx| TextInput::new("声 e\u{301} 🎵 repeated words repeated words repeated words\nsecond\nthird\nfourth\nfifth\n".into(), cx));
        cx.simulate_resize(size(px(180.), px(168.)));
        cx.update(|window, cx| input.update(cx, |i, _| i.focus.focus(window)));
        cx.run_until_parked();
        input.read_with(cx, |i, _| {
            let (_, _, line) = &i.lines[0];
            let wrap = line.wrap_boundaries()[0];
            let byte = line.runs()[wrap.run_ix].glyphs[wrap.glyph_ix].index;
            assert_eq!(
                i.position(byte),
                point(px(0.), px(24.)),
                "wrap-start caret belongs to the new visual line"
            );
        });
        cx.simulate_keystrokes("ctrl-end");
        input.read_with(cx, |i, _| {
            assert!(i.scroll > px(0.));
            let caret = i.position(i.cursor).y - i.scroll;
            assert!(caret >= px(0.) && caret + px(24.) <= px(96.));
        });
        cx.simulate_keystrokes("ctrl-home");
        let (origin, end) = input.read_with(cx, |i, _| {
            let origin = i.bounds.unwrap().origin;
            (
                origin,
                origin + i.position("声 e\u{301}".len()) + point(px(1.), px(10.)),
            )
        });
        cx.simulate_mouse_down(
            origin + point(px(1.), px(10.)),
            MouseButton::Left,
            Default::default(),
        );
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
        input.read_with(cx, |i, _| {
            assert_eq!(&i.content[i.selection()], "声 e\u{301}");
        });
        cx.update(|window, cx| {
            input.update(cx, |i, cx| {
                let utf16 = i.character_index_for_point(end, window, cx).unwrap();
                assert_eq!(utf16, 4);
                let bounds = i
                    .bounds_for_range(0..4, i.bounds.unwrap(), window, cx)
                    .unwrap();
                assert!(
                    bounds.size.width > px(2.),
                    "ime selection bounds include the selected glyphs"
                );
            })
        });
    }

    #[gpui::test]
    fn unicode_composition_selection_and_multiline_clipboard_are_isolated(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|_, cx| TextInput::new("prefix ".into(), cx));
        cx.simulate_resize(size(px(320.), px(168.)));
        cx.update(|window, cx| {
            input.update(cx, |input, cx| {
                input.focus.focus(window);
                input.replace_text_in_range(Some(7..7), "声 e\u{301} 🎵\nlast", window, cx);
                assert_eq!(
                    input.selected_text_range(false, window, cx).unwrap().range,
                    19..19
                );
                input.replace_and_mark_text_in_range(Some(7..8), "日本🎵", Some(2..4), window, cx);
                assert_eq!(input.marked_text_range(window, cx), Some(7..11));
                assert_eq!(
                    input.selected_text_range(false, window, cx).unwrap().range,
                    9..11
                );
                input.replace_text_in_range(None, "語", window, cx);
                assert_eq!(input.content, "prefix 語 e\u{301} 🎵\nlast");
                assert!(input.marked_text_range(window, cx).is_none());
            })
        });
        cx.simulate_keystrokes("ctrl-a ctrl-c end enter ctrl-v");
        assert_eq!(
            input.read_with(cx, |i, _| i.content.to_string()),
            "prefix 語 e\u{301} 🎵\nlast\nprefix 語 e\u{301} 🎵\nlast"
        );
        cx.simulate_keystrokes("ctrl-a ctrl-x");
        assert_eq!(input.read_with(cx, |i, _| i.content.to_string()), "");
        cx.simulate_keystrokes("ctrl-v");
        assert_eq!(
            input.read_with(cx, |i, _| i.content.to_string()),
            "prefix 語 e\u{301} 🎵\nlast\nprefix 語 e\u{301} 🎵\nlast"
        );
        cx.simulate_keystrokes("ctrl-a backspace");
        assert_eq!(input.read_with(cx, |i, _| i.content.to_string()), "");
        cx.update(|window, cx| {
            input.update(cx, |i, cx| {
                i.replace_text_in_range(None, "e\u{301}👩‍👩‍👧‍👦\n声", window, cx)
            })
        });
        cx.simulate_keystrokes("backspace backspace backspace");
        assert_eq!(
            input.read_with(cx, |i, _| i.content.to_string()),
            "e\u{301}"
        );
        cx.simulate_keystrokes("home delete");
        assert_eq!(input.read_with(cx, |i, _| i.content.to_string()), "");
    }
}
