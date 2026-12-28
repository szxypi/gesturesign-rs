//! Ignored Applications exclusion manager with preset software groups and batch disabling.

use crate::pages::common::{action_btn, badge, card, danger_btn, empty_state, section_header};
use crate::pages::ignored_presets::{
    PRESET_GROUPS, add_ignored_batch, add_ignored_from_input, preset_group_stats,
    remove_paused_ignored, set_ignored_enabled,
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

    let mut presets_col = div().flex().flex_col().gap(px(10.0)).child(
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(theme.subhead_px()))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("常见软件分组"),
            )
            .child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("一键批量禁用 Word / Excel / WPS / 游戏 / IDE / 远程桌面等软件中的手势识别"),
            ),
    );

    for (g_idx, preset) in PRESET_GROUPS.iter().enumerate() {
        let total = preset.processes.len();
        let (present, enabled) = preset_group_stats(&state.apps, preset);
        let group_id = preset.id;
        let processes = preset.processes;

        let mut actions_row = div().flex().items_center().gap(px(8.0)).child(badge(
            format!("{enabled}/{total} 已禁用"),
            if enabled > 0 { theme.warning } else { theme.muted },
            theme,
        ));

        if present < total {
            actions_row = actions_row.child(
                action_btn(("ign-grp-add", g_idx), "一键批量禁用", true, theme).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let added = add_ignored_batch(&mut this.state.apps, group_id, processes);
                        let resumed = set_ignored_enabled(&mut this.state.apps, group_id, true);
                        this.state.sync_apps();
                        this.state.status_banner = Some(format!(
                            "{group_id}：新增 {added} 个禁用进程，启用 {resumed} 个已有规则"
                        ));
                        cx.notify();
                    }),
                ),
            );
        } else if enabled < present {
            actions_row = actions_row.child(
                action_btn(("ign-grp-en", g_idx), "全部启用", true, theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let updated = set_ignored_enabled(&mut this.state.apps, group_id, true);
                        this.state.sync_apps();
                        this.state.status_banner =
                            Some(format!("{group_id}：已启用 {updated} 条禁用规则"));
                        cx.notify();
                    },
                )),
            );
        }

        if enabled > 0 {
            actions_row = actions_row.child(
                action_btn(("ign-grp-pause", g_idx), "暂停该组", false, theme).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let updated = set_ignored_enabled(&mut this.state.apps, group_id, false);
                        this.state.sync_apps();
                        this.state.status_banner =
                            Some(format!("{group_id}：已暂停 {updated} 条禁用规则"));
                        cx.notify();
                    }),
                ),
            );
        }

        presets_col = presets_col.child(
            div()
                .p(px(12.0))
                .rounded(px(10.0))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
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

    let mut batch_input = div()
        .id("batch-ignored-input")
        .flex_1()
        .min_w(px(280.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .bg(theme.bg)
        .border_1()
        .border_color(if is_editing_batch { theme.accent } else { theme.border })
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.active_input = Some(ActiveTextInput::BatchIgnored);
            cx.notify();
        }))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(theme.body_px()))
                .text_color(if batch_text.is_empty() {
                    theme.muted
                } else {
                    theme.text
                })
                .child(state.field_text(
                    ActiveTextInput::BatchIgnored,
                    &batch_text,
                    "点击此处输入多个进程名，例如: winword.exe; excel.exe, powerpnt",
                    cx,
                )),
        );

    if !batch_text.is_empty() {
        batch_input = batch_input.child(
            div()
                .id("btn-clear-batch-ignored")
                .px(px(6.0))
                .rounded(px(999.0))
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .hover(|s| s.text_color(theme.text).bg(theme.card_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.batch_ignored_input.clear();
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child("×"),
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
                .child("批量禁用软件进程"),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(batch_input)
                .child(
                    action_btn("btn-batch-add-ignored", "批量加入禁用", true, theme).on_click(
                        cx.listener(|this, _, _, cx| {
                            let raw = this.state.batch_ignored_input.clone();
                            let added = add_ignored_from_input(
                                &mut this.state.apps,
                                "自定义批量",
                                &raw,
                            );
                            if added > 0 {
                                this.state.batch_ignored_input.clear();
                                this.state.sync_apps();
                                this.state.status_banner =
                                    Some(format!("已批量禁用 {added} 个进程"));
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
                .child("支持分号 ;、逗号 ,、竖线 |、换行或空格分隔，自动补全 .exe 后缀并去重。"),
        );

    let mut list = div().flex().flex_col().gap(px(8.0));
    let mut total_ignored = 0_usize;
    let mut shown_ignored = 0_usize;
    for (idx, rule) in state.apps.rules.iter().enumerate() {
        if rule.kind != AppTargetKind::Ignored {
            continue;
        }
        total_ignored += 1;
        if !query_lower.is_empty() {
            let matches_query = rule.name.to_ascii_lowercase().contains(&query_lower)
                || rule.group.to_ascii_lowercase().contains(&query_lower)
                || rule.match_string.to_ascii_lowercase().contains(&query_lower);
            if !matches_query {
                continue;
            }
        }
        shown_ignored += 1;

        let mut meta_badges = div().flex().items_center().gap(px(8.0)).child(
            div()
                .text_size(px(theme.body_px()))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.text)
                .child(rule.name.clone()),
        );
        if !rule.group.trim().is_empty() {
            meta_badges = meta_badges.child(badge(rule.group.clone(), theme.accent, theme));
        }

        list = list.child(
            div()
                .p(px(10.0))
                .rounded(px(8.0))
                .bg(theme.surface)
                .border_1()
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
                                    "{}: {}",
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
                            if rule.is_enabled { "已忽略" } else { "已暂停" },
                            if rule.is_enabled { theme.warning } else { theme.muted },
                            theme,
                        ))
                        .child(
                            action_btn(("ign-tog", idx), "切换状态", false, theme).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(r) = this.state.apps.rules.get_mut(idx) {
                                        r.is_enabled = !r.is_enabled;
                                        this.state.sync_apps();
                                    }
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(danger_btn(("ign-del", idx), "移除", theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if idx < this.state.apps.rules.len() {
                                    this.state.apps.rules.remove(idx);
                                    if this.state.selected_app_idx >= this.state.apps.rules.len() {
                                        this.state.selected_app_idx =
                                            this.state.apps.rules.len().saturating_sub(1);
                                    }
                                    this.state.sync_apps();
                                }
                                cx.notify();
                            }),
                        )),
                ),
        );
    }

    if total_ignored == 0 {
        list = list.child(empty_state(
            "暂无忽略规则",
            "可使用上方的常见软件分组一键禁用，或手动批量添加需要忽略的手势进程。",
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
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(section_header(
                    "忽略应用",
                    "添加需要暂停手势识别的应用（如 Word、Excel、游戏），支持分组一键禁用与批量输入进程名。",
                    theme,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            action_btn("btn-enable-all-ign", "全部启用", false, theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    let updated = set_ignored_enabled(&mut this.state.apps, "", true);
                                    this.state.sync_apps();
                                    this.state.status_banner =
                                        Some(format!("已启用 {updated} 条禁用规则"));
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(
                            action_btn("btn-pause-all-ign", "全部暂停", false, theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    let updated =
                                        set_ignored_enabled(&mut this.state.apps, "", false);
                                    this.state.sync_apps();
                                    this.state.status_banner =
                                        Some(format!("已暂停 {updated} 条禁用规则"));
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(danger_btn("btn-clear-paused-ign", "清除已暂停", theme).on_click(
                            cx.listener(|this, _, _, cx| {
                                let removed = remove_paused_ignored(&mut this.state.apps);
                                if this.state.selected_app_idx >= this.state.apps.rules.len() {
                                    this.state.selected_app_idx =
                                        this.state.apps.rules.len().saturating_sub(1);
                                }
                                this.state.sync_apps();
                                this.state.status_banner =
                                    Some(format!("已清除 {removed} 条已暂停的禁用规则"));
                                cx.notify();
                            }),
                        )),
                ),
        )
        .child(card(theme).child(presets_col))
        .child(batch_card)
        .child(card(theme).child(list))
        .into_any_element()
}
