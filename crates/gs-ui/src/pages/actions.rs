//! Actions page: application groups, conflict-aware action list, and rule/command editor.

use crate::pages::actions_detail::render_action_detail;
use crate::pages::common::{action_btn, badge, card, danger_btn, empty_state, section_header};
use crate::shell::GestureSignShell;
use crate::state::{ActiveTextInput, UiState};
use crate::widgets::gesture_canvas::render_gesture_thumbnail;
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

    let all_non_ignored_count = state
        .apps
        .rules
        .iter()
        .filter(|r| r.kind != AppTargetKind::Ignored)
        .count();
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
                || r.actions.iter().any(|a| {
                    a.name.to_ascii_lowercase().contains(&q)
                        || a.gesture_name.to_ascii_lowercase().contains(&q)
                })
        })
        .collect();

    let selected_app = state
        .apps
        .rules
        .get(state.selected_app_idx)
        .filter(|r| r.kind != AppTargetKind::Ignored);
    let selected_action = selected_app.and_then(|r| r.actions.get(state.selected_action_idx));

    let mut app_list = div().flex().flex_col().gap(px(6.0)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .pb(px(4.0))
            .child(
                div()
                    .text_size(px(theme.meta_px()))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.muted)
                    .child(format!("应用规则（{all_non_ignored_count}）")),
            )
            .child(badge("优先于全局", theme.accent, theme)),
    );

    if visible_apps.is_empty() {
        app_list = app_list.child(empty_state(
            "无匹配应用",
            "清空顶部搜索词或点击“+ 新增应用”。",
            theme,
        ));
    }

    for (idx, rule) in visible_apps {
        let is_sel = idx == state.selected_app_idx;
        let is_confirm_del = state.confirm_delete_app == Some(idx);
        let validation_err = UiState::validate_app_match(rule);
        let match_count = if q.is_empty() {
            rule.actions.len()
        } else {
            rule.actions
                .iter()
                .filter(|a| {
                    a.name.to_ascii_lowercase().contains(&q)
                        || a.gesture_name.to_ascii_lowercase().contains(&q)
                })
                .count()
        };

        let mut row_right_actions = div().flex().items_center().gap(px(4.0)).flex_shrink_0();
        if !rule.is_enabled && rule.kind == AppTargetKind::User {
            row_right_actions = row_right_actions.child(badge("停用", theme.muted, theme));
        } else if validation_err.is_some() {
            row_right_actions = row_right_actions.child(badge("待填", theme.danger, theme));
        }

        if rule.kind == AppTargetKind::User {
            row_right_actions = row_right_actions.child(
                div()
                    .id(("del-app", idx))
                    .px(px(7.0))
                    .py(px(2.0))
                    .rounded(px(6.0))
                    .bg(if is_confirm_del {
                        theme.danger
                    } else {
                        theme.card
                    })
                    .border_1()
                    .border_color(theme.danger)
                    .text_size(px(theme.meta_px()))
                    .text_color(if is_confirm_del {
                        theme.card
                    } else {
                        theme.danger
                    })
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.state.confirm_delete_app == Some(idx) {
                            this.state.delete_app_rule(idx);
                        } else {
                            this.state.confirm_delete_app = Some(idx);
                            this.state.status_banner =
                                Some("再次点击“确认?”以删除该应用规则（Esc 取消）".into());
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(if is_confirm_del { "确认?" } else { "删除" }),
            );
        }

        let subtitle = if rule.kind == AppTargetKind::Global {
            "全局默认规则".to_string()
        } else if let Some(err) = validation_err {
            err
        } else {
            rule.match_string.clone()
        };

        let row = div()
            .id(("app-row", idx))
            .px(px(10.0))
            .py(px(9.0))
            .rounded(px(8.0))
            .bg(if is_sel { theme.accent_soft } else { theme.surface })
            .border_1()
            .border_color(if is_sel { theme.accent } else { theme.border })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.select_app(idx);
                cx.notify();
            }))
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(theme.body_px()))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(if rule.is_enabled || rule.kind == AppTargetKind::Global {
                                theme.text
                            } else {
                                theme.muted
                            })
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(rule.name.clone()),
                    )
                    .child(badge(
                        if q.is_empty() {
                            format!("{match_count}")
                        } else {
                            format!("匹配{match_count}")
                        },
                        if q.is_empty() { theme.accent } else { theme.success },
                        theme,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(theme.meta_px()))
                            .text_color(theme.muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(subtitle),
                    )
                    .child(row_right_actions),
            );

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
                                .child("点击“+ 新建动作”新增全局手势，或点击“+ 新增应用”为特定软件定制规则（自动优先于全局）。"),
                        ),
                )
                .child(badge("系统全局规则", theme.accent, theme))
                .into_any_element();
        }

        let name_editing = state.active_input == Some(ActiveTextInput::AppName);
        let match_editing = state.active_input == Some(ActiveTextInput::AppMatch);
        let is_confirm_del = state.confirm_delete_app == Some(app_idx);
        let validation_err = UiState::validate_app_match(app);

        let name_display = if app.name.is_empty() {
            if name_editing { "▏".into() } else { "输入名称...".into() }
        } else if name_editing {
            format!("{}▏", app.name)
        } else {
            app.name.clone()
        };
        let match_display = if app.match_string.is_empty() {
            if match_editing {
                "▏".into()
            } else {
                "例如: wechat.exe|chrome.exe".into()
            }
        } else if match_editing {
            format!("{}▏", app.match_string)
        } else {
            app.match_string.clone()
        };

        let mut mode_row = div().flex().flex_wrap().items_center().gap(px(6.0)).child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child("匹配方式："),
        );
        for (i, &(mode, label)) in MATCH_MODES.iter().enumerate() {
            mode_row = mode_row.child(
                action_btn(("app-mode", i), label, app.match_using == mode, theme).on_click(
                    cx.listener(move |this, _, _, cx| {
                        if let Some(r) = this.state.apps.rules.get_mut(app_idx) {
                            r.match_using = mode;
                            this.state.sync_apps();
                        }
                        cx.notify();
                    }),
                ),
            );
        }
        mode_row = mode_row.child(
            action_btn("btn-app-regex", if app.is_regex { "✓ 正则匹配" } else { "正则匹配" }, app.is_regex, theme)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(r) = this.state.apps.rules.get_mut(app_idx) {
                        r.is_regex = !r.is_regex;
                        this.state.sync_apps();
                    }
                    cx.notify();
                })),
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
                                    .child("当前应用配置"),
                            )
                            .child(badge(
                                if app.is_enabled { "已启用" } else { "已停用" },
                                if app.is_enabled { theme.success } else { theme.muted },
                                theme,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                action_btn(
                                    "btn-app-toggle",
                                    if app.is_enabled { "停用应用" } else { "启用应用" },
                                    !app.is_enabled,
                                    theme,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(r) = this.state.apps.rules.get_mut(app_idx) {
                                        r.is_enabled = !r.is_enabled;
                                        this.state.sync_apps();
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                danger_btn(
                                    "btn-del-selected-app",
                                    if is_confirm_del { "确认删除?" } else { "删除应用" },
                                    theme,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.state.confirm_delete_app == Some(app_idx) {
                                        this.state.delete_app_rule(app_idx);
                                    } else {
                                        this.state.confirm_delete_app = Some(app_idx);
                                        this.state.status_banner = Some(
                                            "再次点击“确认删除?”以删除该应用规则（Esc 取消）".into(),
                                        );
                                    }
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(mode_row)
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
                                    .child(if name_editing {
                                        "应用显示名称（Enter保存）"
                                    } else {
                                        "应用显示名称（点击输入）"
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
                        div()
                            .id("app-match-input")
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
                                    .child(if app.is_regex {
                                        "正则表达式匹配（不区分大小写，支持 Ctrl+V 粘贴）"
                                    } else {
                                        "匹配目标（多个用 | 或 , 分隔，支持 Ctrl+V 粘贴）"
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(theme.body_px()))
                                    .text_color(if app.match_string.is_empty() && !match_editing {
                                        theme.muted
                                    } else {
                                        theme.text
                                    })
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

    let mut action_list = div().flex().flex_col().gap(px(8.0));
    let mut visible_actions = 0_usize;
    if let Some(app) = selected_app {
        let app_idx = state.selected_app_idx;
        action_list = action_list.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(px(2.0))
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.muted)
                        .child(format!("手势动作列表（{}）", app.actions.len())),
                ),
        );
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
            let has_conflict = !state.action_gesture_conflicts(app_idx, a_idx).is_empty();
            let has_override = act.is_enabled
                && state
                    .global_override_name(app_idx, &act.gesture_name)
                    .is_some();
            let bound = state
                .gestures
                .gestures()
                .iter()
                .find(|g| g.name == act.gesture_name);
            let missing_tpl = !act.gesture_name.trim().is_empty() && bound.is_none();
            let thumb = bound
                .and_then(|g| g.point_patterns.first())
                .map(|pat| {
                    render_gesture_thumbnail(
                        pat,
                        56.0,
                        42.0,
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
                .border_color(if is_sel {
                    theme.accent
                } else if has_conflict {
                    theme.danger
                } else {
                    theme.border
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.select_action(a_idx);
                    cx.notify();
                }))
                .flex()
                .items_center()
                .gap(px(10.0));

            if let Some(t) = thumb {
                row = row.child(div().flex_shrink_0().child(t));
            }

            let mut status_badges = div().flex().items_center().gap(px(4.0)).flex_shrink_0();
            if has_conflict {
                status_badges = status_badges.child(badge("冲突", theme.danger, theme));
            } else if missing_tpl {
                status_badges = status_badges.child(badge("缺模板", theme.warning, theme));
            } else if has_override {
                status_badges = status_badges.child(badge("覆盖", theme.accent, theme));
            }

            row = row.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_size(px(theme.body_px()))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if act.is_enabled { theme.text } else { theme.muted })
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(act.name.clone()),
                            )
                            .child(badge(
                                if act.is_enabled { "启用" } else { "停用" },
                                if act.is_enabled { theme.success } else { theme.muted },
                                theme,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_size(px(theme.meta_px()))
                                    .text_color(theme.muted)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(format!(
                                        "{} • {} 步",
                                        if act.gesture_name.is_empty() {
                                            "未绑定手势"
                                        } else {
                                            act.gesture_name.as_str()
                                        },
                                        act.commands.len()
                                    )),
                            )
                            .child(status_badges),
                    ),
            );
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
            .child(
                card(theme)
                    .flex_1()
                    .min_w(px(260.0))
                    .max_w(px(330.0))
                    .overflow_hidden()
                    .child(action_list),
            )
            .child(
                card(theme)
                    .flex_1()
                    .min_w(px(350.0))
                    .overflow_hidden()
                    .child(detail_panel),
            ),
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
                    "默认优先使用鼠标右键绘制单笔手势，支持按应用定制规则、冲突检测与多步命令链。",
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
                                    this.state.create_new_action();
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
                .child(card(theme).w(px(268.0)).flex_shrink_0().overflow_hidden().child(app_list))
                .child(right_workspace),
        )
        .into_any_element()
}
