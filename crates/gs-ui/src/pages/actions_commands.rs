//! Structured command catalog & inline step editor for `pages/actions_detail.rs`.

use crate::pages::common::{action_btn, badge, choice};
use crate::shell::GestureSignShell;
use crate::state::ActiveTextInput;
use crate::theme::GsTheme;
use crate::widgets::scroll::focus_target;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{Action, CommandSpec};
use gs_plugins::PluginKind;
use gs_plugins::catalog::{
    BrightnessSettings, DelaySettings, HotKeySettings, LaunchAppSettings, MouseActionKind,
    MouseActionSettings, RunCommandSettings, ScriptEngine, VolumeSettings, parse_settings,
};

struct CommandPreset {
    label: &'static str,
    plugin: PluginKind,
    settings: &'static str,
}

struct CommandCategory {
    title: &'static str,
    items: &'static [CommandPreset],
}

const COMMAND_CATEGORIES: &[CommandCategory] = &[
    CommandCategory {
        title: "键盘与鼠标",
        items: &[
            CommandPreset {
                label: "模拟快捷键",
                plugin: PluginKind::HotKey,
                settings: r#"{"Control":true,"KeyCode":[67]}"#,
            },
            CommandPreset {
                label: "自动输入文本",
                plugin: PluginKind::SendKeystrokes,
                settings: "示例文本",
            },
            CommandPreset {
                label: "模拟鼠标操作",
                plugin: PluginKind::MouseActions,
                settings: r#"{"kind":"LeftClick","wheel_delta":120}"#,
            },
        ],
    },
    CommandCategory {
        title: "启动与脚本",
        items: &[
            CommandPreset {
                label: "启动应用 / 唤醒窗口",
                plugin: PluginKind::LaunchApp,
                settings: r#"{"Path":"notepad.exe","Arguments":"","ActivateIfRunning":true}"#,
            },
            CommandPreset {
                label: "打开文件或网页",
                plugin: PluginKind::OpenFile,
                settings: r#"{"Path":"https://www.bing.com","Arguments":"","ActivateIfRunning":false}"#,
            },
            CommandPreset {
                label: "打开默认浏览器",
                plugin: PluginKind::DefaultBrowser,
                settings: "",
            },
            CommandPreset {
                label: "执行命令 / 脚本",
                plugin: PluginKind::RunCommand,
                settings: r#"{"Command":"echo GestureSign","Arguments":"","RunHidden":true,"engine":"CommandLine"}"#,
            },
        ],
    },
    CommandCategory {
        title: "窗口管理",
        items: &[
            CommandPreset {
                label: "智能关闭标签/窗口",
                plugin: PluginKind::SmartClose,
                settings: "",
            },
            CommandPreset {
                label: "智能新建标签页",
                plugin: PluginKind::SmartNewTab,
                settings: "",
            },
            CommandPreset {
                label: "最小化窗口",
                plugin: PluginKind::Minimize,
                settings: "",
            },
            CommandPreset {
                label: "最大化 / 还原",
                plugin: PluginKind::MaximizeRestore,
                settings: "",
            },
            CommandPreset {
                label: "切换窗口置顶",
                plugin: PluginKind::ToggleWindowTopmost,
                settings: "",
            },
            CommandPreset {
                label: "下一个应用",
                plugin: PluginKind::NextApplication,
                settings: "",
            },
            CommandPreset {
                label: "上一个应用",
                plugin: PluginKind::PreviousApplication,
                settings: "",
            },
        ],
    },
    CommandCategory {
        title: "系统与媒体",
        items: &[
            CommandPreset {
                label: "调节系统音量",
                plugin: PluginKind::Volume,
                settings: r#"{"Method":0,"Percent":10}"#,
            },
            CommandPreset {
                label: "调节屏幕亮度",
                plugin: PluginKind::ScreenBrightness,
                settings: r#"{"Method":0,"Percent":10}"#,
            },
            CommandPreset {
                label: "媒体播放 / 暂停",
                plugin: PluginKind::MediaPlayPause,
                settings: "",
            },
            CommandPreset {
                label: "下一曲",
                plugin: PluginKind::MediaNext,
                settings: "",
            },
            CommandPreset {
                label: "上一曲",
                plugin: PluginKind::MediaPrevious,
                settings: "",
            },
            CommandPreset {
                label: "显示触摸键盘",
                plugin: PluginKind::TouchKeyboard,
                settings: "",
            },
        ],
    },
    CommandCategory {
        title: "流程控制",
        items: &[
            CommandPreset {
                label: "等待延迟",
                plugin: PluginKind::Delay,
                settings: r#"{"Milliseconds":200}"#,
            },
            CommandPreset {
                label: "显示提示通知",
                plugin: PluginKind::Notifier,
                settings: "手势已执行",
            },
            CommandPreset {
                label: "暂停/恢复识别",
                plugin: PluginKind::ToggleDisableGestures,
                settings: "",
            },
        ],
    },
];

/// Returns the localized display label for a [`PluginKind`].
#[must_use]
pub fn plugin_kind_zh(kind: PluginKind) -> &'static str {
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

