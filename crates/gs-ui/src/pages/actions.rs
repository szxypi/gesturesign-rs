//! Actions page: application groups, bound gestures with thumbnails, and command chain editor.

use crate::pages::actions_detail::render_action_detail;
use crate::pages::common::{action_btn, badge, card, danger_btn, empty_state, section_header};
use crate::shell::GestureSignShell;
use crate::state::ActiveTextInput;
use crate::widgets::gesture_canvas::render_gesture_thumbnail;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{Action, AppRule, AppTargetKind, CommandSpec, MatchUsing};
use gs_plugins::PluginKind;

fn match_using_label(mode: MatchUsing) -> &'static str {
    match mode {
        MatchUsing::WindowClass => "匹配：窗口类名",
        MatchUsing::WindowTitle => "匹配：窗口标题",
        MatchUsing::Executable => "匹配：进程可执行文件",
        MatchUsing::TitleAndExecutable => "匹配：标题 + 进程",
        MatchUsing::All => "匹配：全部窗口",
    }
}

fn next_match_using(mode: MatchUsing) -> MatchUsing {
    match mode {
        MatchUsing::Executable => MatchUsing::WindowTitle,
        MatchUsing::WindowTitle => MatchUsing::WindowClass,
        MatchUsing::WindowClass => MatchUsing::TitleAndExecutable,
        MatchUsing::TitleAndExecutable | MatchUsing::All => MatchUsing::Executable,
    }
}

