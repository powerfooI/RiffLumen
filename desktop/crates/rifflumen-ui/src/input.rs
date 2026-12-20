//! Single-line editing with macOS text services. Keep offsets in bytes internally
//! and convert only at the platform's UTF-16 boundary.
use crate::theme::*;
use gpui::{
    canvas, div, fill, point, prelude::*, px, rgb, size, Bounds, ClipboardItem, ContentMask,
    Context, ElementInputHandler, EntityInputHandler, FocusHandle, KeyDownEvent, MouseButton,
    Pixels, Point, ShapedLine, TextRun, UTF16Selection, Window,
};
use std::ops::Range;

fn byte(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        if units > offset {
            return at;
        }
    }
    text.len()
}
fn bytes(text: &str, r: Range<usize>) -> Range<usize> {
    byte(text, r.start)..byte(text, r.end.max(r.start))
}
fn utf16(text: &str, r: Range<usize>) -> Range<usize> {
    text[..r.start].encode_utf16().count()..text[..r.end].encode_utf16().count()
}

#[derive(Default)]
struct Buffer {
    text: String,
    anchor: usize,
    cursor: usize,
    marked: Option<Range<usize>>,
}
impl Buffer {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
    fn replace(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        mark: bool,
        selection: Option<Range<usize>>,
    ) {
        let span = range
            .map(|r| bytes(&self.text, r))
            .or_else(|| self.marked.take())
            .unwrap_or_else(|| self.selection());
        let start = span.start;
        let value = text.replace(['\r', '\n', '\t'], " ");
        self.text.replace_range(span, &value);
        let end = start + value.len();
        self.marked = (mark && start != end).then_some(start..end);
        let relative = selection
            .map(|r| bytes(&value, r))
            .unwrap_or(value.len()..value.len());
        self.anchor = start + relative.start;
        self.cursor = start + relative.end;
    }
    fn move_to(&mut self, index: usize, extend: bool) {
        self.cursor = index;
        if !extend {
            self.anchor = index;
        }
    }
    fn adjacent(&self, left: bool) -> usize {
        if left {
            self.text[..self.cursor]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i)
        } else {
            self.cursor
                + self.text[self.cursor..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8)
        }
    }
}

pub struct TextInput {
    focus: FocusHandle,
    buffer: Buffer,
    line: Option<(ShapedLine, Point<Pixels>)>,
    scroll: Pixels,
    selecting: bool,
}
impl TextInput {
    pub fn new(text: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window);
        Self {
            focus,
            buffer: Buffer {
                cursor: text.len(),
                text,
                ..Default::default()
            },
            line: None,
            scroll: px(0.),
            selecting: false,
        }
    }
    pub fn value(&self) -> &str {
        &self.buffer.text
    }
    pub fn composing(&self) -> bool {
        self.buffer.marked.is_some()
    }
    fn hit(&self, x: Pixels) -> usize {
        self.line
            .as_ref()
            .filter(|(l, _)| l.text.as_ref() == self.buffer.text)
            .map_or(self.buffer.cursor, |(line, origin)| {
                line.closest_index_for_x(x - origin.x)
            })
    }
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.composing() {
            return;
        }
        let b = &mut self.buffer;
        let key = e.keystroke.key.as_str();
        let mods = &e.keystroke.modifiers;
        let selection = b.selection();
        match key {
            "a" if mods.platform => {
                b.anchor = 0;
                b.cursor = b.text.len();
            }
            "v" if mods.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    b.replace(None, &text, false, None);
                }
            }
            "c" | "x" if mods.platform => {
                if !selection.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(b.text[selection].to_owned()));
                    if key == "x" {
                        b.replace(None, "", false, None);
                    }
                }
            }
            "left" | "right" | "home" | "end" => {
                let left = matches!(key, "left" | "home");
                let at = if mods.platform || matches!(key, "home" | "end") {
                    if left {
                        0
                    } else {
                        b.text.len()
                    }
                } else if !mods.shift && !selection.is_empty() {
                    if left {
                        selection.start
                    } else {
                        selection.end
                    }
                } else {
                    b.adjacent(left)
                };
                b.move_to(at, mods.shift);
            }
            "delete" | "backspace" => {
                if selection.is_empty() {
                    b.anchor = b.adjacent(key == "backspace");
                }
                b.replace(None, "", false, None);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}
impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let span = bytes(self.value(), r);
        *actual = Some(utf16(self.value(), span.clone()));
        Some(self.value()[span].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: utf16(self.value(), self.buffer.selection()),
            reversed: self.buffer.anchor > self.buffer.cursor,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.buffer.marked.clone().map(|r| utf16(self.value(), r))
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked = None;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.replace(r, text, false, None);
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.replace(r, text, true, selection);
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (l, origin) = self.line.as_ref()?;
        let r = bytes(&l.text, r);
        Some(Bounds::from_corners(
            point(origin.x + l.x_for_index(r.start), origin.y),
            point(origin.x + l.x_for_index(r.end), origin.y + px(22.)),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.value()[..self.hit(p.x)].encode_utf16().count())
    }
}
impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        div()
            .track_focus(&self.focus)
            .w_full()
            .h(px(42.))
            .px_3()
            .py_2()
            .rounded(px(CONTROL_RADIUS))
            .border_1()
            .border_color(rgb(GOLD))
            .bg(rgb(BG))
            .cursor_text()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &gpui::MouseDownEvent, w, cx| {
                    s.focus.focus(w);
                    s.selecting = true;
                    if e.click_count > 1 {
                        s.buffer.anchor = 0;
                        s.buffer.cursor = s.buffer.text.len();
                    } else {
                        s.buffer.move_to(s.hit(e.position.x), e.modifiers.shift);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &gpui::MouseMoveEvent, _, cx| {
                if s.selecting && e.pressed_button == Some(MouseButton::Left) {
                    s.buffer.move_to(s.hit(e.position.x), true);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.selecting = false),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        let input = view.read(cx);
                        let b = &input.buffer;
                        let run = TextRun {
                            len: b.text.len(),
                            font: w.text_style().font(),
                            color: rgb(FG).into(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let line = w.text_system().shape_line(
                            b.text.clone().into(),
                            px(TITLE),
                            &[run],
                            None,
                        );
                        let caret = line.x_for_index(b.cursor);
                        let scroll = input
                            .scroll
                            .min(caret)
                            .max(caret - bounds.size.width + px(3.))
                            .max(px(0.));
                        let origin = point(bounds.left() - scroll, bounds.top());
                        let selection = b.selection();
                        let marked = b.marked.clone();
                        let collapsed = selection.is_empty();
                        let focus = input.focus.clone();
                        w.handle_input(&focus, ElementInputHandler::new(bounds, view.clone()), cx);
                        w.with_content_mask(Some(ContentMask { bounds }), |w| {
                            let x = |index| origin.x + line.x_for_index(index);
                            let focused = focus.is_focused(w);
                            let mut bar = |range: Range<usize>, y: Pixels, h: Pixels, color| {
                                let start = x(range.start);
                                w.paint_quad(fill(
                                    Bounds::new(
                                        point(start, y),
                                        size((x(range.end) - start).max(px(1.5)), h),
                                    ),
                                    rgb(color),
                                ));
                            };
                            if !selection.is_empty() || focused {
                                bar(
                                    selection,
                                    origin.y,
                                    bounds.size.height,
                                    if collapsed { GOLD } else { TEXT_SELECTION },
                                );
                            }
                            if let Some(marked) = marked {
                                bar(marked, bounds.bottom() - px(2.), px(1.), GOLD);
                            }
                            let _ = line.paint(origin, bounds.size.height, w, cx);
                        });
                        view.update(cx, |s, _| {
                            s.scroll = scroll;
                            s.line = Some((line, origin));
                        });
                    },
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn composition_replaces_just_the_marked_text_and_handles_surrogates() {
        let mut b = Buffer::default();
        b.replace(None, "A🎸B", false, None);
        b.replace(Some(3..3), "yin", true, Some(3..3));
        assert_eq!(b.cursor, 8);
        b.replace(None, "音", false, None);
        assert_eq!(b.text, "A🎸音B");
        assert_eq!(b.cursor, 8);
        assert!(b.marked.is_none());
        b.replace(Some(1..3), "", false, None);
        assert_eq!(b.text, "A音B");
    }
}
