//! Ignored Applications exclusion manager with preset software groups and batch disabling.

use crate::pages::common::{action_btn, badge, card, choice, empty_state, section_header};
use crate::pages::ignored_presets::{
    PRESET_GROUPS, add_ignored_batch, add_ignored_from_input, preset_group_stats, remove_ignored,
    set_ignored_enabled,
};
use crate::shell::GestureSignShell;
use crate::state::ActiveTextInput;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::AppTargetKind;

/// Renders the Ignored Applications view.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let is_editing_batch = state.active_input == Some(ActiveTextInput::BatchIgnored);
    let batch_text = state.batch_ignored_input.clone();
    let query_lower = state.search_query.trim().to_ascii_lowercase();

    let show_groups = shell.show_ignored_presets && query_lower.is_empty();

    let mut batch_input = shell
        .input_box(
            "batch-ignored-input",
            ActiveTextInput::BatchIgnored,
            "要忽略的进程名",
            &batch_text,
            cx,
        )
        .flex_1()
        .min_w(px(280.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .bg(theme.bg)
        .border_1()
        .border_color(if is_editing_batch {
            theme.accent
        } else {
            theme.border
        })
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(theme.body_px()))
                .text_color(if batch_text.is_empty() {
                    theme.muted
                } else {
                    theme.text
                })
                .child(shell.field_text(
                    ActiveTextInput::BatchIgnored,
                    &batch_text,
                    "例如 winword.exe, excel.exe",
                )),
        );

    if !batch_text.is_empty() {
        batch_input = batch_input.child(
            action_btn("btn-clear-batch-ignored", "清空", false, theme)
                .aria_label("清空进程名")
                .px(px(6.))
                .py(px(2.))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.state.batch_ignored_input.clear();
                    this.state.active_input = None;
                    this.focus_input(ActiveTextInput::BatchIgnored, window, cx);
                    cx.stop_propagation();
                })),
        );
    }

    let batch_card = card(theme)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .text_size(px(theme.subhead_px()))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("按进程名添加"),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(batch_input)
                .child(
                    action_btn("btn-batch-add-ignored", "添加到忽略列表", true, theme).on_click(
                        cx.listener(|this, _, _, cx| {
                            let raw = this.state.batch_ignored_input.clone();
                            let added =
                                add_ignored_from_input(&mut this.state.apps, "自定义批量", &raw);
                            if added > 0 {
                                this.state.batch_ignored_input.clear();
                                this.show_ignored_presets = false;
                                this.state.sync_apps();
                                this.state.status_banner =
                                    Some(format!("已将 {added} 个进程添加到忽略列表"));
                            } else {
                                this.state.status_banner =
                                    Some("未发现新的有效进程名（已忽略空项或重复项）".into());
                            }
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child("用空格、分号、逗号、竖线或换行分隔。自动补全 .exe 并去重。"),
        );

    let mut list = div().flex().flex_col();
    let mut total_ignored = 0_usize;
    let mut paused = 0_usize;
    let mut shown_ignored = 0_usize;
    for (idx, rule) in state.apps.rules.iter().enumerate() {
        if rule.kind != AppTargetKind::Ignored {
            continue;
        }
        total_ignored += 1;
        paused += usize::from(!rule.is_enabled);
        if show_groups {
            continue;
        }
        if !query_lower.is_empty() {
            let matches_query = rule.name.to_ascii_lowercase().contains(&query_lower)
                || rule.group.to_ascii_lowercase().contains(&query_lower)
                || rule
                    .match_string
                    .to_ascii_lowercase()
                    .contains(&query_lower);
            if !matches_query {
                continue;
            }
        }
        shown_ignored += 1;

        let mut meta_badges = div().flex().flex_wrap().items_center().gap(px(8.0)).child(
            div()
                .text_size(px(theme.body_px()))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.text)
                .min_w(px(0.))
                .max_w_full()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(rule.name.clone()),
        );
        if !rule.group.trim().is_empty() {
            meta_badges = meta_badges.child(
                div()
                    .max_w_full()
                    .text_ellipsis()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_color(theme.accent)
                    .bg(theme.accent_soft)
                    .rounded(px(5.))
                    .px(px(6.))
                    .py(px(2.))
                    .text_size(px(theme.meta_px()))
                    .child(rule.group.clone()),
            );
        }

        list = list.child(
            div()
                .py(px(12.))
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(meta_badges)
                        .child(
                            div()
                                .text_size(px(theme.meta_px()))
                                .text_color(theme.muted)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(format!(
                                    "{}    {}",
                                    match rule.match_using {
                                        gs_core::MatchUsing::Executable => "进程名",
                                        gs_core::MatchUsing::WindowTitle => "窗口标题",
                                        gs_core::MatchUsing::WindowClass => "窗口类名",
                                        gs_core::MatchUsing::TitleAndExecutable => "标题与进程名",
                                        gs_core::MatchUsing::All => "全部匹配",
                                    },
                                    rule.match_string
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(badge(
                            if rule.is_enabled {
                                "已忽略"
                            } else {
                                "已暂停"
                            },
                            if rule.is_enabled {
                                theme.warning
                            } else {
                                theme.muted
                            },
                            theme,
                        ))
                        .child(
                            action_btn(
                                ("ign-tog", idx),
                                if rule.is_enabled { "暂停" } else { "恢复" },
                                false,
                                theme,
                            )
                            .aria_description(rule.name.clone())
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if let Some(r) = this.state.apps.rules.get_mut(idx) {
                                        r.is_enabled = !r.is_enabled;
                                        this.state.sync_apps();
                                    }
                                    cx.notify();
                                },
                            )),
                        )
                        .child(shell.remove_button(
                            ("ign-del", idx),
                            "移除",
                            format!("忽略规则「{}」", rule.name),
                            cx,
                            move |this| {
                                let state = &mut this.state;
                                if remove_ignored(
                                    &mut state.apps,
                                    &mut state.selected_app_idx,
                                    Some(idx),
                                ) > 0
                                {
                                    state.sync_apps();
                                }
                            },
                        )),
                ),
        );
    }

    if show_groups {
        list = render_groups(shell, cx);
    } else if total_ignored == 0 {
        list = list.child(empty_state(
            "暂无忽略规则",
            "选择“常见软件分组”，或在上方输入进程名。",
            theme,
        ));
    } else if shown_ignored == 0 {
        list = list.child(empty_state(
            "未找到匹配的忽略规则",
            "清空顶部搜索框内容后即可查看全部已配置的忽略进程。",
            theme,
        ));
    }

    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(section_header(
                    "忽略应用",
                    "忽略列表内的应用保留原有鼠标操作。",
                    theme,
                ))
                .when(
                    total_ignored > 0 && query_lower.is_empty() && !show_groups,
                    |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .when(paused > 0, |el| {
                                    el.child(
                                        action_btn(
                                            "btn-enable-all-ign",
                                            "启用全部规则",
                                            false,
                                            theme,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                let updated = set_ignored_enabled(
                                                    &mut this.state.apps,
                                                    "",
                                                    true,
                                                );
                                                this.state.sync_apps();
                                                this.state.status_banner =
                                                    Some(format!("已启用 {updated} 条忽略规则"));
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                })
                                .when(paused < total_ignored, |el| {
                                    el.child(
                                        action_btn("btn-pause-all-ign", "全部暂停", false, theme)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let updated = set_ignored_enabled(
                                                    &mut this.state.apps,
                                                    "",
                                                    false,
                                                );
                                                this.state.sync_apps();
                                                this.state.status_banner =
                                                    Some(format!("已暂停 {updated} 条忽略规则"));
                                                cx.notify();
                                            })),
                                    )
                                })
                                .when(paused > 0, |el| {
                                    el.child(shell.remove_button(
                                        "btn-clear-paused-ign",
                                        "清除已暂停",
                                        format!("{paused} 条已暂停的忽略规则"),
                                        cx,
                                        |this| {
                                            let state = &mut this.state;
                                            let removed = remove_ignored(
                                                &mut state.apps,
                                                &mut state.selected_app_idx,
                                                None,
                                            );
                                            if removed > 0 {
                                                state.sync_apps();
                                            }
                                            state.status_banner = Some(format!(
                                                "已清除 {removed} 条已暂停的忽略规则"
                                            ));
                                        },
                                    ))
                                }),
                        )
                    },
                ),
        )
        .when(query_lower.is_empty(), |el| el.child(batch_card))
        .child(
            card(theme)
                .flex()
                .flex_col()
                .gap(px(12.))
                .when(query_lower.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                choice(
                                    "ignored-rules",
                                    format!("忽略规则    {total_ignored}"),
                                    !show_groups,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.show_ignored_presets = false;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                choice(
                                    "ignored-groups",
                                    format!("常见软件分组    {}", PRESET_GROUPS.len()),
                                    show_groups,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.show_ignored_presets = true;
                                        cx.notify();
                                    },
                                )),
                            )
                            .when(!show_groups && paused > 0, |row| {
                                row.child(badge(format!("已暂停 {paused} 条"), theme.muted, theme))
                            }),
                    )
                })
                .when(!query_lower.is_empty(), |el| {
                    el.child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(theme.subhead_px()))
                            .child(format!("忽略规则    {shown_ignored} / {total_ignored}")),
                    )
                })
                .child(list),
        )
        .into_any_element()
}

