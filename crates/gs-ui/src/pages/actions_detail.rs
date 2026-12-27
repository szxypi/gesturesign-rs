//! Action detail, gesture binding/drawing editor & command chain panel for `pages/actions.rs`.

use crate::pages::common::{action_btn, badge, danger_btn};
use crate::shell::GestureSignShell;
use crate::state::{ActiveTextInput, NavTab, PadMode, UiState};
use crate::theme::GsTheme;
use crate::widgets::gesture_canvas::{paint_raw_strokes, render_gesture_thumbnail};
use gpui::{AnyElement, Context, MouseButton as GpuiMouseButton, canvas, div, prelude::*, px};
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

/// Renders the right-hand action name editor, bound-gesture picker/pad, and command sequence builder.
pub fn render_action_detail(
    state: &UiState,
    action: Option<&Action>,
    theme: GsTheme,
    cx: &mut Context<GestureSignShell>,
) -> AnyElement {
    let Some(act) = action else {
        return div()
            .text_size(px(theme.body_px()))
            .text_color(theme.muted)
            .child("请在左侧选择一条动作，或点击上方“+ 新建动作”创建并绑定手势。")
            .into_any_element();
    };

    let bound_gesture = state
        .gestures
        .gestures()
        .iter()
        .enumerate()
        .find(|(_, g)| g.name == act.gesture_name);
    let bound_thumb = bound_gesture.and_then(|(_, g)| {
        g.point_patterns.first().map(|pat| {
            render_gesture_thumbnail(
                pat,
                64.0,
                48.0,
                theme,
                state.config.accessibility_trail_numbers,
            )
        })
    });
    let bound_fingers = bound_gesture
        .and_then(|(_, g)| g.point_patterns.first())
        .map_or(0, |p| p.points.len());
    let bound_gesture_idx = bound_gesture.map(|(i, _)| i);

    let name_editing = state.active_input == Some(ActiveTextInput::ActionName);
    let action_name_box = div()
        .id("act-name-input")
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(8.0))
        .bg(theme.surface)
        .border_1()
        .border_color(if name_editing { theme.accent } else { theme.border })
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.active_input = Some(ActiveTextInput::ActionName);
            cx.notify();
        }))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(theme.subhead_px()))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(if act.name.is_empty() { theme.muted } else { theme.text })
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(if act.name.is_empty() {
                    "点击此处输入动作名称...".to_string()
                } else {
                    act.name.clone()
                }),
        )
        .child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(if name_editing { theme.accent } else { theme.muted })
                .flex_shrink_0()
                .child(if name_editing { "输入中 (Enter保存)" } else { "点击改名" }),
        );

    let mut gesture_summary_left = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .items_center()
        .gap(px(10.0));
    if let Some(t) = bound_thumb {
        gesture_summary_left = gesture_summary_left.child(div().flex_shrink_0().child(t));
    }
    gesture_summary_left = gesture_summary_left.child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(theme.body_px()))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(if act.gesture_name.is_empty() {
                                "未绑定手势".to_string()
                            } else {
                                format!("触发手势：{}", act.gesture_name)
                            }),
                    )
                    .child(badge(
                        if bound_fingers == 1 {
                            "鼠标/单笔".to_string()
                        } else if bound_fingers > 1 {
                            format!("{bound_fingers}指")
                        } else {
                            "未匹配模板".to_string()
                        },
                        theme.accent,
                        theme,
                    )),
            )
            .child(
                div()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .child("支持更换已有手势模板，或在下方直接手绘新手势并绑定。"),
            ),
    );

    let mut gesture_section = div()
        .p(px(10.0))
        .rounded(px(10.0))
        .bg(theme.surface)
        .border_1()
        .border_color(if state.action_gesture_picker_open {
            theme.accent
        } else {
            theme.border
        })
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
                .child(gesture_summary_left)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(
                            action_btn(
                                "btn-toggle-gesture-picker",
                                if state.action_gesture_picker_open {
                                    "收起手势编辑"
                                } else {
                                    "编辑/更换手势"
                                },
                                !state.action_gesture_picker_open,
                                theme,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.action_gesture_picker_open =
                                    !this.state.action_gesture_picker_open;
                                cx.notify();
                            })),
                        )
                        .child(
                            action_btn("btn-jump-gestures-lib", "前往手势库", false, theme)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(gi) = bound_gesture_idx {
                                        this.state.selected_gesture_idx = gi;
                                    }
                                    this.state.active_tab = NavTab::Gestures;
                                    this.state.active_input = None;
                                    cx.notify();
                                })),
                        ),
                ),
        );

    if state.action_gesture_picker_open {
        let filter_pills = [(1_usize, "鼠标/单笔"), (2_usize, "多指手势"), (0_usize, "全部模板")];
        let mut filter_row = div().flex().flex_wrap().items_center().gap(px(6.0)).child(
            div()
                .text_size(px(theme.meta_px()))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.muted)
                .child("选择模板："),
        );
        for (f_mode, label) in filter_pills {
            let active = state.action_gesture_filter == f_mode;
            filter_row = filter_row.child(
                action_btn(("act-g-filter", f_mode), label, active, theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.state.action_gesture_filter = f_mode;
                        cx.notify();
                    },
                )),
            );
        }

        let mut picker_grid = div().flex().flex_wrap().gap(px(6.0));
        for (g_idx, gest) in state.gestures.gestures().iter().enumerate() {
            let fingers = gest.point_patterns.first().map_or(0, |p| p.points.len());
            let matches_filter = match state.action_gesture_filter {
                1 => fingers == 1,
                2 => fingers > 1,
                _ => true,
            };
            if !matches_filter {
                continue;
            }
            let is_bound = gest.name == act.gesture_name;
            let g_name = gest.name.clone();
            let thumb = gest.point_patterns.first().map(|p| {
                render_gesture_thumbnail(
                    p,
                    74.0,
                    50.0,
                    theme,
                    state.config.accessibility_trail_numbers,
                )
            });
            let mut tile = div()
                .id(("pick-gest", g_idx))
                .w(px(90.0))
                .p(px(6.0))
                .rounded(px(8.0))
                .bg(if is_bound { theme.accent_soft } else { theme.card })
                .border_1()
                .border_color(if is_bound { theme.accent } else { theme.border })
                .cursor_pointer()
                .hover(|s| s.border_color(theme.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.bind_selected_action_gesture(&g_name);
                    cx.notify();
                }))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0));
            if let Some(t) = thumb {
                tile = tile.child(t);
            }
            tile = tile.child(
                div()
                    .w_full()
                    .text_size(px(theme.meta_px()))
                    .font_weight(if is_bound {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(theme.text)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(gest.name.clone()),
            );
            picker_grid = picker_grid.child(tile);
        }

        let pad_strokes = state.pad_strokes.clone();
        let active_stroke = state.active_pad_stroke.clone();
        let pad_bounds = state.pad_bounds.clone();
        let stroke_color = theme.stroke;
        let stroke_w = state.config.visual_feedback_width.clamp(2.0, 14.0);
        let matched_name = state.pad_preview_match.clone();

        let mut draw_row = div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .child(
                action_btn("btn-act-pad-clear", "清空画板", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.state.pad_strokes.clear();
                        this.state.active_pad_stroke.clear();
                        this.state.pad_preview_match = None;
                        cx.notify();
                    },
                )),
            )
            .child(
                action_btn("btn-act-pad-save-bind", "保存新画手势并绑定", true, theme).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state.save_pad_and_bind_to_selected_action();
                        cx.notify();
                    }),
                ),
            );
        if let Some(matched) = matched_name.clone() {
            let m_bind = matched.clone();
            draw_row = draw_row.child(
                action_btn("btn-act-pad-use-match", format!("直接绑定「{matched}」"), true, theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.pad_strokes.clear();
                        this.state.active_pad_stroke.clear();
                        this.state.pad_preview_match = None;
                        this.state.bind_selected_action_gesture(&m_bind);
                        cx.notify();
                    })),
            );
        }

        gesture_section = gesture_section
            .child(filter_row)
            .child(picker_grid)
            .child(
                div()
                    .pt(px(6.0))
                    .border_t_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(theme.meta_px()))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(format!(
                                "或者在下方直接手绘新手势：{}",
                                matched_name
                                    .as_deref()
                                    .map_or("按住鼠标左键拖动绘制", |m| m)
                            )),
                    )
                    .child(
                        div()
                            .id("action-gesture-draw-pad")
                            .w_full()
                            .h(px(160.0))
                            .rounded(px(8.0))
                            .bg(theme.card)
                            .border_1()
                            .border_color(theme.accent)
                            .overflow_hidden()
                            .on_mouse_down(
                                GpuiMouseButton::Left,
                                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                    this.state.pad_mode = PadMode::GestureTemplate;
                                    this.state.active_pad_stroke.clear();
                                    let pt = this.state.window_to_pad_point(
                                        f32::from(ev.position.x),
                                        f32::from(ev.position.y),
                                    );
                                    this.state.active_pad_stroke.push(pt);
                                    cx.notify();
                                }),
                            )
                            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                                if this.state.active_pad_stroke.is_empty() {
                                    return;
                                }
                                if ev.pressed_button != Some(GpuiMouseButton::Left) {
                                    this.state.finish_active_pad_stroke();
                                    cx.notify();
                                    return;
                                }
                                let pt = this.state.window_to_pad_point(
                                    f32::from(ev.position.x),
                                    f32::from(ev.position.y),
                                );
                                if let Some(&last) = this.state.active_pad_stroke.last() {
                                    let dx = pt.x - last.x;
                                    let dy = pt.y - last.y;
                                    if dx * dx + dy * dy >= 16 {
                                        this.state.active_pad_stroke.push(pt);
                                        cx.notify();
                                    }
                                }
                            }))
                            .on_mouse_up(
                                GpuiMouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    if !this.state.active_pad_stroke.is_empty() {
                                        this.state.finish_active_pad_stroke();
                                        cx.notify();
                                    }
                                }),
                            )
                            .child(
                                canvas(
                                    move |_bounds, _window, _cx| {},
                                    move |bounds, _, window, _cx| {
                                        if let Ok(mut b) = pad_bounds.lock() {
                                            *b = (
                                                f32::from(bounds.origin.x),
                                                f32::from(bounds.origin.y),
                                                f32::from(bounds.size.width),
                                                f32::from(bounds.size.height),
                                            );
                                        }
                                        paint_raw_strokes(
                                            bounds,
                                            &pad_strokes,
                                            &active_stroke,
                                            stroke_color,
                                            stroke_w,
                                            window,
                                        );
                                    },
                                )
                                .size_full(),
                            ),
                    )
                    .child(
                        div()
                            .id("action-draft-gesture-input")
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .bg(theme.card)
                            .border_1()
                            .border_color(
                                if state.active_input == Some(ActiveTextInput::DraftName) {
                                    theme.accent
                                } else {
                                    theme.border
                                },
                            )
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.active_input = Some(ActiveTextInput::DraftName);
                                cx.notify();
                            }))
                            .text_size(px(theme.body_px()))
                            .text_color(if state.draft_name.is_empty() {
                                theme.muted
                            } else {
                                theme.text
                            })
                            .child(if state.draft_name.is_empty() {
                                "可选：点击输入新手势名称（留空自动生成）...".to_string()
                            } else {
                                state.draft_name.clone()
                            }),
                    )
                    .child(draw_row),
            );
    }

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
        .child(action_name_box)
        .child(gesture_section)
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
                            this.state.action_gesture_picker_open = false;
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
