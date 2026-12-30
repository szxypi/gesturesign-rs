//! Connect the active text field to the selected application, action and command.

use super::{ActiveTextInput as Field, GestureSignShell};
use gpui::{AnyElement, App, Context, Div, ElementId, Entity, Focusable, Stateful, Window};
use gs_widgets::{FieldStyle, TextField, reveal_focus};

pub(super) struct Editor {
    fields: Vec<(Field, Entity<TextField>)>,
}

impl Editor {
    pub(super) fn new(cx: &mut Context<GestureSignShell>) -> Self {
        use Field::*;
        let fields = [
            Search,
            DraftName,
            BatchIgnored,
            AppName,
            AppMatch,
            ActionName,
            CmdName,
            CmdHotKey,
            CmdLaunchPath,
            CmdLaunchArgs,
            CmdScript,
            CmdScriptArgs,
            CmdText,
        ];

        Self {
            fields: fields
                .into_iter()
                .map(|f| {
                    let preserve_lines = matches!(
                        f,
                        BatchIgnored | CmdText | CmdScript | CmdScriptArgs | CmdLaunchArgs
                    );
                    let input = TextField::new(cx, preserve_lines, move |shell, value, cx| {
                        if shell.state.active_input == Some(f) {
                            shell.commit_input(f, value, cx);
                        }
                    });
                    (f, input)
                })
                .collect(),
        }
    }

    fn field(&self, target: Field) -> &Entity<TextField> {
        &self
            .fields
            .iter()
            .find(|(f, _)| *f == target)
            .expect("input field")
            .1
    }

    pub(super) fn is_composing(&self, field: Field, cx: &App) -> bool {
        self.field(field).read(cx).is_composing()
    }
}

impl GestureSignShell {
    pub(crate) fn field_text(&self, target: Field, value: &str, placeholder: &str) -> AnyElement {
        let theme = self.state.theme();
        let height = if target == Field::ActionName {
            theme.subhead_px()
        } else {
            theme.body_px()
        };
        TextField::content(
            self.editor.field(target),
            value,
            placeholder,
            self.state.active_input == Some(target),
            FieldStyle {
                height,
                text: theme.text,
                accent: theme.accent,
                selection: theme.accent_soft,
            },
        )
    }

    pub(crate) fn input_box(
        &self,
        id: impl Into<ElementId>,
        field: Field,
        label: &str,
        value: &str,
        cx: &App,
    ) -> Stateful<Div> {
        TextField::input(
            self.editor.field(field),
            id,
            label,
            value,
            self.state.theme().accent,
            cx,
        )
    }

    pub(crate) fn focus_input(
        &mut self,
        target: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor
            .field(target)
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
        self.sync_input_focus(window, cx);
        window.on_next_frame(reveal_focus);
        cx.notify();
    }

    pub(super) fn sync_input_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        let active = self
            .editor
            .fields
            .iter()
            .find(|(_, field)| field.read(cx).focus_handle(cx).is_focused(window))
            .map(|(f, _)| *f);
        if self.state.active_input == active {
            return;
        }
        if let Some(previous) = self.state.active_input {
            self.editor
                .field(previous)
                .update(cx, |input, _| input.blur());
        }
        self.state.active_input = active;
        if let Some(field) = active {
            if field == Field::CmdHotKey {
                let shortcut = self
                    .state
                    .selected_command_mut()
                    .map(|cmd| {
                        gs_plugins::catalog::parse_settings::<gs_plugins::catalog::HotKeySettings>(
                            cmd,
                        )
                        .display()
                    })
                    .unwrap_or_default();
                self.state.cmd_hotkey_buf = if shortcut == "None" {
                    String::new()
                } else {
                    shortcut
                };
            }

            let value = self.input_value(field).unwrap_or_default();
            self.editor
                .field(field)
                .update(cx, |input, _| input.begin(value));
        }
    }

    fn input_value(&self, target: Field) -> Option<String> {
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

    fn commit_input(&mut self, target: Field, value: String, cx: &mut Context<Self>) {
        self.cancel_confirmation();
        let state = &mut self.state;
        match target {
            Field::Search => {
                state.search_query = value;
                self.action_scroll.reset();
                self.gesture_scroll.reset();
                self.content_scroll.reset();
            }
            Field::DraftName => state.draft_name = value,
            Field::BatchIgnored => state.batch_ignored_input = value,
            Field::AppName | Field::AppMatch | Field::ActionName => {
                state.status_banner = None;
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
}