fn render_groups(shell: &GestureSignShell, cx: &Context<GestureSignShell>) -> gpui::Div {
    let state = &shell.state;
    let theme = state.theme();
    let mut presets_col = div().flex().flex_col().gap(px(6.)).child(
        div()
            .text_size(px(theme.meta_px()))
            .text_color(theme.muted)
            .child("按软件分组添加忽略规则。暂停规则后，应用恢复手势识别。"),
    );
    for (g_idx, preset) in PRESET_GROUPS.iter().enumerate() {
        let total = preset.processes.len();
        let (present, enabled) = preset_group_stats(&state.apps, preset);
        let group_id = preset.id;
        let processes = preset.processes;

        let mut actions_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(badge(
                format!("已忽略 {enabled}/{total}"),
                if enabled > 0 {
                    theme.warning
                } else {
                    theme.muted
                },
                theme,
            ));

        if present < total {
            actions_row = actions_row.child(
                action_btn(("ign-grp-add", g_idx), "忽略整组", false, theme)
                    .aria_description(group_id)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let added = add_ignored_batch(&mut this.state.apps, group_id, processes);
                        let resumed = set_ignored_enabled(&mut this.state.apps, group_id, true);
                        this.state.sync_apps();
                        this.state.status_banner = Some(format!(
                            "{group_id}：新增 {added} 条忽略规则，恢复 {resumed} 条规则"
                        ));
                        cx.notify();
                    })),
            );
        } else if enabled < present {
            actions_row = actions_row.child(
                action_btn(("ign-grp-en", g_idx), "恢复忽略", false, theme)
                    .aria_description(group_id)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let updated = set_ignored_enabled(&mut this.state.apps, group_id, true);
                        this.state.sync_apps();
                        this.state.status_banner =
                            Some(format!("{group_id}：已启用 {updated} 条忽略规则"));
                        cx.notify();
                    })),
            );
        }

        if enabled > 0 {
            actions_row = actions_row.child(
                action_btn(("ign-grp-pause", g_idx), "暂停该组", false, theme)
                    .aria_description(group_id)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let updated = set_ignored_enabled(&mut this.state.apps, group_id, false);
                        this.state.sync_apps();
                        this.state.status_banner =
                            Some(format!("{group_id}：已暂停 {updated} 条忽略规则"));
                        cx.notify();
                    })),
            );
        }

        presets_col = presets_col.child(
            div()
                .py(px(12.))
                .border_t_1()
                .border_color(theme.border)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(260.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(theme.body_px()))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(preset.id),
                        )
                        .child(
                            div()
                                .text_size(px(theme.meta_px()))
                                .text_color(theme.muted)
                                .child(preset.description),
                        ),
                )
                .child(actions_row),
        );
    }

    presets_col
}
