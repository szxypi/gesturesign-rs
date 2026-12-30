//! Actions page: application groups, conflict-aware action list, and rule/command editor.

use crate::pages::actions_commands::command_summary;
use crate::pages::actions_detail::render_action_detail;
use crate::pages::common::{action_btn, badge, card, choice, empty_state, section_header};
use crate::pages::tiptap_edges::touch_label;
use crate::shell::GestureSignShell;
use crate::state::{ActiveTextInput, UiState};
use crate::widgets::gesture_canvas::render_gesture_thumbnail;
use crate::widgets::icons::{IconKind, render_icon};
use crate::widgets::scroll::focus_target;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{AppRule, AppTargetKind, MatchUsing};

const MATCH_MODES: &[(MatchUsing, &str)] = &[
    (MatchUsing::Executable, "进程名"),
    (MatchUsing::WindowTitle, "窗口标题"),
    (MatchUsing::WindowClass, "窗口类名"),
    (MatchUsing::TitleAndExecutable, "标题+进程"),
];

/// Renders the Actions management view (`App Groups` | `Actions` | `Command Chain`).
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let q = state.search_query.trim().to_ascii_lowercase();

    // Keep the fields mounted while the user edits the very text that matched a filter.
    let editing = matches!(
        state.active_input,
        Some(ActiveTextInput::AppName | ActiveTextInput::AppMatch | ActiveTextInput::ActionName)
    );
    let visible_apps: Vec<(usize, &AppRule)> = state
        .apps
        .rules
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind != AppTargetKind::Ignored)
        .filter(|(idx, r)| {
            q.is_empty()
                || (editing && *idx == state.selected_app_idx)
                || r.name.to_ascii_lowercase().contains(&q)
                || r.match_string.to_ascii_lowercase().contains(&q)
                || r.actions.iter().any(|a| {
                    a.name.to_ascii_lowercase().contains(&q)
                        || a.gesture_name.to_ascii_lowercase().contains(&q)
                        || touch_label(&a.gesture_name).is_some_and(|name| name.contains(&q))
                })
        })
        .collect();

    let selected_app = state
        .apps
        .rules
        .get(state.selected_app_idx)
        .filter(|r| r.kind != AppTargetKind::Ignored);
    let selected_action = selected_app.and_then(|r| r.actions.get(state.selected_action_idx));

    let validation_err = selected_app.and_then(UiState::validate_app_match);
    let can_override = validation_err.is_none() && selected_app.is_some_and(|app| app.is_enabled);
    let overridden_action = |action: &gs_core::Action| {
        if can_override && action.is_enabled {
            state.global_override_name(state.selected_app_idx, &action.gesture_name)
        } else {
            None
        }
    };
    let mut tabs = div().flex().flex_wrap().items_center().gap(px(8.));
    let selected_visible = visible_apps
        .iter()
        .any(|(idx, _)| *idx == state.selected_app_idx);
    for (idx, rule) in &visible_apps {
        let idx = *idx;
        let active = idx == state.selected_app_idx;
        let name = if rule.kind == AppTargetKind::Global {
            "全局动作"
        } else if rule.name.trim().is_empty() {
            "未命名应用"
        } else {
            &rule.name
        };
        let invalid = if active {
            validation_err.is_some()
        } else {
            UiState::validate_app_match(rule).is_some()
        };
        let suffix = if !rule.is_enabled {
            "已停用".to_owned()
        } else if invalid {
            "未生效".to_owned()
        } else {
            rule.actions.len().to_string()
        };
        tabs = tabs.child(
            focus_target(("app-row", idx))
                .role(gpui::Role::Button)
                .aria_label(name.to_owned())
                .aria_description(suffix.clone())
                .aria_selected(active)
                .focus_visible(|s| s.border_color(theme.text))
                .max_w(px(280.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(8.))
                .border_1()
                .bg(if active {
                    theme.accent_soft
                } else {
                    theme.card
                })
                .border_color(if active { theme.accent } else { theme.border })
                .cursor_pointer()
                .hover(|s| s.border_color(theme.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.cancel_confirmation();
                    this.state.select_app(idx);
                    this.show_app_editor = false;
                    this.action_scroll.reset();
                    cx.notify();
                }))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(if active { theme.accent } else { theme.text })
                        .child(name.to_owned()),
                )
                .child(
                    div()
                        .text_color(theme.muted)
                        .text_size(px(theme.meta_px()))
                        .flex_shrink_0()
                        .child(suffix),
                ),
        );
    }
    let app_editor_banner = selected_app
        .filter(|app| selected_visible && app.kind == AppTargetKind::User)
        .map(|app| {
            let app_idx = state.selected_app_idx;
            let name_editing = state.active_input == Some(ActiveTextInput::AppName);
            let match_editing = state.active_input == Some(ActiveTextInput::AppMatch);
            let (status, color) = if !app.is_enabled {
                ("已停用", theme.muted)
            } else if validation_err.is_some() {
                ("未生效", theme.danger)
            } else {
                ("已启用", theme.success)
            };

            if !shell.show_app_editor && !name_editing && !match_editing && validation_err.is_none()
            {
                let mode = MATCH_MODES
                    .iter()
                    .find(|(kind, _)| *kind == app.match_using)
                    .map_or("匹配目标", |(_, label)| *label);
                return div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(theme.muted)
                            .child(format!(
                                "{mode}{}    {}",
                                if app.is_regex { "（正则）" } else { "" },
                                app.match_string
                            )),
                    )
                    .child(
                        action_btn("btn-edit-rule", "编辑应用规则", false, theme)
                            .aria_expanded(false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_app_editor = true;
                                cx.notify();
                            })),
                    )
                    .into_any_element();
            }

            let name_display = shell.field_text(ActiveTextInput::AppName, &app.name, "输入名称...");
            let match_display = shell.field_text(
                ActiveTextInput::AppMatch,
                &app.match_string,
                "例如 wechat.exe|chrome.exe",
            );

            let mut mode_row = div().flex().flex_wrap().items_center().gap(px(6.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("匹配方式："),
            );
            for (i, &(mode, label)) in MATCH_MODES.iter().enumerate() {
                mode_row = mode_row.child(
                    choice(("app-mode", i), label, app.match_using == mode, theme).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if let Some(r) = this.state.apps.rules.get_mut(app_idx) {
                                r.match_using = mode;
                                this.state.status_banner = None;
                                this.state.sync_apps();
                            }
                            cx.notify();
                        }),
                    ),
                );
            }
            mode_row = mode_row.child(
                choice("btn-app-regex", "正则匹配", app.is_regex, theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(r) = this.state.apps.rules.get_mut(app_idx) {
                            r.is_regex = !r.is_regex;
                            this.state.status_banner = None;
                            this.state.sync_apps();
                        }
                        cx.notify();
                    },
                )),
            );

            let mut banner = card(theme)
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(theme.body_px()))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child("应用匹配条件"),
                                )
                                .child(badge(status, color, theme)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.0))
                                .when(validation_err.is_none(), |el| {
                                    el.child(
                                        action_btn("btn-edit-rule", "收起规则", false, theme)
                                            .aria_expanded(true)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.cancel_confirmation();
                                                this.show_app_editor = false;
                                                cx.notify();
                                            })),
                                    )
                                })
                                .child(
                                    action_btn(
                                        "btn-app-toggle",
                                        if app.is_enabled {
                                            "停用应用"
                                        } else {
                                            "启用应用"
                                        },
                                        !app.is_enabled,
                                        theme,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            if let Some(r) = this.state.apps.rules.get_mut(app_idx)
                                            {
                                                r.is_enabled = !r.is_enabled;
                                                this.state.status_banner = None;
                                                this.state.sync_apps();
                                            }
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(shell.remove_button(
                                    "btn-del-selected-app",
                                    "删除应用",
                                    format!(
                                        "应用规则「{}」及其 {} 个动作",
                                        app.name,
                                        app.actions.len()
                                    ),
                                    cx,
                                    move |this| {
                                        this.state.delete_app_rule(app_idx);
                                        this.show_app_editor = false;
                                        this.action_scroll.reset();
                                    },
                                )),
                        ),
                )
                .child(mode_row)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(
                            shell
                                .input_box(
                                    "app-name-input",
                                    ActiveTextInput::AppName,
                                    "应用名称",
                                    &app.name,
                                    cx,
                                )
                                .flex_1()
                                .min_w(px(180.0))
                                .px(px(10.0))
                                .py(px(7.0))
                                .rounded(px(8.0))
                                .bg(theme.surface)
                                .border_1()
                                .border_color(if name_editing {
                                    theme.accent
                                } else {
                                    theme.border
                                })
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(theme.meta_px()))
                                        .text_color(theme.muted)
                                        .child(if name_editing {
                                            "按 Enter 保存名称"
                                        } else {
                                            "应用名称"
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(theme.body_px()))
                                        .text_color(if app.name.is_empty() && !name_editing {
                                            theme.muted
                                        } else {
                                            theme.text
                                        })
                                        .child(name_display),
                                ),
                        )
                        .child(
                            shell
                                .input_box(
                                    "app-match-input",
                                    ActiveTextInput::AppMatch,
                                    "匹配目标",
                                    &app.match_string,
                                    cx,
                                )
                                .flex_1()
                                .min_w(px(220.0))
                                .px(px(10.0))
                                .py(px(7.0))
                                .rounded(px(8.0))
                                .bg(theme.surface)
                                .border_1()
                                .border_color(if validation_err.is_some() {
                                    theme.danger
                                } else if match_editing {
                                    theme.accent
                                } else {
                                    theme.border
                                })
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(theme.meta_px()))
                                        .text_color(theme.muted)
                                        .child(if app.is_regex {
                                            "正则表达式（不区分大小写）"
                                        } else {
                                            "匹配目标（用 | 或逗号分隔）"
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(theme.body_px()))
                                        .text_color(
                                            if app.match_string.is_empty() && !match_editing {
                                                theme.muted
                                            } else {
                                                theme.text
                                            },
                                        )
                                        .child(match_display),
                                ),
                        ),
                );

            if let Some(err) = validation_err {
                banner = banner.child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.danger)
                        .child(err),
                );
            }

            banner.into_any_element()
        });

    let mut page = div().flex().flex_col().gap(px(16.)).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(section_header(
                "动作规则",
                if shell.compact {
                    "应用规则优先于全局动作。"
                } else {
                    "应用规则优先于全局动作。忽略的应用不识别手势。"
                },
                theme,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        action_btn("btn-add-app", "新增应用", false, theme).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.cancel_confirmation();
                                this.state.search_query.clear();
                                this.action_scroll.reset();
                                this.state.add_user_app();
                                this.show_app_editor = true;
                                this.focus_input(ActiveTextInput::AppMatch, window, cx);
                            },
                        )),
                    )
                    .when(selected_visible, |el| {
                        el.child(
                            action_btn("btn-new-act", "新建动作", true, theme)
                                .on_click(cx.listener(|this, _, w, cx| this.new_action(w, cx))),
                        )
                    }),
            ),
    );
    if visible_apps.is_empty() {
        return page
            .child(empty_state(
                "没有匹配的应用或动作",
                "清空搜索词，或输入应用名称、进程名、手势名。",
                theme,
            ))
            .into_any_element();
    }
    page = page.child(tabs);
    if !selected_visible {
        return page
            .child(empty_state(
                "选择应用",
                "选择上方的匹配结果以查看动作。",
                theme,
            ))
            .into_any_element();
    }
    if let Some(banner) = app_editor_banner {
        page = page.child(banner);
    }
    let list_height = if shell.compact {
        184.
    } else {
        (shell.viewport_height - 324.).clamp(240., 640.)
    };
    let mut list = shell
        .action_scroll
        .pane("action-results")
        .pr(px(16.))
        .max_h(px(list_height))
        .flex()
        .flex_col()
        .gap(px(4.));
    let mut count = 0;
    let mut show_editor = false;
    if let Some(app) = selected_app {
        let all = editing && state.active_input != Some(ActiveTextInput::ActionName)
            || q.is_empty()
            || app.name.to_ascii_lowercase().contains(&q)
            || app.match_string.to_ascii_lowercase().contains(&q);
        for (idx, act) in app.actions.iter().enumerate() {
            let active = idx == state.selected_action_idx;
            let editing_name = active && state.active_input == Some(ActiveTextInput::ActionName);
            let touch = touch_label(&act.gesture_name);
            if !all
                && !editing_name
                && !act.name.to_ascii_lowercase().contains(&q)
                && !act.gesture_name.to_ascii_lowercase().contains(&q)
                && !touch.as_ref().is_some_and(|label| label.contains(&q))
            {
                continue;
            }
            count += 1;
            show_editor |= active;
            let thumb = state
                .gestures
                .gestures()
                .iter()
                .find(|g| g.name == act.gesture_name)
                .and_then(|g| g.point_patterns.first());
            let status = if !act.is_enabled {
                Some(("停用", theme.muted))
            } else if !state
                .action_gesture_conflicts(state.selected_app_idx, idx)
                .is_empty()
            {
                Some(("冲突", theme.danger))
            } else if thumb.is_none() && touch.is_none() && !act.gesture_name.is_empty() {
                Some(("缺模板", theme.warning))
            } else if overridden_action(act).is_some() {
                Some(("覆盖", theme.accent))
            } else {
                None
            };
            let gesture = if act.gesture_name.is_empty() {
                "未绑定"
            } else {
                touch.as_deref().unwrap_or(&act.gesture_name)
            };
            let summary = match act.commands.iter().find(|cmd| cmd.is_enabled) {
                Some(cmd) if act.commands.len() == 1 => command_summary(cmd),
                Some(cmd) => format!("{} 步，先执行 {}", act.commands.len(), command_summary(cmd)),
                None if act.commands.is_empty() => "未配置命令".to_string(),
                None => "命令已停用".to_string(),
            };
            let list_summary = match summary.strip_prefix("快捷键：") {
                Some(keys) if act.name.contains(keys) => "快捷键",
                Some(keys) => keys,
                None => &summary,
            };
            let secondary_status = !shell.wide && !shell.compact;
            let mut row = focus_target(("act-row", idx))
                .role(gpui::Role::Button)
                .aria_label(format!("{}，{gesture}，{summary}", act.name))
                .aria_selected(active)
                .focus_visible(|s| s.border_color(theme.accent))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(if secondary_status { 7. } else { 12. }))
                .px(px(8.))
                .py(px(6.))
                .rounded(px(8.))
                .border_1()
                .border_color(if active {
                    theme.accent_soft
                } else {
                    theme.card
                })
                .bg(if active {
                    theme.accent_soft
                } else {
                    theme.card
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.card_hover))
                .on_click(cx.listener(move |this, event, w, cx| {
                    this.cancel_confirmation();
                    this.state.select_action(idx);
                    if this.compact {
                        this.detail_anchor.scroll_to(w, cx);
                        if matches!(event, gpui::ClickEvent::Keyboard(_)) {
                            this.focus_input(ActiveTextInput::ActionName, w, cx);
                        }
                    }
                    cx.notify();
                }));
            if let Some(pattern) = thumb {
                row = row.child(render_gesture_thumbnail(
                    pattern,
                    if secondary_status { 38. } else { 48. },
                    40.,
                    theme,
                    false,
                ));
            } else {
                row = row.child(
                    div()
                        .w(px(if secondary_status { 38. } else { 48. }))
                        .flex_shrink_0()
                        .flex()
                        .justify_center()
                        .when(touch.is_some(), |el| {
                            el.child(render_icon(IconKind::Touch, 24., theme.accent))
                        }),
                );
            }
            row = row.child(
                div()
                    .min_w(px(0.))
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if active {
                                theme.accent
                            } else if act.is_enabled {
                                theme.text
                            } else {
                                theme.muted
                            })
                            .child(if act.name.trim().is_empty() {
                                "未命名动作".to_owned()
                            } else {
                                act.name.clone()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .min_w(px(0.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_color(theme.muted)
                                    .text_size(px(theme.meta_px()))
                                    .child(if secondary_status && status.is_some() {
                                        gesture.to_owned()
                                    } else {
                                        format!("{gesture}    {list_summary}")
                                    }),
                            )
                            .when_some(
                                status.filter(|_| secondary_status),
                                |el, (label, color)| el.child(badge(label, color, theme)),
                            ),
                    ),
            );
            if let Some((label, color)) = status.filter(|_| !secondary_status) {
                row = row.child(badge(label, color, theme));
            }
            list = list.child(row);
        }
    }
    let detail = if show_editor || count == 0 {
        render_action_detail(
            shell,
            selected_action,
            selected_action.and_then(overridden_action),
            theme,
            cx,
        )
    } else {
        empty_state(
            "选择匹配的动作",
            "选择一条搜索结果，查看它的手势和命令。",
            theme,
        )
    };
    if count == 0 {
        return page.child(detail).into_any_element();
    }
    let rows = card(theme)
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .px(px(8.))
                .py(px(4.))
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child(format!("手势动作    {count}")),
        )
        .child(
            div().relative().child(list).child(shell.action_scroll.bar(
                "action-scrollbar",
                theme.muted,
                theme.accent,
            )),
        );
    let detail = card(theme)
        .id("action-detail")
        .anchor_scroll(Some(shell.detail_anchor.clone()))
        .min_w(px(0.))
        .child(detail);
    if shell.compact {
        page.child(rows).child(detail).into_any_element()
    } else {
        page.child(
            div()
                .flex()
                .items_start()
                .gap(px(16.))
                .child(rows.w(gpui::relative(0.32)).flex_shrink_0())
                .child(detail.flex_1()),
        )
        .into_any_element()
    }
}
