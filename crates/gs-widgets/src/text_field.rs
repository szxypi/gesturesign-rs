//! A single-line text field with native UTF-16 selection and IME integration.

use crate::focus_target;
use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, Pixels,
    Point, Rgba, ShapedLine, Stateful, TextAlign, TextRun, UTF16Selection, Window, canvas, div,
    fill, point, prelude::*, px, size,
};
use std::ops::Range;

// GPUI uses UTF-16 offsets. Snap incomplete surrogate pairs to a character boundary.
fn byte_index(text: &str, utf16: usize) -> usize {
    let mut offset = 0;
    for (index, ch) in text.char_indices() {
        offset += ch.len_utf16();
        if offset > utf16 {
            return index;
        }
    }
    text.len()
}

fn bytes(text: &str, range: Range<usize>) -> Range<usize> {
    byte_index(text, range.start)..byte_index(text, range.end.max(range.start))
}

/// All substitutions use one UTF-16 code unit, so caret offsets still index the original text.
pub fn display_line(text: &str) -> String {
    text.replace('\r', " ").replace('\n', "↵")
}

fn paste_value(text: String, preserve_lines: bool) -> String {
    if preserve_lines {
        text
    } else {
        text.replace(['\r', '\n'], " ")
    }
}

#[derive(Clone, Copy)]
pub struct FieldStyle {
    pub height: f32,
    pub text: Rgba,
    pub accent: Rgba,
    pub selection: Rgba,
}

struct Edited;

struct Composition {
    value: String,
    marked: Range<usize>,
    selection: Range<usize>,
}

/// Each input has one tab stop. Marked text is local until the platform commits it.
pub struct TextField {
    focus: FocusHandle,
    value: String,
    composition: Option<Composition>,
    anchor: usize,
    cursor: usize,
    layout: Option<(ShapedLine, Bounds<Pixels>)>,
    pending_click: Option<Pixels>,
    preserve_lines: bool,
}