/// Renders the Actions management view (`App Groups` | `Actions` | `Command Chain`).
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let q = state.search_query.trim().to_ascii_lowercase();

    let visible_apps: Vec<(usize, &AppRule)> = state
        .apps
        .rules
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind != AppTargetKind::Ignored)
        .filter(|(_, r)| {
            q.is_empty()
                || r.name.to_ascii_lowercase().contains(&q)
                || r.match_string.to_ascii_lowercase().contains(&q)
                || r.actions
                    .iter()
                    .any(|a| a.name.to_ascii_lowercase().contains(&q) || a.gesture_name.to_ascii_lowercase().contains(&q))
        })
        .collect();

    let selected_app = state.apps.rules.get(state.selected_app_idx);
    let selected_action = selected_app.and_then(|r| r.actions.get(state.selected_action_idx));

    let mut app_list = div().flex().flex_col().gap(px(6.0));
    for (idx, rule) in visible_apps {
        let is_sel = idx == state.selected_app_idx;
        let count = rule.actions.len();
        let mut row = div()
            .id(("app-row", idx))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .bg(if is_sel { theme.accent_soft } else { theme.surface })
            .border_1()
            .border_color(if is_sel { theme.accent } else { theme.border })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.selected_app_idx = idx;
                this.state.selected_action_idx = 0;
                this.state.action_gesture_picker_open = false;
                if matches!(
                    this.state.active_input,
                    Some(
                        ActiveTextInput::AppName
                            | ActiveTextInput::AppMatch
                            | ActiveTextInput::ActionName
                    )
                ) {
                    this.state.active_input = None;
                }
                cx.notify();
            }))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(theme.body_px()))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(rule.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(theme.meta_px()))
                            .text_color(theme.muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(if rule.kind == AppTargetKind::Global {
                                "全局默认规则".to_string()
                            } else if rule.match_string.is_empty() {
                                "点击右侧编辑目标进程...".to_string()
                            } else {
                                rule.match_string.clone()
                            }),
                    ),
            );

        let mut row_right = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .flex_shrink_0()
            .child(badge(format!("{count}"), theme.accent, theme));

        if rule.kind == AppTargetKind::User {
            row_right = row_right.child(
                div()
                    .id(("del-app", idx))
                    .px(px(7.0))
                    .py(px(2.0))
                    .rounded(px(6.0))
                    .bg(theme.card)
                    .border_1()
                    .border_color(theme.danger)
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.danger)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.card_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.delete_app_rule(idx);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child("删除"),
            );
        }

        row = row.child(row_right);
        app_list = app_list.child(row);
    }

    let app_editor_banner: Option<AnyElement> = selected_app.map(|app| {
        let app_idx = state.selected_app_idx;
        if app.kind == AppTargetKind::Global {
            return card(theme)
                .p(px(12.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(theme.body_px()))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("(全局动作) — 对所有未被排除的软件与桌面生效"),
                        )
                        .child(
                            div()
                                .text_size(px(theme.meta_px()))
                                .text_color(theme.muted)
                                .child("点击“+ 新建动作”可直接新增全局手势，或点击“+ 新增应用”为特定软件单独绑定规则。"),
                        ),
                )
                .child(badge("系统全局规则", theme.accent, theme))
                .into_any_element();
        }

        let name_editing = state.active_input == Some(ActiveTextInput::AppName);
        let match_editing = state.active_input == Some(ActiveTextInput::AppMatch);
        let match_mode = app.match_using;

        card(theme)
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
                            .text_size(px(theme.body_px()))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("当前应用配置"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                action_btn(
                                    "btn-app-match-mode",
                                    match_using_label(match_mode),
                                    false,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(r) = this.state.apps.rules.get_mut(app_idx) {
                                            r.match_using = next_match_using(r.match_using);
                                            this.state.sync_apps();
                                        }
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                action_btn(
                                    "btn-app-toggle",
                                    if app.is_enabled { "停用应用" } else { "启用应用" },
                                    false,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(r) = this.state.apps.rules.get_mut(app_idx) {
                                            r.is_enabled = !r.is_enabled;
                                            this.state.sync_apps();
                                        }
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                danger_btn("btn-del-selected-app", "删除应用", theme).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.state.delete_app_rule(app_idx);
                                        cx.notify();
                                    }),
                                ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("app-name-input")
                            .flex_1()
                            .min_w(px(180.0))
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .bg(theme.surface)
                            .border_1()
                            .border_color(if name_editing { theme.accent } else { theme.border })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.active_input = Some(ActiveTextInput::AppName);
                                cx.notify();
                            }))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(theme.meta_px()))
                                    .text_color(theme.muted)
                                    .child("应用显示名称（点击输入）"),
                            )
                            .child(
                                div()
                                    .text_size(px(theme.body_px()))
                                    .text_color(if app.name.is_empty() { theme.muted } else { theme.text })
                                    .child(if app.name.is_empty() {
                                        "输入名称...".to_string()
                                    } else {
                                        app.name.clone()
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("app-match-input")
                            .flex_1()
                            .min_w(px(220.0))
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .bg(theme.surface)
                            .border_1()
                            .border_color(if match_editing { theme.accent } else { theme.border })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.active_input = Some(ActiveTextInput::AppMatch);
                                cx.notify();
                            }))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(theme.meta_px()))
                                    .text_color(theme.muted)
                                    .child("匹配进程/窗口（多个用 | 分隔，点击输入）"),
                            )
                            .child(
                                div()
                                    .text_size(px(theme.body_px()))
                                    .text_color(if app.match_string.is_empty() {
                                        theme.muted
                                    } else {
                                        theme.text
                                    })
                                    .child(if app.match_string.is_empty() {
                                        "例如: wechat.exe 或 chrome.exe...".to_string()
                                    } else {
                                        app.match_string.clone()
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    });

    let mut action_list = div().flex().flex_col().gap(px(8.0));
    let mut visible_actions = 0_usize;
    if let Some(app) = selected_app {
        for (a_idx, act) in app.actions.iter().enumerate() {
            if !q.is_empty()
                && !act.name.to_ascii_lowercase().contains(&q)
                && !act.gesture_name.to_ascii_lowercase().contains(&q)
                && !app.name.to_ascii_lowercase().contains(&q)
            {
                continue;
            }
            visible_actions += 1;
            let is_sel = a_idx == state.selected_action_idx;
            let thumb = state
                .gestures
                .gestures()
                .iter()
                .find(|g| g.name == act.gesture_name)
                .and_then(|g| g.point_patterns.first())
                .map(|pat| {
                    render_gesture_thumbnail(
                        pat,
                        64.0,
                        48.0,
                        theme,
                        state.config.accessibility_trail_numbers,
                    )
                });

            let mut row = div()
                .id(("act-row", a_idx))
                .p(px(10.0))
                .rounded(px(8.0))
                .bg(if is_sel { theme.accent_soft } else { theme.surface })
                .border_1()
                .border_color(if is_sel { theme.accent } else { theme.border })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.selected_action_idx = a_idx;
                    this.state.action_gesture_picker_open = false;
                    cx.notify();
                }))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0));

            let mut left = div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .flex()
                .items_center()
                .gap(px(10.0));
            if let Some(t) = thumb {
                left = left.child(div().flex_shrink_0().child(t));
            }
            left = left.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(theme.body_px()))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(act.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(theme.meta_px()))
                            .text_color(theme.muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(format!(
                                "{} • {} 步命令",
                                if act.gesture_name.is_empty() {
                                    "未绑定手势"
                                } else {
                                    act.gesture_name.as_str()
                                },
                                act.commands.len()
                            )),
                    ),
            );
            row = row.child(left).child(badge(
                if act.is_enabled { "已启用" } else { "已停用" },
                if act.is_enabled { theme.success } else { theme.muted },
                theme,
            ));
            action_list = action_list.child(row);
        }
    }
    if visible_actions == 0 {
        action_list = action_list.child(empty_state(
            "暂无匹配动作",
            "点击上方“+ 新建动作”或清空顶部搜索条件以创建手势绑定。",
            theme,
        ));
    }

    let detail_panel = render_action_detail(state, selected_action, theme, cx);

    let mut right_workspace = div()
        .flex_1()
        .min_w(px(260.0))
        .flex()
        .flex_col()
        .gap(px(12.0));
    if let Some(banner) = app_editor_banner {
        right_workspace = right_workspace.child(banner);
    }
    right_workspace = right_workspace.child(
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(14.0))
            .child(card(theme).flex_1().min_w(px(250.0)).overflow_hidden().child(action_list))
            .child(card(theme).flex_1().min_w(px(280.0)).overflow_hidden().child(detail_panel)),
    );

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(section_header(
                    "动作与规则管理",
                    "默认优先使用鼠标右键绘制单笔手势，支持按应用程序分组配置多步命令链。",
                    theme,
                ))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            action_btn("btn-add-app", "+ 新增应用", false, theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.state.add_user_app();
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(
                            action_btn("btn-new-act", "+ 新建动作", true, theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    let default_gest = this
                                        .state
                                        .gestures
                                        .gestures()
                                        .first()
                                        .map_or_else(String::new, |g| g.name.clone());
                                    if let Some(app) =
                                        this.state.apps.rules.get_mut(this.state.selected_app_idx)
                                    {
                                        app.actions.insert(
                                            0,
                                            Action {
                                                name: "新建动作".into(),
                                                gesture_name: default_gest,
                                                condition: String::new(),
                                                is_enabled: true,
                                                activate_window: None,
                                                commands: vec![CommandSpec {
                                                    name: "复制 (Ctrl+C)".into(),
                                                    plugin_class: PluginKind::HotKey
                                                        .legacy_class_name()
                                                        .into(),
                                                    plugin_filename: "GestureSign.CorePlugins.dll"
                                                        .into(),
                                                    command_settings:
                                                        r#"{"Control":true,"KeyCode":[67]}"#.into(),
                                                    is_enabled: true,
                                                }],
                                                continuous_gesture: None,
                                                ignored_devices: 0,
                                            },
                                        );
                                        this.state.selected_action_idx = 0;
                                        this.state.action_gesture_picker_open = true;
                                        this.state.pad_strokes.clear();
                                        this.state.active_pad_stroke.clear();
                                        this.state.pad_preview_match = None;
                                        this.state.sync_apps();
                                        this.state.status_banner = Some(
                                            "已新建动作，请在右侧选择手势模板或手绘新手势并绑定".into(),
                                        );
                                    }
                                    cx.notify();
                                }),
                            ),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(14.0))
                .child(card(theme).w(px(276.0)).flex_shrink_0().overflow_hidden().child(app_list))
                .child(right_workspace),
        )
        .into_any_element()
}
