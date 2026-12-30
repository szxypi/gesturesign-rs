//! TouchPad TipTap & 4-Edge Click/Swipe Interactions page.

use crate::pages::common::{card, section_header, toggle_row};
use crate::shell::GestureSignShell;
use crate::widgets::scroll::focus_target;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{
    Action, AppRule, AppTargetKind, CommandSpec, EdgeInteractionRecognizer, EdgeSide,
    EdgeTriggerKind, MatchUsing, TouchPadTipTapRecognizer,
};
use gs_plugins::PluginKind;

/// These bindings are recognized directly from touch contacts. They need no stroke template.
pub(super) fn touch_label(name: &str) -> Option<String> {
    if let Some(tap) = name.strip_prefix("TouchPadTipTap.") {
        let (held, direction) = match tap.split_once('.') {
            Some(("Hold2", dir)) => (2, dir),
            Some(("Hold3", dir)) => (3, dir),
            None => (1, tap),
            _ => return None,
        };
        let side = match direction {
            "Left" => "左",
            "Right" => "右",
            "Up" => "上",
            "Down" => "下",
            _ => return None,
        };
        return Some(format!("按住 {held} 指，向{side}轻点"));
    }
    let (device, edge) = name.split_once('.')?;
    if !matches!(device, "TouchPadEdge" | "TouchScreenEdge") {
        return None;
    }
    let (side, kind) = edge.split_once('.')?;
    let side = match side {
        "Left" => "左",
        "Right" => "右",
        "Top" => "上",
        "Bottom" => "下",
        _ => return None,
    };
    let kind = match kind {
        "Click" => "点击",
        "Swipe" => "滑动",
        _ => return None,
    };
    Some(format!("{side}边缘{kind}"))
}

fn binding(
    shell: &GestureSignShell,
    id: (&'static str, usize),
    gesture: String,
    label: &str,
    command: &'static str,
    plugin: PluginKind,
    cx: &Context<GestureSignShell>,
) -> AnyElement {
    let theme = shell.state.theme();
    let mut current = shell
        .state
        .apps
        .rules
        .iter()
        .find(|app| app.kind == AppTargetKind::Global)
        .into_iter()
        .flat_map(|app| &app.actions)
        .filter(|action| action.gesture_name == gesture);
    let first = current.next();
    let subject = touch_label(&gesture).unwrap_or_else(|| gesture.clone());
    let caption = if let Some(action) = first {
        let extra = current.count();
        if extra > 0 {
            format!("共 {} 个动作", extra + 1)
        } else if !action.is_enabled {
            "已停用".into()
        } else if action.commands.len() == 1
            && action.commands[0].plugin_class == plugin.legacy_class_name()
            && action.name == format!("{subject} · {command}")
        {
            command.to_owned()
        } else if action.name.is_empty() {
            "已绑定".into()
        } else {
            action.name.clone()
        }
    } else if plugin == PluginKind::SmartClose {
        "未绑定".into()
    } else {
        format!("绑定{command}")
    };
    let accessible_name = format!("{subject}，{caption}");
    let render = |id: gpui::ElementId, armed: bool| {
        let color = if armed {
            theme.danger
        } else if first.is_some() {
            theme.accent
        } else {
            theme.text
        };
        focus_target(id)
            .role(gpui::Role::Button)
            .aria_label(accessible_name)
            .aria_description(if armed {
                format!("确认替换为{command}")
            } else {
                format!("绑定{command}")
            })
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .px(px(10.))
            .py(px(8.))
            .border_1()
            .rounded(px(8.))
            .cursor_pointer()
            .bg(if first.is_some() {
                theme.accent_soft
            } else {
                theme.card
            })
            .border_color(if first.is_some() { color } else { theme.border })
            .hover(|s| s.border_color(theme.accent).bg(theme.card_hover))
            .focus_visible(|s| s.border_color(theme.text).bg(theme.card_hover))
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_size(px(theme.body_px()))
                    .text_color(color)
                    .child(label.to_owned()),
            )
            .child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(if armed { theme.danger } else { theme.muted })
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .overflow_hidden()
                    .child(if armed {
                        "确认替换".to_owned()
                    } else {
                        caption
                    }),
            )
    };
    let prompt = format!("将“{subject}”的现有动作替换为“{command}”？按 Esc 取消。");
    let apply = move |this: &mut GestureSignShell| {
        bind_global_special_gesture(this, &gesture, &subject, command, plugin);
    };
    if first.is_some() {
        shell
            .confirm_button(id, prompt, render, cx, apply)
            .into_any_element()
    } else {
        render(id.into(), false)
            .on_click(cx.listener(move |this, _, _, cx| {
                apply(this);
                cx.notify();
            }))
            .into_any_element()
    }
}