fn mouse_kind_zh(kind: MouseActionKind) -> &'static str {
    match kind {
        MouseActionKind::LeftClick => "左键单击",
        MouseActionKind::RightClick => "右键单击",
        MouseActionKind::MiddleClick => "中键单击",
        MouseActionKind::DoubleClick => "左键双击",
        MouseActionKind::WheelUp => "滚轮向上",
        MouseActionKind::WheelDown => "滚轮向下",
    }
}

fn script_engine_zh(engine: ScriptEngine) -> &'static str {
    match engine {
        ScriptEngine::CommandLine => "CMD",
        ScriptEngine::PowerShell => "PowerShell",
        ScriptEngine::Batch => "批处理",
        ScriptEngine::Python => "Python",
        ScriptEngine::AutoHotkey => "AutoHotkey",
    }
}

/// Match the executor's interpretation of plain targets from older configurations.
pub(crate) fn launch_settings(cmd: &CommandSpec) -> LaunchAppSettings {
    let mut settings: LaunchAppSettings = parse_settings(cmd);
    let raw = cmd.command_settings.trim();
    if settings.path.is_empty() && !raw.starts_with('{') {
        settings.path = raw.to_owned();
    }
    settings
}

pub(crate) fn script_settings(cmd: &CommandSpec) -> RunCommandSettings {
    let mut settings: RunCommandSettings = parse_settings(cmd);
    let raw = cmd.command_settings.trim();
    if settings.command.is_empty() && !raw.starts_with('{') {
        settings.command = raw.to_owned();
    }
    settings
}

/// The command chain accepts these legacy records but has no actuator for them.
pub(super) fn inactive_plugin(kind: PluginKind) -> bool {
    matches!(
        kind,
        PluginKind::ClipboardMatch
            | PluginKind::TextCopyer
            | PluginKind::SendMessage
            | PluginKind::Steps
            | PluginKind::LibraryAction
            | PluginKind::Unknown
    )
}

/// Formats a concise human-readable summary for a single [`CommandSpec`].
#[must_use]
pub fn command_summary(cmd: &CommandSpec) -> String {
    let kind = PluginKind::from_class_name(&cmd.plugin_class);
    let label: String = match kind {
        PluginKind::HotKey | PluginKind::KeyDownKeyUp => {
            let hk: HotKeySettings = parse_settings(cmd);
            if hk.key_codes.is_empty() && !hk.control && !hk.alt && !hk.shift && !hk.windows {
                "未设置快捷键".to_owned()
            } else {
                format!("快捷键：{}", hk.display())
            }
        }
        PluginKind::Volume => {
            let v: VolumeSettings = parse_settings(cmd);
            match v.method {
                1 => format!("音量降低 {}%", v.percent),
                2 => "静音切换".into(),
                3 => format!("音量设为 {}%", v.percent),
                _ => format!("音量增加 {}%", v.percent),
            }
        }
        PluginKind::ScreenBrightness => {
            let b: BrightnessSettings = parse_settings(cmd);
            match b.method {
                1 => format!("亮度降低 {}%", b.percent),
                2 => format!("亮度设为 {}%", b.percent),
                _ => format!("亮度提高 {}%", b.percent),
            }
        }
        PluginKind::LaunchApp | PluginKind::OpenFile => {
            let s = launch_settings(cmd);
            let target = s.path;
            let suffix = if s.activate_if_running {
                "    已运行时唤醒"
            } else {
                ""
            };
            if target.is_empty() {
                "未设置路径或网址".into()
            } else {
                format!("{target}{suffix}")
            }
        }
        PluginKind::RunCommand => {
            let s = script_settings(cmd);
            let text = s.command;
            let hidden = if s.run_hidden {
                "/隐藏"
            } else {
                "/显示窗口"
            };
            format!(
                "{}{hidden}：{}",
                script_engine_zh(s.engine),
                if text.is_empty() {
                    "未填写命令"
                } else {
                    text.as_str()
                }
            )
        }
        PluginKind::SendKeystrokes => {
            let t = cmd.command_settings.trim();
            if t.is_empty() {
                "自动输入文本（未填写）".into()
            } else {
                format!("输入：{t}")
            }
        }
        PluginKind::MouseActions => {
            let m: MouseActionSettings = parse_settings(cmd);
            match m.kind {
                MouseActionKind::WheelUp | MouseActionKind::WheelDown => {
                    format!("{} (Δ{})", mouse_kind_zh(m.kind), m.wheel_delta.abs())
                }
                _ => mouse_kind_zh(m.kind).into(),
            }
        }
        PluginKind::Delay => {
            let d: DelaySettings = parse_settings(cmd);
            format!("等待 {} ms", d.milliseconds)
        }
        PluginKind::Notifier => {
            let t = cmd.command_settings.trim();
            if t.is_empty() {
                "显示提示通知（空内容）".into()
            } else {
                format!("提示：{t}")
            }
        }
        _ if inactive_plugin(kind) => format!("暂不支持 · {}", plugin_kind_zh(kind)),
        _ => plugin_kind_zh(kind).into(),
    };
    if label.contains(['\r', '\n']) {
        gs_widgets::display_line(&label)
    } else {
        label
    }
}

