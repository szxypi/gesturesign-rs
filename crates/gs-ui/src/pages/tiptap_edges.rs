//! TouchPad TipTap & 4-Edge Click/Swipe Interactions page.

use crate::pages::common::{action_btn, badge, card, section_header, toggle_row};
use crate::shell::GestureSignShell;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{
    Action, AppRule, AppTargetKind, CommandSpec, EdgeInteractionRecognizer, EdgeSide,
    EdgeTriggerKind, MatchUsing, TouchPadTipTapRecognizer,
};
use gs_plugins::PluginKind;

/// Renders the TipTap finger combinations and 4-edge interaction matrix.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();

    let dirs = [("Left", "左"), ("Right", "右"), ("Up", "上"), ("Down", "下")];
    let mut tiptap_grid = div().flex().flex_col().gap(px(8.0));
    for held in 1..=3_usize {
        let mut row = div().flex().flex_wrap().gap(px(8.0));
        for (d_idx, (dir, dir_zh)) in dirs.iter().enumerate() {
            let g_name = TouchPadTipTapRecognizer::gesture_name(held, dir);
            let bound = state
                .apps
                .rules
                .iter()
                .find(|r| r.kind == AppTargetKind::Global)
                .and_then(|r| r.actions.iter().find(|a| a.gesture_name == g_name))
                .map(|a| a.name.clone());
            let id_hash = held * 10 + d_idx;
            let g_clone = g_name.clone();
            row = row.child(
                div()
                    .flex_1()
                    .min_w(px(190.0))
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(if bound.is_some() { theme.accent } else { theme.border })
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(theme.body_px()))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text)
                            .child(format!("按住 {held} 指 + 轻点{dir_zh}")),
                    )
                    .child(
                        div()
                            .text_size(px(theme.meta_px()))
                            .text_color(theme.muted)
                            .child(bound.unwrap_or_else(|| "未绑定动作".into())),
                    )
                    .child(
                        action_btn(("tt-bind", id_hash), "绑定智能关闭", false, theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                bind_global_special_gesture(this, &g_clone, "TipTap 动作", PluginKind::SmartClose);
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        tiptap_grid = tiptap_grid.child(row);
    }

    let edges = [
        (EdgeSide::Top, "上边缘"),
        (EdgeSide::Bottom, "下边缘"),
        (EdgeSide::Left, "左边缘"),
        (EdgeSide::Right, "右边缘"),
    ];
    let mut edge_cards = div().flex().flex_wrap().gap(px(10.0));
    for (e_idx, (side, label)) in edges.into_iter().enumerate() {
        for (k_idx, (kind, k_label, plugin)) in [
            (EdgeTriggerKind::Click, "点击", PluginKind::MediaPlayPause),
            (EdgeTriggerKind::Swipe, "滑动", PluginKind::Volume),
        ]
        .into_iter()
        .enumerate()
        {
            let g_name = EdgeInteractionRecognizer::gesture_name(true, side, kind);
            let bound = state
                .apps
                .rules
                .iter()
                .find(|r| r.kind == AppTargetKind::Global)
                .and_then(|r| r.actions.iter().find(|a| a.gesture_name == g_name))
                .map(|a| a.name.clone());
            let g_clone = g_name.clone();
            edge_cards = edge_cards.child(
                div()
                    .w(px(268.0))
                    .p(px(12.0))
                    .rounded(px(10.0))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(if bound.is_some() { theme.accent } else { theme.border })
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(theme.body_px()))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text)
                                    .child(format!("{label} • {k_label}")),
                            )
                            .child(badge(
                                if bound.is_some() { "已绑定" } else { "未设置" },
                                if bound.is_some() { theme.success } else { theme.muted },
                                theme,
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(theme.meta_px()))
                            .text_color(theme.muted)
                            .child(bound.unwrap_or(g_name)),
                    )
                    .child(
                        action_btn(("edge-bind", e_idx * 10 + k_idx), "一键绑定", false, theme)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                bind_global_special_gesture(this, &g_clone, label, plugin);
                                cx.notify();
                            })),
                    ),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(section_header(
            "TipTap 点按与边缘交互",
            "触控板与触摸屏增强功能（默认关闭，以鼠标右键手势为主；需要时可手动开启）。",
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(10.0))
                .child(
                    toggle_row(
                        "tog-tiptap",
                        "启用触控板 TipTap 点按",
                        "检测 1–3 指按住并配合四方向轻点（可选）",
                        state.config.tip_tap_enabled,
                        theme,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.config.tip_tap_enabled = !this.state.config.tip_tap_enabled;
                        this.state.sync_config();
                        cx.notify();
                    })),
                )
                .child(
                    toggle_row(
                        "tog-edges",
                        "启用四边边缘交互",
                        "支持触摸屏/触控板边缘点击及连续滑动调节音量或亮度（可选）",
                        state.config.edge_interactions_enabled,
                        theme,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.config.edge_interactions_enabled =
                            !this.state.config.edge_interactions_enabled;
                        this.state.sync_config();
                        cx.notify();
                    })),
                ),
        )
        .child(card(theme).child(tiptap_grid))
        .child(card(theme).child(edge_cards))
        .into_any_element()
}

fn bind_global_special_gesture(
    shell: &mut GestureSignShell,
    gesture_name: &str,
    action_title: &str,
    plugin: PluginKind,
) {
    let global_idx = shell
        .state
        .apps
        .rules
        .iter()
        .position(|r| r.kind == AppTargetKind::Global)
        .unwrap_or_else(|| {
            shell.state.apps.rules.insert(
                0,
                AppRule {
                    kind: AppTargetKind::Global,
                    name: "(全局动作)".into(),
                    group: String::new(),
                    match_using: MatchUsing::All,
                    match_string: String::new(),
                    is_regex: false,
                    is_enabled: true,
                    limit_number_of_fingers: 1,
                    block_touch_input_threshold: 0,
                    actions: Vec::new(),
                },
            );
            0
        });
    if let Some(global) = shell.state.apps.rules.get_mut(global_idx) {
        global.actions.retain(|a| a.gesture_name != gesture_name);
        global.actions.push(Action {
            name: format!("{action_title} ({gesture_name})"),
            gesture_name: gesture_name.into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![CommandSpec {
                name: action_title.into(),
                plugin_class: plugin.legacy_class_name().into(),
                plugin_filename: "GestureSign.CorePlugins.dll".into(),
                command_settings: if plugin == PluginKind::Volume {
                    r#"{"Method":0,"Percent":5}"#.into()
                } else {
                    String::new()
                },
                is_enabled: true,
            }],
            continuous_gesture: None,
            ignored_devices: 0,
        });
        shell.state.sync_apps();
    }
}