/// Renders the TipTap combinations and four edge bindings.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let row = |title: String| {
        div().flex().items_center().gap(px(8.)).child(
            div()
                .w(px(if theme.large_controls { 84. } else { 72. }))
                .flex_shrink_0()
                .text_size(px(theme.body_px()))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(title),
        )
    };
    let mut tiptap_grid = div().flex().flex_col().gap(px(8.));
    for held in 1..=3_usize {
        let mut line = row(format!("按住 {held} 指"));
        for (idx, (dir, name)) in [
            ("Left", "向左轻点"),
            ("Right", "向右轻点"),
            ("Up", "向上轻点"),
            ("Down", "向下轻点"),
        ]
        .into_iter()
        .enumerate()
        {
            line = line.child(binding(
                shell,
                ("tt-bind", held * 10 + idx),
                TouchPadTipTapRecognizer::gesture_name(held, dir),
                name,
                "智能关闭",
                PluginKind::SmartClose,
                cx,
            ));
        }
        tiptap_grid = tiptap_grid.child(line);
    }
    let mut edge_cards = div().flex().flex_col().gap(px(8.));
    for (idx, (side, title)) in [
        (EdgeSide::Top, "上边缘"),
        (EdgeSide::Bottom, "下边缘"),
        (EdgeSide::Left, "左边缘"),
        (EdgeSide::Right, "右边缘"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut line = row(title.into());
        for (kind_idx, (kind, name, command, plugin)) in [
            (
                EdgeTriggerKind::Click,
                "点击",
                "播放或暂停",
                PluginKind::MediaPlayPause,
            ),
            (
                EdgeTriggerKind::Swipe,
                "滑动",
                "音量增加 5%",
                PluginKind::Volume,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            line = line.child(binding(
                shell,
                ("edge-bind", idx * 10 + kind_idx),
                EdgeInteractionRecognizer::gesture_name(true, side, kind),
                name,
                command,
                plugin,
                cx,
            ));
        }
        edge_cards = edge_cards.child(line);
    }

    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(section_header(
            "点按与边缘",
            "选择一个组合来绑定全局动作。已有绑定需再次确认才能替换。",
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
                        "触控板点按",
                        "按住 1 至 3 指，再向指定方向轻点",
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
                        "边缘手势",
                        "在触控板边缘点击或滑动",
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
        .child(
            card(theme)
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_size(px(theme.subhead_px()))
                        .child("点按组合"),
                )
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .child("选择一个方向，绑定“智能关闭”。"),
                )
                .child(tiptap_grid),
        )
        .child(
            card(theme)
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_size(px(theme.subhead_px()))
                        .child("边缘动作"),
                )
                .child(edge_cards),
        )
        .into_any_element()
}

fn bind_global_special_gesture(
    shell: &mut GestureSignShell,
    gesture_name: &str,
    subject: &str,
    command: &str,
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
        let selected = shell.state.selected_action_idx;
        let replacing_selected = global
            .actions
            .get(selected)
            .is_some_and(|a| a.gesture_name == gesture_name);
        let prior = global
            .actions
            .iter()
            .take(selected)
            .filter(|a| a.gesture_name == gesture_name)
            .count();
        global.actions.retain(|a| a.gesture_name != gesture_name);
        global.actions.push(Action {
            name: format!("{subject} · {command}"),
            gesture_name: gesture_name.into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![CommandSpec {
                name: command.into(),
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
        if shell.state.selected_app_idx == global_idx && (replacing_selected || prior > 0) {
            let next = if replacing_selected {
                global.actions.len() - 1
            } else {
                selected - prior
            };
            shell.state.select_action(next);
        }
        shell.state.sync_apps();
        shell.state.status_banner = Some(format!("已将“{subject}”绑定到“{command}”。"));
    }
}