/// Render short Windows shortcut names as keycaps.
pub fn command_preview(cmd: &CommandSpec, theme: GsTheme) -> AnyElement {
    let kind = PluginKind::from_class_name(&cmd.plugin_class);
    if matches!(kind, PluginKind::HotKey | PluginKind::KeyDownKeyUp) {
        let shortcut = parse_settings::<HotKeySettings>(cmd).display();
        if shortcut != "None" && shortcut.chars().count() <= 24 {
            let mut keys = div().flex().flex_wrap().items_center().gap(px(6.));
            for (index, key) in shortcut.split('+').enumerate() {
                keys = keys.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(6.))
                        .when(index > 0, |el| {
                            el.child(div().text_color(theme.muted).child("+"))
                        })
                        .child(
                            div()
                                .px(px(10.))
                                .py(px(3.))
                                .min_w(px(34.))
                                .bg(theme.card)
                                .border_1()
                                .border_b_2()
                                .border_color(theme.border)
                                .rounded(px(6.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_size(px(theme.subhead_px()))
                                .text_center()
                                .text_color(theme.accent)
                                .child(key.to_owned()),
                        ),
                );
            }
            return keys.into_any_element();
        }
    }
    div()
        .min_w(px(0.))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(theme.subhead_px()))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if inactive_plugin(kind) {
            theme.warning
        } else {
            theme.accent
        })
        .child(command_summary(cmd))
        .into_any_element()
}

fn push_step(shell: &mut GestureSignShell, name: &str, plugin: PluginKind, settings: &str) {
    if let Some(app) = shell.state.apps.rules.get_mut(shell.state.selected_app_idx)
        && let Some(act) = app.actions.get_mut(shell.state.selected_action_idx)
    {
        let new_idx = act.commands.len();
        act.commands.push(CommandSpec {
            name: name.into(),
            plugin_class: plugin.legacy_class_name().into(),
            plugin_filename: "GestureSign.CorePlugins.dll".into(),
            command_settings: settings.into(),
            is_enabled: true,
        });
        shell.state.selected_cmd_idx = Some(new_idx);
        shell.state.cmd_picker_open = false;
        shell.state.cmd_hotkey_buf.clear();
        shell.state.sync_apps();
        shell.state.status_banner = Some(format!("已添加命令「{name}」。可在下方修改参数。"));
    }
}

fn mutate_cmd<F>(shell: &mut GestureSignShell, c_idx: usize, f: F)
where
    F: FnOnce(&mut CommandSpec),
{
    if let Some(app) = shell.state.apps.rules.get_mut(shell.state.selected_app_idx)
        && let Some(act) = app.actions.get_mut(shell.state.selected_action_idx)
        && let Some(cmd) = act.commands.get_mut(c_idx)
    {
        f(cmd);
        shell.state.sync_apps();
    }
}

fn editable_field(
    id: impl Into<gpui::ElementId>,
    label: &str,
    value: &str,
    placeholder: &str,
    target: ActiveTextInput,
    shell: &GestureSignShell,
    cx: &Context<GestureSignShell>,
) -> gpui::Stateful<gpui::Div> {
    let state = &shell.state;
    let theme = state.theme();
    let active = state.active_input == Some(target);
    let display = shell.field_text(target, value, placeholder);
    shell
        .input_box(id, target, label, value, cx)
        .w_full()
        .min_w(px(0.))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .bg(theme.card)
        .border_1()
        .border_color(if active { theme.accent } else { theme.border })
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .min_w(px(0.))
                        .flex_1()
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(if active { theme.accent } else { theme.muted })
                        .flex_shrink_0()
                        .child(if active {
                            "按 Enter 保存"
                        } else {
                            "点击编辑"
                        }),
                ),
        )
        .child(
            div()
                .text_size(px(theme.body_px()))
                .text_color(if value.is_empty() && !active {
                    theme.muted
                } else {
                    theme.text
                })
                .child(display),
        )
}

