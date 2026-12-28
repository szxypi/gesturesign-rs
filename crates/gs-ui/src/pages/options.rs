//! Options page: Input devices, Accessibility, Themes, Xbox Big Screen, 90 Languages, OneDrive Sync & Diagnostics.

use crate::pages::common::{action_btn, badge, card, section_header, toggle_row};
use crate::shell::GestureSignShell;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{DataLocation, MouseButton, ThemeMode};

/// Renders Input, Accessibility, Localization, Sync, and Daemon Diagnostics options.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();

    let mouse_buttons = [
        (MouseButton::Right, "鼠标右键 (默认)"),
        (MouseButton::Middle, "鼠标中键"),
        (MouseButton::XButton1, "侧键 1 (后退)"),
        (MouseButton::XButton2, "侧键 2 (前进)"),
    ];
    let mut mouse_row = div().flex().flex_wrap().items_center().gap(px(8.0));
    for (idx, (btn, label)) in mouse_buttons.into_iter().enumerate() {
        let active = state.config.mouse_gesture_button == btn;
        mouse_row = mouse_row.child(
            action_btn(("mb", idx), label, active, theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.state.config.mouse_gesture_button = btn;
                    this.state.sync_config();
                    cx.notify();
                },
            )),
        );
    }

    let drag_thresholds = [(6, "敏锐 6px"), (8, "均衡 8px (默认)"), (14, "防抖 14px")];
    let mut drag_row = div().flex().flex_wrap().items_center().gap(px(8.0)).child(
        div()
            .text_size(px(theme.meta_px()))
            .text_color(theme.muted)
            .child("起手拖曳阈值（低于阈值还原普通点击菜单）："),
    );
    for (idx, (px_val, label)) in drag_thresholds.into_iter().enumerate() {
        let active = state.config.mouse_drag_threshold == px_val;
        drag_row = drag_row.child(
            action_btn(("mthresh", idx), label, active, theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.state.config.mouse_drag_threshold = px_val;
                    this.state.sync_config();
                    cx.notify();
                },
            )),
        );
    }

    let hold_delays = [
        (0_u32, "关闭"),
        (400_u32, "400ms"),
        (600_u32, "600ms (默认)"),
        (1000_u32, "1000ms"),
    ];
    let mut hold_row = div().flex().flex_wrap().items_center().gap(px(8.0)).child(
        div()
            .text_size(px(theme.meta_px()))
            .text_color(theme.muted)
            .child("按住静止后再拖动＝原生右键拖拽："),
    );
    for (idx, (delay_ms, label)) in hold_delays.into_iter().enumerate() {
        let active = state.config.mouse_hold_passthrough_ms == delay_ms;
        hold_row = hold_row.child(
            action_btn(("mhold", idx), label, active, theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.state.config.mouse_hold_passthrough_ms = delay_ms;
                    this.state.sync_config();
                    cx.notify();
                },
            )),
        );
    }

    let theme_modes = [
        (ThemeMode::Light, "浅色 (默认)"),
        (ThemeMode::Dark, "深色"),
        (ThemeMode::HighContrast, "高对比度"),
        (ThemeMode::System, "跟随系统"),
    ];
    let mut theme_row = div().flex().flex_wrap().gap(px(8.0));
    for (idx, (mode, label)) in theme_modes.into_iter().enumerate() {
        let active = state.config.theme_mode == mode;
        theme_row = theme_row.child(
            action_btn(("tm", idx), label, active, theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.state.config.theme_mode = mode;
                    this.state.sync_config();
                    cx.notify();
                },
            )),
        );
    }

    let lang_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(
            action_btn(("lang", 0_usize), "简体中文 (当前)", true, theme).on_click(cx.listener(
                |this, _, _, cx| {
                    this.state.set_language("zh-CN");
                    cx.notify();
                },
            )),
        )
        .child(badge("其他语种将在后续版本中适配", theme.muted, theme));

    let mut logs_box = div().flex().flex_col().gap(px(6.0));
    for ev in state.daemon.logs.iter().rev().take(8) {
        logs_box = logs_box.child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child(format!("[{}] {}", ev.timestamp_ms, ev.message)),
        );
    }
    if state.daemon.logs.is_empty() {
        logs_box = logs_box.child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child("暂无后台识别引擎诊断日志。"),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(section_header(
            "系统选项、输入设备与外观",
            format!(
                "当前界面为简体中文（已索引 {} 种多语言包供后续扩展） • 配置目录：{}",
                state.available_locales.len(),
                state.data_dir.display()
            ),
            theme,
        ))
        .child(
            card(theme)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(theme.subhead_px()))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("鼠标手势触发键与过滤策略（默认以鼠标操作为主）"),
                )
                .child(mouse_row)
                .child(drag_row)
                .child(hold_row)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(
                            toggle_row(
                                "opt-rocker",
                                "摇杆快捷手势（按住右键 + 点左键后退）",
                                "在 Chrome / Edge / 资源管理器中无需滑动轨迹即可快速后退",
                                state.config.mouse_rocker_enabled,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.mouse_rocker_enabled =
                                    !this.state.config.mouse_rocker_enabled;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        )
                        .child(
                            toggle_row(
                                "opt-wheel-tab",
                                "按住右键 + 滚轮切换浏览器标签",
                                "仅在 Chrome 等浏览器内生效，其他窗口的滚轮保持原样",
                                state.config.mouse_wheel_tab_switch,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.mouse_wheel_tab_switch =
                                    !this.state.config.mouse_wheel_tab_switch;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        )
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(
                            toggle_row(
                                "opt-wheel-volume",
                                "其他窗口按住右键 + 滚轮调节音量",
                                "默认关闭，避免干扰看图、设计和游戏软件",
                                state.config.mouse_wheel_volume_global,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.mouse_wheel_volume_global =
                                    !this.state.config.mouse_wheel_volume_global;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        )
                        .child(
                            toggle_row(
                                "opt-smart-pass",
                                "智能透传（推荐）",
                                "全屏游戏、隐藏或锁定鼠标指针、正在拖动或打开菜单的程序，右键直接交还应用",
                                state.config.smart_passthrough,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.smart_passthrough =
                                    !this.state.config.smart_passthrough;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(
                            toggle_row(
                                "opt-mouse-trail",
                                "鼠标手势轨迹",
                                "按住手势触发键拖动时显示鼠标轨迹",
                                state.config.show_mouse_trail,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.show_mouse_trail =
                                    !this.state.config.show_mouse_trail;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        )
                        .child(
                            toggle_row(
                                "opt-trail-hud",
                                "动作提示",
                                "拖动时预览匹配的手势和动作名称",
                                state.config.show_gesture_action_hint,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.show_gesture_action_hint =
                                    !this.state.config.show_gesture_action_hint;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(
                            toggle_row(
                                "opt-full",
                                "全屏应用时自动忽略",
                                "在全屏游戏或全屏视频播放时直接透传鼠标按键",
                                state.config.ignore_fullscreen,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.ignore_fullscreen =
                                    !this.state.config.ignore_fullscreen;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        )
                        .child(
                            toggle_row(
                                "opt-edge-pref",
                                "保留系统触控板与浏览器内置手势",
                                "优先兼容 Edge 自带鼠标手势与 Windows 11 三/四指系统手势",
                                state.config.prefer_edge_gestures,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.prefer_edge_gestures =
                                    !this.state.config.prefer_edge_gestures;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        ),
                ),
        )
        .child(
            card(theme)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(theme.subhead_px()))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("界面主题、无障碍与存储位置"),
                        )
                        .child(badge(
                            if theme.is_dark { "深色界面" } else { "浅色界面" },
                            theme.accent,
                            theme,
                        )),
                )
                .child(theme_row)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(theme.meta_px()))
                                .text_color(theme.muted)
                                .child(format!(
                                    "轨迹线宽：{:.0}px | 最小采样步距：{}px",
                                    state.config.visual_feedback_width,
                                    state.config.minimum_point_distance
                                )),
                        )
                        .child(
                            action_btn("btn-w-dec", "线宽 -", false, theme).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.state.config.visual_feedback_width =
                                        (this.state.config.visual_feedback_width - 1.0).clamp(2.0, 24.0);
                                    this.state.sync_config();
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            action_btn("btn-w-inc", "线宽 +", false, theme).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.state.config.visual_feedback_width =
                                        (this.state.config.visual_feedback_width + 1.0).clamp(2.0, 24.0);
                                    this.state.sync_config();
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(
                            toggle_row(
                                "opt-a11y-ctrl",
                                "大号辅助控件与字体",
                                "增大按钮点击热区与全局文字尺寸",
                                state.config.accessibility_large_controls,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.accessibility_large_controls =
                                    !this.state.config.accessibility_large_controls;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        )
                        .child(
                            toggle_row(
                                "opt-a11y-num",
                                "显示手势轨迹序号",
                                "在手势预览缩略图上显示数字序号标记",
                                state.config.accessibility_trail_numbers,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.accessibility_trail_numbers =
                                    !this.state.config.accessibility_trail_numbers;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(
                            toggle_row(
                                "opt-xbox",
                                "Xbox 全屏掌机体验模式",
                                "处于全屏游戏或掌机模式时自动隐藏顶部窗口装饰栏",
                                state.config.xbox_big_screen_mode,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.xbox_big_screen_mode =
                                    !this.state.config.xbox_big_screen_mode;
                                this.state.sync_config();
                                cx.notify();
                            })),
                        )
                        .child(
                            toggle_row(
                                "opt-onedrive",
                                "OneDrive 配置同步 (Apps\\GestureSign V2)",
                                "将 Actions.gsa 与 Gestures.gest 保存在 OneDrive 文件夹",
                                state.config.data_location == DataLocation::OneDrive,
                                theme,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.config.data_location =
                                    if this.state.config.data_location == DataLocation::OneDrive {
                                        DataLocation::Local
                                    } else {
                                        DataLocation::OneDrive
                                    };
                                this.state.persist_all();
                                cx.notify();
                            })),
                        ),
                ),
        )
        .child(
            card(theme)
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
                                .text_size(px(theme.subhead_px()))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("界面语言设置（当前全部显示中文，其他语言将在后续版本适配）"),
                        )
                        .child(badge("简体中文", theme.accent, theme)),
                )
                .child(lang_row)
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .child("提示：当前阶段界面文字统一以简体中文显示，后续版本将逐步完善多语种本地化映射。"),
                ),
        )
        .child(
            card(theme)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(theme.subhead_px()))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("后台识别引擎诊断日志"),
                )
                .child(logs_box),
        )
        .into_any_element()
}
