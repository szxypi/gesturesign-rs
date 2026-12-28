//! Native text service integration for the shell's single-line, append-at-end fields.

use super::{ActiveTextInput as Field, GestureSignShell, UiState};
use crate::state::Composition;
use gpui::{
    AnyElement, Bounds, Context, ElementInputHandler, EntityInputHandler, Pixels, Point,
    StyledText, UTF16Selection, Window, canvas, div, prelude::*, px, size,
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

impl UiState {
    pub(crate) fn field_text(
        &self,
        target: Field,
        value: &str,
        placeholder: &str,
        cx: &Context<GestureSignShell>,
    ) -> AnyElement {
        if self.active_input != Some(target) {
            return (if value.is_empty() { placeholder } else { value })
                .to_owned()
                .into_any_element();
        }
        let (value, caret) = match &self.composition {
            Some(c) if c.target == target => {
                (c.value.as_str(), byte_index(&c.value, c.selection.end))
            }
            _ => (value, value.len()),
        };
        let text = StyledText::new(format!("{value}▏"));
        let layout = text.layout().clone();
        let view = cx.entity();
        div()
            .relative()
            .child(text)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        let origin = layout.position_for_index(caret).unwrap_or(bounds.origin);
                        let caret_bounds = Bounds::new(origin, size(px(1.), layout.line_height()));
                        let focus = view.read(cx).focus_handle.clone();
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(caret_bounds, view),
                            cx,
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }
}

impl GestureSignShell {
    pub(super) fn input_value(&self, target: Field) -> Option<String> {
        let state = &self.state;
        let app = || state.apps.rules.get(state.selected_app_idx);
        Some(match target {
            Field::Search => state.search_query.clone(),
            Field::DraftName => state.draft_name.clone(),
            Field::BatchIgnored => state.batch_ignored_input.clone(),
            Field::AppName => app()?.name.clone(),
            Field::AppMatch => app()?.match_string.clone(),
            Field::ActionName => app()?.actions.get(state.selected_action_idx)?.name.clone(),
            _ => self.read_cmd_text_field(target)?,
        })
    }

    pub(super) fn commit_input(&mut self, target: Field, value: String, cx: &mut Context<Self>) {
        let state = &mut self.state;
        match target {
            Field::Search => state.search_query = value,
            Field::DraftName => state.draft_name = value,
            Field::BatchIgnored => state.batch_ignored_input = value,
            Field::AppName | Field::AppMatch | Field::ActionName => {
                let Some(app) = state.apps.rules.get_mut(state.selected_app_idx) else {
                    return;
                };
                match target {
                    Field::AppName => app.name = value,
                    Field::AppMatch => app.match_string = value,
                    _ => {
                        let Some(action) = app.actions.get_mut(state.selected_action_idx) else {
                            return;
                        };
                        action.name = value;
                    }
                }
                state.save_apps_local();
            }
            _ => {
                if target == Field::CmdHotKey {
                    state.cmd_hotkey_buf.clone_from(&value);
                }
                self.commit_cmd_text_field(target, value);
            }
        }
        cx.notify();
    }

    fn visible_input(&self) -> Option<String> {
        let target = self.state.active_input?;
        if let Some(c) = &self.state.composition
            && c.target == target
        {
            return Some(c.value.clone());
        }
        self.input_value(target)
    }
}

impl Composition {
    fn replace(
        target: Field,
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
            target,
            value,
            marked: start..start + len,
            selection: start + selected.start.min(len)..start + selected.end.min(len),
        }
    }
}

impl EntityInputHandler for GestureSignShell {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let value = self.visible_input()?;
        let range = bytes(&value, range);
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
        let range = if let Some(c) = &self.state.composition {
            c.selection.clone()
        } else {
            let end = self.visible_input()?.encode_utf16().count();
            end..end
        };
        Some(UTF16Selection {
            range,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.state.composition.as_ref().map(|c| c.marked.clone())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.state.composition.take()
            && self.state.active_input == Some(c.target)
        {
            self.commit_input(c.target, c.value, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.state.active_input else {
            return;
        };
        let Some(value) = self.visible_input() else {
            return;
        };
        let marked = self.state.composition.take().map(|c| c.marked);
        if range.is_none() && text.is_empty() {
            // Cancelling preedit leaves the saved value untouched.
            cx.notify();
            return;
        }
        let result = Composition::replace(target, value, range.or(marked), text, None);
        self.commit_input(target, result.value, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.state.active_input else {
            return;
        };
        let Some(value) = self.visible_input() else {
            return;
        };
        let marked = self.state.composition.take().map(|c| c.marked);
        if !text.is_empty() {
            self.state.composition = Some(Composition::replace(
                target,
                value,
                range.or(marked),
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
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[test]
fn ime_replaces_preedit_once_after_non_bmp_text() {
    let field = Field::ActionName;
    let first = Composition::replace(field, "动作🖱".into(), None, "n", None);
    assert_eq!(first.marked, 4..5);
    let second = Composition::replace(field, first.value, Some(first.marked), "ni", Some(1..1));
    assert_eq!(second.selection, 5..5);
    let result = Composition::replace(field, second.value, Some(second.marked), "你", None);
    assert_eq!(result.value, "动作🖱你");
}
