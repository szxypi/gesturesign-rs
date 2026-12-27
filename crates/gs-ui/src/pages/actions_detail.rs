//! Action detail & command chain editor panel for `pages/actions.rs`.

use crate::pages::common::{action_btn, danger_btn};
use crate::shell::GestureSignShell;
use crate::theme::GsTheme;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{Action, CommandSpec};
use gs_plugins::PluginKind;
use gs_plugins::catalog::{HotKeySettings, VolumeSettings, parse_settings};

fn plugin_kind_zh(kind: PluginKind) -> &'static str {
    match kind {
        PluginKind::HotKey => "模拟快捷键",
        PluginKind::KeyDownKeyUp => "按下 / 释放按键",
        PluginKind::SendKeystrokes => "自动输入按键文本",
        PluginKind::MouseActions => "模拟鼠标操作",
        PluginKind::LaunchApp => "启动应用程序",
        PluginKind::OpenFile => "打开文件或网页",
        PluginKind::DefaultBrowser => "打开默认浏览器",
        PluginKind::RunCommand => "执行命令脚本",
        PluginKind::Volume => "调节系统音量",
        PluginKind::ScreenBrightness => "调节屏幕亮度",
        PluginKind::MediaPlay => "媒体播放",
        PluginKind::MediaPause => "媒体暂停",
        PluginKind::MediaPlayPause => "媒体播放 / 暂停",
        PluginKind::MediaNext => "下一曲",
        PluginKind::MediaPrevious => "上一曲",
        PluginKind::MediaForward => "媒体快进",
        PluginKind::MediaBackward => "媒体快退",
        PluginKind::ActivateWindow => "激活目标窗口",
        PluginKind::Minimize => "最小化窗口",
        PluginKind::MaximizeRestore => "最大化 / 还原窗口",
        PluginKind::ToggleWindowTopmost => "切换窗口置顶",
        PluginKind::NextApplication => "切换到下一个应用",
        PluginKind::PreviousApplication => "切换到上一个应用",
        PluginKind::SmartNewTab => "智能新建标签页",
        PluginKind::SmartClose => "智能关闭窗口/标签页",
        PluginKind::Delay => "等待延迟",
        PluginKind::Notifier => "显示提示通知",
        PluginKind::TouchKeyboard => "显示 / 隐藏触摸键盘",
        PluginKind::TemporarilyDisable => "临时暂停手势识别",
        PluginKind::ToggleDisableGestures => "切换手势识别状态",
        PluginKind::ClipboardMatch => "剪贴板文本匹配",
        PluginKind::TextCopyer => "复制选中文本",
        PluginKind::SendMessage => "发送窗口消息",
        PluginKind::Steps => "多步骤自动化序列",
        PluginKind::LibraryAction => "调用动作库预设",
        PluginKind::Unknown => "自定义动作插件",
    }
}