/// Renders the command sequence header, grouped "Add Command" catalog, and per-step inline editors.
pub fn render_commands_section(
    shell: &GestureSignShell,
    act: &Action,
    theme: GsTheme,
    cx: &mut Context<GestureSignShell>,
) -> AnyElement {
    let state = &shell.state;
    let enabled_count = act.commands.iter().filter(|c| c.is_enabled).count();
    let header_row = div()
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
                        .child("执行命令"),
                )
                .child(badge(
                    if enabled_count == act.commands.len() {
                        format!("{enabled_count} 步")
                    } else {
                        format!("已启用 {enabled_count} / {}", act.commands.len())
                    },
                    if enabled_count > 0 {
                        theme.accent
                    } else {
                        theme.warning
                    },
                    theme,
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    action_btn("btn-quick-hk", "+ 快捷键", false, theme).on_click(cx.listener(
                        |this, _, _, cx| {
                            push_step(
                                this,
                                "发送快捷键",
                                PluginKind::HotKey,
                                r#"{"Control":true,"KeyCode":[67]}"#,
                            );
                            cx.notify();
                        },
                    )),
                )
                .child(
                    action_btn("btn-quick-launch", "+ 应用/网页", false, theme).on_click(
                        cx.listener(|this, _, _, cx| {
                            push_step(
                                this,
                                "启动或唤醒应用",
                                PluginKind::LaunchApp,
                                r#"{"Path":"notepad.exe","Arguments":"","ActivateIfRunning":true}"#,
                            );
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    action_btn(
                        "btn-toggle-cmd-picker",
                        if state.cmd_picker_open {
                            "收起命令库"
                        } else {
                            "更多命令"
                        },
                        state.cmd_picker_open,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.cmd_picker_open = !this.state.cmd_picker_open;
                        cx.notify();
                    })),
                ),
        );

    let mut section = div().flex().flex_col().gap(px(8.0)).child(header_row);

    if state.cmd_picker_open {
        let mut catalog = div()
            .p(px(10.0))
            .rounded(px(10.0))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.accent)
            .flex()
            .flex_col()
            .gap(px(10.0));
        for (cat_idx, category) in COMMAND_CATEGORIES.iter().enumerate() {
            let mut chips = div().flex().flex_wrap().gap(px(8.0));
            for (item_idx, preset) in category.items.iter().enumerate() {
                let p_label = preset.label;
                let p_kind = preset.plugin;
                let p_settings = preset.settings;
                chips = chips.child(
                    action_btn(("cat-cmd", cat_idx * 100 + item_idx), p_label, false, theme)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            push_step(this, p_label, p_kind, p_settings);
                            cx.notify();
                        })),
                );
            }
            catalog = catalog.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(theme.meta_px()))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.muted)
                            .child(category.title),
                    )
                    .child(chips),
            );
        }
        section = section.child(catalog);
    }

    if act.commands.is_empty() {
        section = section.child(
            div()
                .p(px(14.0))
                .rounded(px(8.0))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.warning)
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child("当前动作还没有命令步骤，触发手势时不会执行任何操作。点击上方“+ 快捷键”或“更多命令”添加。"),
        );
        return section.into_any_element();
    }

    let total_cmds = act.commands.len();
    for (c_idx, cmd) in act.commands.iter().enumerate() {
        let is_expanded = state.selected_cmd_idx == Some(c_idx);
        let summary = command_summary(cmd);
        let step_description = format!("第 {} 步，{summary}", c_idx + 1);
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                focus_target(("cmd-expand", c_idx))
                    .role(gpui::Role::Button)
                    .aria_label(step_description.clone())
                    .aria_expanded(is_expanded)
                    .focus_visible(|s| s.bg(theme.accent_soft).border_color(theme.accent))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .rounded(px(6.))
                    .hover(|s| s.bg(theme.card_hover))
                    .flex_1()
                    .min_w(px(180.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.selected_cmd_idx = if this.state.selected_cmd_idx == Some(c_idx)
                        {
                            None
                        } else {
                            Some(c_idx)
                        };
                        this.state.active_input = None;
                        this.state.cmd_hotkey_buf.clear();
                        cx.notify();
                    }))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(badge(
                        format!("{}", c_idx + 1),
                        if cmd.is_enabled {
                            theme.accent
                        } else {
                            theme.muted
                        },
                        theme,
                    ))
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
                                    .text_color(if cmd.is_enabled {
                                        theme.text
                                    } else {
                                        theme.muted
                                    })
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(
                                        if cmd.name.is_empty()
                                            || (!is_expanded && cmd.name == act.name)
                                        {
                                            plugin_kind_zh(PluginKind::from_class_name(
                                                &cmd.plugin_class,
                                            ))
                                            .to_string()
                                        } else {
                                            cmd.name.clone()
                                        },
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(theme.meta_px()))
                                    .text_color(theme.muted)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(if cmd.is_enabled {
                                        summary
                                    } else {
                                        format!("已跳过    {summary}")
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        action_btn(
                            ("cmd-tog", c_idx),
                            if cmd.is_enabled { "停用" } else { "启用" },
                            false,
                            theme,
                        )
                        .aria_description(step_description.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            mutate_cmd(this, c_idx, |c| c.is_enabled = !c.is_enabled);
                            cx.notify();
                        })),
                    )
                    .child(
                        action_btn(
                            ("cmd-edit", c_idx),
                            if is_expanded { "收起" } else { "编辑" },
                            false,
                            theme,
                        )
                        .aria_description(step_description.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.selected_cmd_idx =
                                if this.state.selected_cmd_idx == Some(c_idx) {
                                    None
                                } else {
                                    Some(c_idx)
                                };
                            this.state.active_input = None;
                            this.state.cmd_hotkey_buf.clear();
                            cx.notify();
                        })),
                    )
                    .when(c_idx > 0, |el| {
                        el.child(
                            action_btn(("mv-up", c_idx), "上移", false, theme)
                                .aria_description(step_description.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(app) =
                                        this.state.apps.rules.get_mut(this.state.selected_app_idx)
                                        && let Some(act) =
                                            app.actions.get_mut(this.state.selected_action_idx)
                                        && c_idx > 0
                                        && c_idx < act.commands.len()
                                    {
                                        act.commands.swap(c_idx, c_idx - 1);
                                        if let Some(selected) = &mut this.state.selected_cmd_idx {
                                            if *selected == c_idx {
                                                *selected = c_idx - 1;
                                            } else if *selected == c_idx - 1 {
                                                *selected = c_idx;
                                            }
                                        }
                                        this.state.sync_apps();
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .when(c_idx + 1 < total_cmds, |el| {
                        el.child(
                            action_btn(("mv-dn", c_idx), "下移", false, theme)
                                .aria_description(step_description.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(app) =
                                        this.state.apps.rules.get_mut(this.state.selected_app_idx)
                                        && let Some(act) =
                                            app.actions.get_mut(this.state.selected_action_idx)
                                        && c_idx + 1 < act.commands.len()
                                    {
                                        act.commands.swap(c_idx, c_idx + 1);
                                        if let Some(selected) = &mut this.state.selected_cmd_idx {
                                            if *selected == c_idx {
                                                *selected = c_idx + 1;
                                            } else if *selected == c_idx + 1 {
                                                *selected = c_idx;
                                            }
                                        }
                                        this.state.sync_apps();
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        action_btn(("dup-cmd", c_idx), "复制", false, theme)
                            .aria_description(step_description.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(app) =
                                    this.state.apps.rules.get_mut(this.state.selected_app_idx)
                                    && let Some(act) =
                                        app.actions.get_mut(this.state.selected_action_idx)
                                    && let Some(orig) = act.commands.get(c_idx).cloned()
                                {
                                    act.commands.insert(c_idx + 1, orig);
                                    this.state.selected_cmd_idx = Some(c_idx + 1);
                                    this.state.sync_apps();
                                }
                                cx.notify();
                            })),
                    )
                    .child(shell.remove_button(
                        ("del-cmd", c_idx),
                        "移除",
                        format!("第 {} 步「{}」", c_idx + 1, cmd.name),
                        cx,
                        move |this| {
                            if let Some(app) =
                                this.state.apps.rules.get_mut(this.state.selected_app_idx)
                                && let Some(act) =
                                    app.actions.get_mut(this.state.selected_action_idx)
                                && c_idx < act.commands.len()
                            {
                                act.commands.remove(c_idx);
                                this.state.selected_cmd_idx = this
                                    .state
                                    .selected_cmd_idx
                                    .filter(|idx| *idx != c_idx)
                                    .map(|idx| if idx > c_idx { idx - 1 } else { idx });
                                this.state.active_input = None;
                                this.state.cmd_hotkey_buf.clear();
                                this.state.sync_apps();
                            }
                        },
                    )),
            );

        let mut card = div()
            .p(px(10.0))
            .rounded(px(8.0))
            .bg(if is_expanded { theme.surface } else { theme.bg })
            .border_1()
            .border_color(if is_expanded || theme.high_contrast {
                theme.border
            } else {
                theme.bg
            })
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(header);

        if is_expanded {
            card = card.child(render_step_editor(shell, c_idx, cmd, theme, cx));
        }

        section = section.child(card);
    }

    section.into_any_element()
}

fn render_step_editor(
    shell: &GestureSignShell,
    c_idx: usize,
    cmd: &CommandSpec,
    theme: GsTheme,
    cx: &mut Context<GestureSignShell>,
) -> AnyElement {
    let state = &shell.state;
    let kind = PluginKind::from_class_name(&cmd.plugin_class);
    let mut body = div()
        .pt(px(8.0))
        .border_t_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(editable_field(
            ("cmd-name-input", c_idx),
            "步骤显示名称",
            &cmd.name,
            "输入便于识别的步骤名称...",
            ActiveTextInput::CmdName,
            shell,
            cx,
        ));

    match kind {
        PluginKind::HotKey | PluginKind::KeyDownKeyUp => {
            let hk: HotKeySettings = parse_settings(cmd);
            let hk_active = state.active_input == Some(ActiveTextInput::CmdHotKey);
            let hk_display = if hk_active {
                state.cmd_hotkey_buf.clone()
            } else {
                let d = hk.display();
                if d == "None" { String::new() } else { d }
            };
            let mods = [
                ("Win", hk.windows, 0_u8),
                ("Ctrl", hk.control, 1_u8),
                ("Shift", hk.shift, 2_u8),
                ("Alt", hk.alt, 3_u8),
            ];
            let mut mod_row = div().flex().flex_wrap().items_center().gap(px(8.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("修饰键："),
            );
            for (label, on, slot) in mods {
                mod_row = mod_row.child(
                    choice(("hk-mod", c_idx * 10 + usize::from(slot)), label, on, theme).on_click(
                        cx.listener(move |this, _, _, cx| {
                            mutate_cmd(this, c_idx, |c| {
                                let mut s: HotKeySettings = parse_settings(c);
                                match slot {
                                    0 => s.windows = !s.windows,
                                    1 => s.control = !s.control,
                                    2 => s.shift = !s.shift,
                                    _ => s.alt = !s.alt,
                                }
                                if let Ok(j) = serde_json::to_string(&s) {
                                    c.command_settings = j;
                                }
                            });
                            if this.state.active_input == Some(ActiveTextInput::CmdHotKey) {
                                this.state.active_input = None;
                            }
                            this.state.cmd_hotkey_buf.clear();
                            cx.notify();
                        }),
                    ),
                );
            }
            let legacy_on = hk.send_by_keybd_event;
            mod_row = mod_row.child(
                choice(("hk-legacy", c_idx), "兼容旧版按键接口", legacy_on, theme).on_click(
                    cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let mut s: HotKeySettings = parse_settings(c);
                            s.send_by_keybd_event = !s.send_by_keybd_event;
                            if let Ok(j) = serde_json::to_string(&s) {
                                c.command_settings = j;
                            }
                        });
                        cx.notify();
                    }),
                ),
            );

            let presets = [
                "Ctrl+C",
                "Ctrl+V",
                "Ctrl+X",
                "Ctrl+S",
                "Ctrl+Z",
                "Ctrl+W",
                "Ctrl+T",
                "Ctrl+Shift+T",
                "Ctrl+Tab",
                "Alt+Left",
                "Alt+Right",
                "Alt+F4",
                "Win+D",
                "F5",
                "Home",
                "End",
                "PageUp",
                "PageDown",
            ];
            let mut preset_row = div().flex().flex_wrap().items_center().gap(px(5.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("常用预设："),
            );
            for (p_i, spec) in presets.into_iter().enumerate() {
                preset_row = preset_row.child(
                    action_btn(("hk-pre", c_idx * 100 + p_i), spec, false, theme).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let parsed = HotKeySettings::parse_shortcut(spec);
                            mutate_cmd(this, c_idx, |c| {
                                let mut s = parsed;
                                let old: HotKeySettings = parse_settings(c);
                                s.send_by_keybd_event = old.send_by_keybd_event;
                                if let Ok(j) = serde_json::to_string(&s) {
                                    c.command_settings = j;
                                }
                            });
                            this.state.cmd_hotkey_buf = spec.to_string();
                            if this.state.active_input == Some(ActiveTextInput::CmdHotKey) {
                                this.state.active_input = None;
                            }
                            cx.notify();
                        }),
                    ),
                );
            }

            body = body
                .child(mod_row)
                .child(editable_field(
                    ("cmd-hk-input", c_idx),
                    "组合键（如 Ctrl+Shift+T、Alt+Left 或 F1）",
                    &hk_display,
                    "例如 Ctrl+Shift+T",
                    ActiveTextInput::CmdHotKey,
                    shell,
                    cx,
                ))
                .child(preset_row);
        }
        PluginKind::Volume => {
            let v: VolumeSettings = parse_settings(cmd);
            let modes = [(0, "增加"), (1, "降低"), (2, "静音切换"), (3, "设为")];
            let mut mode_row = div().flex().flex_wrap().items_center().gap(px(8.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("操作："),
            );
            for (code, label) in modes {
                mode_row = mode_row.child(
                    choice(
                        ("vol-m", c_idx * 10 + code as usize),
                        label,
                        v.method == code,
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let mut s: VolumeSettings = parse_settings(c);
                            s.method = code;
                            if let Ok(j) = serde_json::to_string(&s) {
                                c.command_settings = j;
                            }
                        });
                        if this.state.active_input == Some(ActiveTextInput::CmdHotKey) {
                            this.state.active_input = None;
                        }
                        this.state.cmd_hotkey_buf.clear();
                        cx.notify();
                    })),
                );
            }
            body = body.child(mode_row);
            if v.method != 2 {
                let pcts = [2, 5, 10, 20, 50, 80, 100];
                let mut pct_row = div().flex().flex_wrap().items_center().gap(px(8.0)).child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .child(format!("幅度/目标：{}%", v.percent)),
                );
                for (i, pct) in pcts.into_iter().enumerate() {
                    pct_row = pct_row.child(
                        choice(
                            ("vol-p", c_idx * 100 + i),
                            format!("{pct}%"),
                            v.percent == pct,
                            theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            mutate_cmd(this, c_idx, |c| {
                                let mut s: VolumeSettings = parse_settings(c);
                                s.percent = pct;
                                if let Ok(j) = serde_json::to_string(&s) {
                                    c.command_settings = j;
                                }
                            });
                            cx.notify();
                        })),
                    );
                }
                body = body.child(pct_row);
            }
        }
        PluginKind::ScreenBrightness => {
            let b: BrightnessSettings = parse_settings(cmd);
            let modes = [(0, "提高"), (1, "降低"), (2, "设为")];
            let mut mode_row = div().flex().flex_wrap().items_center().gap(px(8.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("操作："),
            );
            for (code, label) in modes {
                mode_row = mode_row.child(
                    choice(
                        ("bri-m", c_idx * 10 + code as usize),
                        label,
                        b.method == code,
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let mut s: BrightnessSettings = parse_settings(c);
                            s.method = code;
                            if let Ok(j) = serde_json::to_string(&s) {
                                c.command_settings = j;
                            }
                        });
                        if this.state.active_input == Some(ActiveTextInput::CmdHotKey) {
                            this.state.active_input = None;
                        }
                        this.state.cmd_hotkey_buf.clear();
                        cx.notify();
                    })),
                );
            }
            let pcts = [5, 10, 20, 50, 80, 100];
            let mut pct_row = div().flex().flex_wrap().items_center().gap(px(8.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child(format!("幅度/目标：{}%", b.percent)),
            );
            for (i, pct) in pcts.into_iter().enumerate() {
                pct_row = pct_row.child(
                    choice(
                        ("bri-p", c_idx * 100 + i),
                        format!("{pct}%"),
                        b.percent == pct,
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let mut s: BrightnessSettings = parse_settings(c);
                            s.percent = pct;
                            if let Ok(j) = serde_json::to_string(&s) {
                                c.command_settings = j;
                            }
                        });
                        cx.notify();
                    })),
                );
            }
            body = body.child(mode_row).child(pct_row);
        }
        PluginKind::LaunchApp | PluginKind::OpenFile => {
            let s = launch_settings(cmd);
            let app_presets = [
                "chrome.exe",
                "explorer.exe",
                "notepad.exe",
                "calc.exe",
                "wt.exe",
            ];
            let mut preset_row = div().flex().flex_wrap().items_center().gap(px(5.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("快捷填充："),
            );
            for (i, app_exe) in app_presets.into_iter().enumerate() {
                preset_row = preset_row.child(
                    choice(
                        ("app-pre", c_idx * 20 + i),
                        app_exe,
                        s.path.eq_ignore_ascii_case(app_exe),
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let mut ls = launch_settings(c);
                            ls.path = app_exe.to_string();
                            if let Ok(j) = serde_json::to_string(&ls) {
                                c.command_settings = j;
                            }
                        });
                        cx.notify();
                    })),
                );
            }
            body = body
                .child(editable_field(
                    ("cmd-launch-path", c_idx),
                    "程序路径 / 文件路径 / 网址（支持 Ctrl+V 粘贴）",
                    &s.path,
                    "例如 chrome.exe 或 https://example.com",
                    ActiveTextInput::CmdLaunchPath,
                    shell,
                    cx,
                ))
                .child(editable_field(
                    ("cmd-launch-args", c_idx),
                    "启动参数（可选）",
                    &s.arguments,
                    "例如 --incognito",
                    ActiveTextInput::CmdLaunchArgs,
                    shell,
                    cx,
                ))
                .child(
                    div().flex().flex_wrap().gap(px(8.0)).child(
                        choice(
                            ("cmd-activate-running", c_idx),
                            if s.activate_if_running {
                                "已运行时唤醒窗口"
                            } else {
                                "每次启动新实例"
                            },
                            s.activate_if_running,
                            theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            mutate_cmd(this, c_idx, |c| {
                                let mut ls = launch_settings(c);
                                ls.activate_if_running = !ls.activate_if_running;
                                if let Ok(j) = serde_json::to_string(&ls) {
                                    c.command_settings = j;
                                }
                            });
                            cx.notify();
                        })),
                    ),
                )
                .child(preset_row);
        }
        PluginKind::RunCommand => {
            let s = script_settings(cmd);
            let engines = [
                ScriptEngine::CommandLine,
                ScriptEngine::PowerShell,
                ScriptEngine::Batch,
                ScriptEngine::Python,
                ScriptEngine::AutoHotkey,
            ];
            let mut eng_row = div().flex().flex_wrap().items_center().gap(px(5.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("解释器："),
            );
            for (i, eng) in engines.into_iter().enumerate() {
                eng_row = eng_row.child(
                    choice(
                        ("scr-eng", c_idx * 10 + i),
                        script_engine_zh(eng),
                        s.engine == eng,
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let mut rs = script_settings(c);
                            rs.engine = eng;
                            if let Ok(j) = serde_json::to_string(&rs) {
                                c.command_settings = j;
                            }
                        });
                        cx.notify();
                    })),
                );
            }
            body = body
                .child(eng_row)
                .child(editable_field(
                    ("cmd-script-input", c_idx),
                    "命令内容或脚本路径（.ps1 自动使用 -File，否则直接执行）",
                    &s.command,
                    "例如 Get-Date 或 C:\\scripts\\tool.ps1",
                    ActiveTextInput::CmdScript,
                    shell,
                    cx,
                ))
                .child(editable_field(
                    ("cmd-script-args", c_idx),
                    "附加参数（可选）",
                    &s.arguments,
                    "空格分隔的参数...",
                    ActiveTextInput::CmdScriptArgs,
                    shell,
                    cx,
                ))
                .child(
                    choice(
                        ("cmd-script-hidden", c_idx),
                        if s.run_hidden {
                            "隐藏控制台窗口"
                        } else {
                            "显示控制台窗口"
                        },
                        s.run_hidden,
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let mut rs = script_settings(c);
                            rs.run_hidden = !rs.run_hidden;
                            if let Ok(j) = serde_json::to_string(&rs) {
                                c.command_settings = j;
                            }
                        });
                        cx.notify();
                    })),
                );
        }
        PluginKind::MouseActions => {
            let m: MouseActionSettings = parse_settings(cmd);
            let kinds = [
                MouseActionKind::LeftClick,
                MouseActionKind::RightClick,
                MouseActionKind::MiddleClick,
                MouseActionKind::DoubleClick,
                MouseActionKind::WheelUp,
                MouseActionKind::WheelDown,
            ];
            let mut row = div().flex().flex_wrap().items_center().gap(px(5.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("鼠标动作："),
            );
            for (i, mk) in kinds.into_iter().enumerate() {
                row = row.child(
                    choice(
                        ("ms-k", c_idx * 10 + i),
                        mouse_kind_zh(mk),
                        m.kind == mk,
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let mut ms: MouseActionSettings = parse_settings(c);
                            ms.kind = mk;
                            if let Ok(j) = serde_json::to_string(&ms) {
                                c.command_settings = j;
                            }
                        });
                        cx.notify();
                    })),
                );
            }
            body = body.child(row);
            if matches!(
                m.kind,
                MouseActionKind::WheelUp | MouseActionKind::WheelDown
            ) {
                let deltas = [120, 240, 360, 600];
                let mut d_row = div().flex().flex_wrap().items_center().gap(px(5.0)).child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .child("滚动幅度："),
                );
                for (i, delta) in deltas.into_iter().enumerate() {
                    d_row = d_row.child(
                        choice(
                            ("ms-d", c_idx * 10 + i),
                            format!("{delta}"),
                            m.wheel_delta.abs() == delta,
                            theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            mutate_cmd(this, c_idx, |c| {
                                let mut ms: MouseActionSettings = parse_settings(c);
                                ms.wheel_delta = delta;
                                if let Ok(j) = serde_json::to_string(&ms) {
                                    c.command_settings = j;
                                }
                            });
                            cx.notify();
                        })),
                    );
                }
                body = body.child(d_row);
            }
        }
        PluginKind::Delay => {
            let d: DelaySettings = parse_settings(cmd);
            let presets = [50_u64, 100, 200, 300, 500, 1000, 2000];
            let mut row = div().flex().flex_wrap().items_center().gap(px(5.0)).child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child(format!("等待时长：{} ms", d.milliseconds)),
            );
            for (i, ms) in presets.into_iter().enumerate() {
                row = row.child(
                    choice(
                        ("dly-p", c_idx * 20 + i),
                        format!("{ms} ms"),
                        d.milliseconds == ms,
                        theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        mutate_cmd(this, c_idx, |c| {
                            let s = DelaySettings { milliseconds: ms };
                            if let Ok(j) = serde_json::to_string(&s) {
                                c.command_settings = j;
                            }
                        });
                        cx.notify();
                    })),
                );
            }
            body = body.child(row).child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        action_btn(("dly-sub", c_idx), "-50 ms", false, theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                mutate_cmd(this, c_idx, |c| {
                                    let cur: DelaySettings = parse_settings(c);
                                    let next = cur.milliseconds.saturating_sub(50).max(10);
                                    if let Ok(j) =
                                        serde_json::to_string(&DelaySettings { milliseconds: next })
                                    {
                                        c.command_settings = j;
                                    }
                                });
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        action_btn(("dly-add", c_idx), "+50 ms", false, theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                mutate_cmd(this, c_idx, |c| {
                                    let cur: DelaySettings = parse_settings(c);
                                    let next = (cur.milliseconds + 50).min(10_000);
                                    if let Ok(j) =
                                        serde_json::to_string(&DelaySettings { milliseconds: next })
                                    {
                                        c.command_settings = j;
                                    }
                                });
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        PluginKind::SendKeystrokes | PluginKind::Notifier => {
            let label = if kind == PluginKind::Notifier {
                "通知提示内容"
            } else {
                "要自动输入的文本内容（支持 Ctrl+V 粘贴）"
            };
            body = body.child(editable_field(
                ("cmd-text-input", c_idx),
                label,
                &cmd.command_settings,
                "点击输入内容...",
                ActiveTextInput::CmdText,
                shell,
                cx,
            ));
        }
        _ if inactive_plugin(kind) => {
            body = body.child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.warning)
                    .child(
                        "当前版本会保留这一步的配置，执行时将跳过它。可从“更多命令”添加替代步骤。",
                    ),
            );
        }
        _ => {
            body = body.child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child(format!("{}无需设置参数。", plugin_kind_zh(kind))),
            );
        }
    }

    body.into_any_element()
}
