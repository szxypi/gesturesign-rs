//! Curated Action Library & one-click preset installer.

use crate::pages::common::{action_btn, badge, card, section_header};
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
    let target_app = state
        .apps
        .rules
        .get(state.selected_app_idx)
        .map_or("全局动作", |r| r.name.as_str());

    let mut cards = div().flex().flex_wrap().gap(px(12.0));
    for (idx, preset) in PRESETS.iter().enumerate() {
        cards = cards.child(
            card(theme)
                .w(px(290.0))
                .flex()
                .flex_col()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(theme.subhead_px()))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(preset.title),
                        )
                        .child(badge(preset.category, theme.accent, theme)),
                )
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .child(format!("默认鼠标手势：{}", preset.gesture)),
                )
                .child(
                    action_btn(("lib-install", idx), format!("添加到 {target_app}"), true, theme)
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
                                        commands: vec![CommandSpec {
                                            name: preset.title.into(),
                                            plugin_class: preset.plugin.legacy_class_name().into(),
                                            plugin_filename: "GestureSign.CorePlugins.dll".into(),
                                            command_settings: preset.settings.into(),
                                            is_enabled: true,
                                        }],
                                        continuous_gesture: None,
                                        ignored_devices: 0,
                                    },
                                );
                                let app_name = app.name.clone();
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
        .gap(px(14.0))
        .child(section_header(
            "常用动作模板库",
            format!("一键安装预设鼠标手势动作到「{target_app}」"),
            theme,
        ))
        .child(cards)
        .into_any_element()
}