/// Renders the right-hand command sequence inspector & step builder.
pub fn render_action_detail(
    action: Option<&Action>,
    theme: GsTheme,
    cx: &mut Context<GestureSignShell>,
) -> AnyElement {
    let Some(act) = action else {
        return div()
            .text_size(px(theme.body_px()))
            .text_color(theme.muted)
            .child("请在左侧选择一条动作，以编辑执行命令链或点击测试运行。")
            .into_any_element();
    };

    let mut cmd_cards = div().flex().flex_col().gap(px(8.0));
    for (c_idx, cmd) in act.commands.iter().enumerate() {
        let kind = PluginKind::from_class_name(&cmd.plugin_class);
        let summary = match kind {
            PluginKind::HotKey => {
                let hk: HotKeySettings = parse_settings(cmd);
                format!("快捷键：{}", hk.display())
            }
            PluginKind::Volume => {
                let v: VolumeSettings = parse_settings(cmd);
                format!("音量调整 模式={} ({}%)", v.method, v.percent)
            }
            _ => plugin_kind_zh(kind).to_string(),
        };
        cmd_cards = cmd_cards.child(
            div()
                .p(px(8.0))
                .rounded(px(6.0))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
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
                                .child(cmd.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(theme.meta_px()))
                                .text_color(theme.muted)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(summary),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(4.0))
                        .child(
                            action_btn(("mv-up", c_idx), "↑", false, theme).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if c_idx > 0
                                        && let Some(app) =
                                            this.state.apps.rules.get_mut(this.state.selected_app_idx)
                                        && let Some(act) =
                                            app.actions.get_mut(this.state.selected_action_idx)
                                        && c_idx < act.commands.len()
                                    {
                                        act.commands.swap(c_idx, c_idx - 1);
                                        this.state.sync_apps();
                                    }
                                    cx.notify();
                                },
                            )),
                        )
                        .child(danger_btn(("del-cmd", c_idx), "移除", theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(app) =
                                    this.state.apps.rules.get_mut(this.state.selected_app_idx)
                                    && let Some(act) =
                                        app.actions.get_mut(this.state.selected_action_idx)
                                    && c_idx < act.commands.len()
                                {
                                    act.commands.remove(c_idx);
                                    this.state.sync_apps();
                                }
                                cx.notify();
                            }),
                        )),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .text_size(px(theme.subhead_px()))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(act.name.clone()),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.0))
                .child(
                    action_btn(
                        "btn-toggle-act",
                        if act.is_enabled { "停用" } else { "启用" },
                        false,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(app) =
                            this.state.apps.rules.get_mut(this.state.selected_app_idx)
                            && let Some(act) = app.actions.get_mut(this.state.selected_action_idx)
                        {
                            act.is_enabled = !act.is_enabled;
                            this.state.sync_apps();
                        }
                        cx.notify();
                    })),
                )
                .child(action_btn("btn-add-hk", "+ 快捷键", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        push_step(this, "发送快捷键 (Win+D)", PluginKind::HotKey, r#"{"Windows":true,"KeyCode":[68]}"#);
                        cx.notify();
                    },
                )))
                .child(action_btn("btn-add-vol", "+ 音量", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        push_step(this, "音量增加 10%", PluginKind::Volume, r#"{"Method":0,"Percent":10}"#);
                        cx.notify();
                    },
                )))
                .child(action_btn("btn-add-bri", "+ 亮度", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        push_step(this, "亮度提高 10%", PluginKind::ScreenBrightness, r#"{"Method":0,"Percent":10}"#);
                        cx.notify();
                    },
                )))
                .child(action_btn("btn-add-ps1", "+ 脚本", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        push_step(this, "运行 PowerShell 脚本", PluginKind::RunCommand, r#"{"Command":"echo GestureSign","RunHidden":true}"#);
                        cx.notify();
                    },
                )))
                .child(action_btn("btn-test-act", "测试运行", true, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(app) = this.state.apps.rules.get(this.state.selected_app_idx)
                            && let Some(act) = app.actions.get(this.state.selected_action_idx)
                        {
                            let actuator = gs_win32::Win32Actuator;
                            let report = gs_plugins::execute_command_chain(
                                act,
                                &gs_plugins::CommandContext::default(),
                                &actuator,
                            );
                            this.state.status_banner = Some(format!(
                                "已执行「{}」（{} 步完成，{} 个错误）",
                                act.name,
                                report.executed_steps,
                                report.errors.len()
                            ));
                        }
                        cx.notify();
                    },
                )))
                .child(danger_btn("btn-del-act", "删除动作", theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(app) =
                            this.state.apps.rules.get_mut(this.state.selected_app_idx)
                            && this.state.selected_action_idx < app.actions.len()
                        {
                            app.actions.remove(this.state.selected_action_idx);
                            this.state.selected_action_idx = 0;
                            this.state.sync_apps();
                        }
                        cx.notify();
                    },
                ))),
        )
        .child(cmd_cards)
        .into_any_element()
}

fn push_step(shell: &mut GestureSignShell, name: &str, plugin: PluginKind, settings: &str) {
    if let Some(app) = shell.state.apps.rules.get_mut(shell.state.selected_app_idx)
        && let Some(act) = app.actions.get_mut(shell.state.selected_action_idx)
    {
        act.commands.push(CommandSpec {
            name: name.into(),
            plugin_class: plugin.legacy_class_name().into(),
            plugin_filename: "GestureSign.CorePlugins.dll".into(),
            command_settings: settings.into(),
            is_enabled: true,
        });
        shell.state.sync_apps();
    }
}