impl EventEmitter<Edited> for TextField {}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextField {
    /// Forward only committed text to the host. Redraw for selection and preedit changes.
    pub fn new<T: 'static>(
        cx: &mut Context<T>,
        preserve_lines: bool,
        changed: impl Fn(&mut T, String, &mut Context<T>) + 'static,
    ) -> Entity<Self> {
        let field = cx.new(|cx| Self {
            focus: cx.focus_handle().tab_stop(true),
            value: String::new(),
            composition: None,
            anchor: 0,
            cursor: 0,
            layout: None,
            pending_click: None,
            preserve_lines,
        });
        cx.subscribe(&field, move |owner, field, _: &Edited, cx| {
            changed(owner, field.read(cx).value.clone(), cx);
        })
        .detach();
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        field
    }

    /// The host supplies the current value on focus, including changes made by presets.
    pub fn begin(&mut self, value: String) {
        self.composition = None;
        self.layout = None;
        self.move_to(value.encode_utf16().count(), false);
        self.value = value;
    }

    pub fn blur(&mut self) {
        self.pending_click = None;
        self.composition = None;
        self.layout = None;
        self.value.clear();
    }

    pub fn is_composing(&self) -> bool {
        self.composition.is_some()
    }

    fn visible_input(&self) -> &str {
        self.composition.as_ref().map_or(&self.value, |c| &c.value)
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn move_to(&mut self, to: usize, extend: bool) {
        if !extend {
            self.anchor = to;
        }
        self.cursor = to;
    }

    fn index_at(&self, x: Pixels) -> Option<usize> {
        let (line, rect) = self.layout.as_ref()?;
        let index = line.closest_index_for_x(x - rect.left());
        Some(line.text[..index].encode_utf16().count())
    }

    pub fn input(
        field: &Entity<Self>,
        id: impl Into<ElementId>,
        label: &str,
        value: &str,
        accent: Rgba,
        cx: &App,
    ) -> Stateful<Div> {
        let focus = field.read(cx).focus.clone();
        let down = field.clone();
        let drag = field.clone();
        let keys = field.clone();
        focus_target(id)
            .role(gpui::Role::TextInput)
            .aria_label(label.to_owned())
            .aria_value(value.to_owned())
            .track_focus(&focus)
            .focus_visible(move |s| s.border_color(accent))
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                down.update(cx, |field, cx| {
                    field.point_at(ev.position.x, ev.modifiers.shift, w, cx)
                });
            })
            .on_mouse_move(move |ev, w, cx| {
                if ev.pressed_button == Some(MouseButton::Left) {
                    drag.update(cx, |field, cx| field.point_at(ev.position.x, true, w, cx));
                }
            })
            .on_key_down(move |ev, w, cx| keys.update(cx, |field, cx| field.edit_key(ev, w, cx)))
    }

    fn point_at(&mut self, x: Pixels, extend: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.composition.is_some() {
            return;
        }
        if !extend {
            // The first click precedes layout of the editable line.
            self.pending_click = Some(x);
            cx.notify();
        } else if self.focus.is_focused(w)
            && let Some(index) = self.index_at(x)
        {
            self.pending_click = None;
            self.move_to(index, extend);
            w.notify_text_selection_changed(&self.focus);
            cx.notify();
        }
    }

    pub fn content(
        field: &Entity<Self>,
        value: &str,
        placeholder: &str,
        active: bool,
        theme: FieldStyle,
    ) -> AnyElement {
        if !active {
            let content = if value.is_empty() { placeholder } else { value };
            return div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(display_line(content))
                .into_any_element();
        }
        let view = field.clone();
        let height = theme.height;
        div()
            .w_full()
            .h(px(height + 6.))
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        let editor = view.read(cx);
                        let focus = editor.focus.clone();
                        let value = display_line(editor.visible_input());
                        let preedit = editor
                            .composition
                            .as_ref()
                            .map(|c| (c.marked.clone(), c.selection.clone()));
                        let style = window.text_style();
                        let run = TextRun {
                            len: value.len(),
                            font: style.font(),
                            color: theme.text.into(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let line = window.text_system().shape_line(
                            value.into(),
                            style.font_size.to_pixels(window.rem_size()),
                            &[run],
                            None,
                        );
                        let x = |at| line.x_for_index(byte_index(&line.text, at));
                        let width = (bounds.size.width - px(3.)).max(px(0.));
                        let prior = editor.layout.as_ref().map_or(px(0.), |(_, rect)| {
                            (bounds.left() - rect.left()).max(px(0.))
                        });
                        let click = editor.pending_click.map(|x| {
                            let index = line.closest_index_for_x(x - bounds.left() + prior);
                            line.text[..index].encode_utf16().count()
                        });
                        let (selection, cursor) = if let Some((_, sel)) = &preedit {
                            (sel.clone(), sel.end)
                        } else if let Some(pos) = click {
                            (pos..pos, pos)
                        } else {
                            (editor.selection(), editor.cursor)
                        };
                        let caret_x = x(cursor);
                        let scroll = prior
                            .min((line.width() - width).max(px(0.)))
                            .clamp((caret_x - width).max(px(0.)), caret_x);
                        let origin = point(bounds.left() - scroll, bounds.top());
                        let segment = |range: Range<usize>, y, height| {
                            Bounds::new(
                                point(origin.x + x(range.start), y),
                                size((x(range.end) - x(range.start)).max(px(1.)), height),
                            )
                        };
                        if !selection.is_empty() {
                            window.paint_quad(fill(
                                segment(selection, bounds.top(), bounds.size.height),
                                theme.selection,
                            ));
                        }
                        let _ = line.paint(
                            origin,
                            bounds.size.height,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                        if let Some((marked, _)) = preedit {
                            window.paint_quad(fill(
                                segment(marked, bounds.bottom() - px(1.), px(1.)),
                                theme.accent,
                            ));
                        }
                        let caret = Bounds::new(
                            point(origin.x + caret_x, bounds.top() + px(1.)),
                            size(px(1.5), bounds.size.height - px(2.)),
                        );
                        window.paint_quad(fill(caret, theme.accent));
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(caret, view.clone()),
                            cx,
                        );
                        view.update(cx, |field, _| {
                            if field.pending_click.take().is_some() {
                                field.move_to(cursor, false);
                            }
                            field.layout = Some((line, Bounds::new(origin, bounds.size)));
                        });
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn edit_key(&mut self, ev: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control;
        let extend = ev.keystroke.modifiers.shift;
        if self.is_composing() || !self.focus.is_focused(w) {
            return;
        }
        if !(matches!(
            key,
            "home" | "end" | "left" | "right" | "backspace" | "delete"
        ) || ctrl && matches!(key, "a" | "c" | "x" | "v"))
        {
            return;
        }
        let value = self.value.as_str();
        let end = value.encode_utf16().count();
        let selection = self.selection();
        let at = byte_index(value, self.cursor);
        let before = || {
            self.cursor
                .saturating_sub(value[..at].chars().next_back().map_or(0, char::len_utf16))
        };
        let after =
            || (self.cursor + value[at..].chars().next().map_or(0, char::len_utf16)).min(end);
        match key {
            "a" if ctrl => {
                self.anchor = 0;
                self.cursor = end;
            }
            "c" | "x" if ctrl => {
                if !selection.is_empty() {
                    let text = value[bytes(value, selection.clone())].to_owned();
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                    if key == "x" {
                        self.replace_text_in_range(Some(selection), "", w, cx);
                    }
                }
            }
            "v" if ctrl => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let content = paste_value(text, self.preserve_lines);
                    self.replace_text_in_range(None, &content, w, cx);
                }
            }
            "home" => self.move_to(0, extend),
            "end" => self.move_to(end, extend),
            "left" => {
                let to = if !extend && !selection.is_empty() {
                    selection.start
                } else {
                    before()
                };
                self.move_to(to, extend);
            }
            "right" => {
                let to = if !extend && !selection.is_empty() {
                    selection.end
                } else {
                    after()
                };
                self.move_to(to, extend);
            }
            "backspace" | "delete" => {
                let range = if !selection.is_empty() {
                    selection
                } else if key == "backspace" {
                    before()..self.cursor
                } else {
                    self.cursor..after()
                };
                if !range.is_empty() {
                    self.replace_text_in_range(Some(range), "", w, cx);
                }
            }
            _ => return,
        }
        w.notify_text_selection_changed(&self.focus);
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

impl Composition {
    fn replace(
        mut value: String,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
    ) -> Self {
        let replace = range.map_or(value.len()..value.len(), |r| bytes(&value, r));
        let start = value[..replace.start].encode_utf16().count();
        let len = text.encode_utf16().count();
        let selected = selection.unwrap_or(len..len);
        value.replace_range(replace, text);
        Self {
            value,
            marked: start..start + len,
            selection: start + selected.start.min(len)..start + selected.end.min(len),
        }
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let value = self.visible_input();
        let range = bytes(value, range);
        let start = value[..range.start].encode_utf16().count();
        let text = &value[range];
        *adjusted = Some(start..start + text.encode_utf16().count());
        Some(text.to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(if let Some(c) = &self.composition {
            UTF16Selection {
                range: c.selection.clone(),
                reversed: false,
            }
        } else {
            UTF16Selection {
                range: self.selection(),
                reversed: self.cursor < self.anchor,
            }
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = self.visible_input();
        let byte_range = bytes(value, range);
        let selection = value[..byte_range.start].encode_utf16().count()
            ..value[..byte_range.end].encode_utf16().count();
        if let Some(c) = &mut self.composition {
            c.selection = selection;
        } else {
            self.anchor = selection.start;
            self.cursor = selection.end;
        }
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.visible_input().encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composition.as_ref().map(|c| c.marked.clone())
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.composition.take() {
            self.move_to(c.selection.end, false);
            self.value = c.value;
            window.notify_text_input_changed(&self.focus);
            cx.emit(Edited);
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = self.visible_input().to_owned();
        let marked = self.composition.take().map(|c| c.marked);
        if range.is_none() && text.is_empty() {
            // Cancelling preedit leaves the saved value untouched.
            cx.notify();
            return;
        }
        let range = range.or(marked).unwrap_or_else(|| self.selection());
        let result = Composition::replace(value, Some(range), text, None);
        self.move_to(result.selection.end, false);
        self.value = result.value;
        cx.emit(Edited);
        cx.notify();
        window.notify_text_input_changed(&self.focus);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = self.visible_input().to_owned();
        let marked = self.composition.take().map(|c| c.marked);
        if !text.is_empty() {
            self.composition = Some(Composition::replace(
                value,
                Some(range.or(marked).unwrap_or_else(|| self.selection())),
                text,
                selection,
            ));
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        caret: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(caret)
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.index_at(point.x)
    }
}

#[test]
fn multiline_paste_preserves_content_and_caret_offsets() {
    let value = "多词 程序.exe\r\n示例😀.exe";
    assert_eq!(paste_value(value.into(), true), value);
    assert_eq!(paste_value("a\nb".into(), false), "a b");
    let line = display_line(value);
    assert_eq!(line.encode_utf16().count(), value.encode_utf16().count());
    assert_eq!(line, "多词 程序.exe ↵示例😀.exe");
}

#[test]
fn ime_replaces_preedit_once_after_non_bmp_text() {
    let first = Composition::replace("动作🖱".into(), None, "n", None);
    assert_eq!(first.marked, 4..5);
    let second = Composition::replace(first.value, Some(first.marked), "ni", Some(1..1));
    assert_eq!(second.selection, 5..5);
    let result = Composition::replace(second.value, Some(second.marked), "你", None);
    assert_eq!(result.value, "动作🖱你");
}
