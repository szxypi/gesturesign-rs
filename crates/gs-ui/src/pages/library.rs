//! Curated Action Library & one-click preset installer.

use crate::pages::actions_commands::{command_preview, command_summary};
use crate::pages::common::{action_btn, card, section_header};
use crate::shell::GestureSignShell;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{Action, CommandSpec};
use gs_plugins::PluginKind;

struct PresetEntry {
    title: &'static str,
    gesture: &'static str,
    category: &'static str,
    plugin: PluginKind,
    settings: &'static str,
}

const PRESETS: &[PresetEntry] = &[
    PresetEntry {
        title: "Chrome / 浏览器：关闭标签页",
        gesture: "L形",
        category: "Chrome",
        plugin: PluginKind::HotKey,
        settings: r#"{"Control":true,"KeyCode":[87]}"#,
    },
    PresetEntry {
        title: "Chrome / 浏览器：恢复关闭标签页",
        gesture: "反L形",
        category: "Chrome",
        plugin: PluginKind::HotKey,
        settings: r#"{"Control":true,"Shift":true,"KeyCode":[84]}"#,
    },
    PresetEntry {
        title: "Chrome / 浏览器：下一标签页",
        gesture: "上右滑",
        category: "Chrome",
        plugin: PluginKind::HotKey,
        settings: r#"{"Control":true,"KeyCode":[9]}"#,
    },
    PresetEntry {
        title: "Chrome / 浏览器：上一标签页",
        gesture: "上左滑",
        category: "Chrome",
        plugin: PluginKind::HotKey,
        settings: r#"{"Control":true,"Shift":true,"KeyCode":[9]}"#,
    },
    PresetEntry {
        title: "Chrome / 浏览器：强制刷新",
        gesture: "下上滑",
        category: "Chrome",
        plugin: PluginKind::HotKey,
        settings: r#"{"Control":true,"Shift":true,"KeyCode":[82]}"#,
    },
    PresetEntry {
        title: "Chrome / 浏览器：无痕窗口",
        gesture: "V形",
        category: "Chrome",
        plugin: PluginKind::HotKey,
        settings: r#"{"Control":true,"Shift":true,"KeyCode":[78]}"#,
    },
    PresetEntry {
        title: "复制选中内容 (Ctrl+C)",
        gesture: "L形",
        category: "全局编辑",
        plugin: PluginKind::HotKey,
        settings: r#"{"Control":true,"KeyCode":[67]}"#,
    },
    PresetEntry {
        title: "增大音量 (+10%)",
        gesture: "上滑",
        category: "系统音量",
        plugin: PluginKind::Volume,
        settings: r#"{"Method":0,"Percent":10}"#,
    },
    PresetEntry {
        title: "返回桌面 (Win+D)",
        gesture: "左右滑",
        category: "系统窗口",
        plugin: PluginKind::HotKey,
        settings: r#"{"Windows":true,"KeyCode":[68]}"#,
    },
    PresetEntry {
        title: "打开或切换 Chrome 浏览器",
        gesture: "G形",
        category: "浏览器",
        plugin: PluginKind::LaunchApp,
        settings: r#"{"Path":"chrome.exe","Arguments":"","ActivateIfRunning":true}"#,
    },
];

/// Renders the Action Library & Preset Store page.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let target = state.apps.rules.get(state.selected_app_idx);
    let target_app = target.map_or("全局动作", |r| r.name.as_str());

    let mut cards = card(theme).py(px(8.)).flex().flex_col();
    for (idx, preset) in PRESETS.iter().enumerate() {
        let thumb = state
            .gestures
            .gestures()
            .iter()
            .find(|g| g.name == preset.gesture)
            .and_then(|g| g.point_patterns.first());
        let command = CommandSpec {
            name: preset.title.into(),
            plugin_class: preset.plugin.legacy_class_name().into(),
            plugin_filename: "GestureSign.CorePlugins.dll".into(),
            command_settings: preset.settings.into(),
            is_enabled: true,
        };
        let title = preset
            .title
            .split_once('：')
            .map_or(preset.title, |(_, label)| label);
        let title = title.split_once(" (").map_or(title, |(label, _)| label);
        let conflict = target.and_then(|app| {
            app.actions
                .iter()
                .find(|a| a.is_enabled && a.gesture_name == preset.gesture)
        });
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(if shell.compact { 10. } else { 16. }))
            .py(px(12.))
            .border_color(theme.border)
            .when(idx > 0, |el| el.border_t_1());
        if let Some(pat) = thumb {
            row = row.child(crate::widgets::gesture_canvas::render_gesture_thumbnail(
                pat, 64., 44., theme, false,
            ));
        } else {
            row = row.child(
                div()
                    .w(px(64.))
                    .flex_shrink_0()
                    .text_color(theme.warning)
                    .text_size(px(theme.meta_px()))
                    .child("缺模板"),
            );
        }
        cards = cards.child(
            row.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                    .child(
                        div()
                            .text_size(px(theme.meta_px()))
                            .text_color(theme.muted)
                            .child(format!("{}    {}", preset.category, preset.gesture)),
                    )
                    .when(shell.compact, |el| {
                        el.child(
                            div()
                                .text_size(px(theme.meta_px()))
                                .text_color(theme.accent)
                                .child(command_summary(&command)),
                        )
                    })
                    .when_some(conflict, |el, act| {
                        el.child(
                            div()
                                .text_size(px(theme.meta_px()))
                                .text_color(theme.warning)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(format!("添加后优先于「{}」", act.name)),
                        )
                    }),
            )
            .when(!shell.compact, |el| {
                el.child(
                    div()
                        .w(px(if theme.large_controls { 286. } else { 250. }))
                        .flex_shrink_0()
                        .child(command_preview(&command, theme)),
                )
            })
            .child(
                action_btn(("lib-install", idx), "添加动作", false, theme)
                    .aria_description(format!("{}，添加到 {target_app}", preset.title))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(app) =
                            this.state.apps.rules.get_mut(this.state.selected_app_idx)
                        {
                            app.actions.insert(
                                0,
                                Action {
                                    name: preset.title.into(),
                                    gesture_name: preset.gesture.into(),
                                    condition: String::new(),
                                    is_enabled: true,
                                    activate_window: None,
                                    commands: vec![command.clone()],
                                    continuous_gesture: None,
                                    ignored_devices: 0,
                                },
                            );
                            let app_name = app.name.clone();
                            this.state.select_action(0);
                            this.state.search_query.clear();
                            this.action_scroll.reset();
                            this.state.sync_apps();
                            this.state.status_banner =
                                Some(format!("已将「{}」添加到 {app_name}", preset.title));
                        }
                        cx.notify();
                    })),
            ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(section_header(
            "动作模板",
            format!("添加到「{target_app}」。如需更换应用，请先在动作规则中选择。"),
            theme,
        ))
        .child(cards)
        .into_any_element()
}
