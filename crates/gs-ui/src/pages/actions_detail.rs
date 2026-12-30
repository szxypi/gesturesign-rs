//! Action detail, gesture binding/conflict editor & command chain panel for `pages/actions.rs`.

use crate::pages::actions_commands::{command_preview, inactive_plugin, render_commands_section};
use crate::pages::common::{action_btn, badge, choice, empty_state};
use crate::shell::GestureSignShell;
use crate::state::{ActiveTextInput, NavTab, PadMode};
use crate::theme::GsTheme;
use crate::widgets::gesture_canvas::{paint_raw_strokes, render_gesture_thumbnail};
use crate::widgets::scroll::focus_target;
use gpui::{AnyElement, Context, MouseButton as GpuiMouseButton, canvas, div, prelude::*, px};
use gs_core::Action;
use std::collections::HashSet;

/// Renders the right-hand action editor, conflict-aware gesture binding pad, and command builder.
pub fn render_action_detail(
    shell: &GestureSignShell,
    action: Option<&Action>,
    global_override: Option<String>,
    theme: GsTheme,
    cx: &mut Context<GestureSignShell>,
) -> AnyElement {
    let state = &shell.state;
    let Some(act) = action else {
        return empty_state(
            "这个应用还没有动作",
            "点击“新建动作”，选择触发手势并设置要执行的命令。",
            theme,
        );
    };

    let app_idx = state.selected_app_idx;
    let act_idx = state.selected_action_idx;
    let action_count = state.apps.rules.get(app_idx).map_or(0, |r| r.actions.len());

    let conflicts = state.action_gesture_conflicts(app_idx, act_idx);
    let bound_gesture = state
        .gestures
        .gestures()
        .iter()
        .enumerate()
        .find(|(_, g)| g.name == act.gesture_name);
    let touch = crate::pages::tiptap_edges::touch_label(&act.gesture_name);
    let missing_template =
        !act.gesture_name.trim().is_empty() && bound_gesture.is_none() && touch.is_none();

    let bound_thumb = bound_gesture.and_then(|(_, g)| {
        g.point_patterns.first().map(|pat| {
            render_gesture_thumbnail(
                pat,
                if shell.wide { 184. } else { 144. },
                if shell.wide { 136. } else { 116. },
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
    let name_display = shell.field_text(ActiveTextInput::ActionName, &act.name, "输入动作名称");

    let action_name_box = shell
        .input_box(
            "act-name-input",
            ActiveTextInput::ActionName,
            "动作名称",
            &act.name,
            cx,
        )
        .px(px(6.))
        .py(px(4.))
        .rounded(px(6.))
        .bg(if name_editing { theme.bg } else { theme.card })
        .border_1()
        .border_color(if name_editing {
            theme.accent
        } else {
            theme.card
        })
        .hover(|s| s.bg(theme.bg))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(if name_editing {
                    theme.subhead_px()
                } else {
                    theme.subhead_px() + 2.
                }))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(if act.name.is_empty() && !name_editing {
                    theme.muted
                } else {
                    theme.text
                })
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(name_display),
        )
        .child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(theme.accent)
                .flex_shrink_0()
                .child(if name_editing {
                    "按 Enter 保存"
                } else {
                    "重命名"
                }),
        );

    let act_toolbar = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(
            action_btn(
                "btn-toggle-act",
                if act.is_enabled {
                    "停用动作"
                } else {
                    "启用动作"
                },
                !act.is_enabled,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(app) = this.state.apps.rules.get_mut(this.state.selected_app_idx)
                    && let Some(act) = app.actions.get_mut(this.state.selected_action_idx)
                {
                    act.is_enabled = !act.is_enabled;
                    this.state.sync_apps();
                }
                cx.notify();
            })),
        )
        .child(
            action_btn("btn-dup-act", "复制动作", false, theme).on_click(cx.listener(
                |this, _, _, cx| {
                    this.cancel_confirmation();
                    this.state.search_query.clear();
                    this.state.duplicate_selected_action();
                    this.action_scroll
                        .handle
                        .scroll_to_item(this.state.selected_action_idx);
                    cx.notify();
                },
            )),
        )
        .when(act_idx > 0, |el| {
            el.child(
                action_btn("btn-act-up", "上移", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.cancel_confirmation();
                        this.state.move_selected_action(true);
                        if this.state.search_query.is_empty() {
                            this.action_scroll
                                .handle
                                .scroll_to_item(this.state.selected_action_idx);
                        }
                        cx.notify();
                    },
                )),
            )
        })
        .when(act_idx + 1 < action_count, |el| {
            el.child(
                action_btn("btn-act-dn", "下移", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.cancel_confirmation();
                        this.state.move_selected_action(false);
                        if this.state.search_query.is_empty() {
                            this.action_scroll
                                .handle
                                .scroll_to_item(this.state.selected_action_idx);
                        }
                        cx.notify();
                    },
                )),
            )
        })
        .child(
            action_btn("btn-test-act", "测试运行", false, theme).on_click(cx.listener(
                |this, _, _, cx| {
                    if let Some(app) = this.state.apps.rules.get(this.state.selected_app_idx)
                        && let Some(act) = app.actions.get(this.state.selected_action_idx)
                    {
                        let enabled = act.commands.iter().filter(|cmd| cmd.is_enabled);
                        let skipped = enabled
                            .clone()
                            .filter(|cmd| {
                                inactive_plugin(gs_plugins::PluginKind::from_class_name(
                                    &cmd.plugin_class,
                                ))
                            })
                            .count();
                        this.state.status_banner = Some(if !act.is_enabled {
                            "动作已停用，请先启用再测试。".into()
                        } else if enabled.count() == skipped {
                            if skipped > 0 {
                                format!("当前版本不支持这 {skipped} 步，未执行任何命令。")
                            } else {
                                "请先添加或启用命令。".into()
                            }
                        } else {
                            let actuator = gs_win32::Win32Actuator;
                            let report = gs_plugins::execute_command_chain(
                                act,
                                &gs_plugins::CommandContext::default(),
                                &actuator,
                            );
                            let mut message = format!(
                                "已测试「{}」，执行 {} 步。",
                                act.name,
                                report.executed_steps.saturating_sub(skipped)
                            );
                            if skipped > 0 {
                                message.push_str(&format!("已跳过 {skipped} 个不支持的步骤。"));
                            }
                            if !report.errors.is_empty() {
                                message.push_str(&format!(
                                    "发生 {} 个错误。{}",
                                    report.errors.len(),
                                    report.errors.join("。")
                                ));
                            }
                            message
                        });
                    }
                    cx.notify();
                },
            )),
        )
        .child(shell.remove_button(
            "btn-del-act",
            "删除动作",
            format!("动作「{}」", act.name),
            cx,
            |this| {
                this.state.delete_selected_action();
            },
        ));

    let activate_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child("唤醒指针下的窗口"),
        )
        .child(
            choice(
                "btn-act-win-auto",
                "自动",
                act.activate_window.is_none(),
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(app) = this.state.apps.rules.get_mut(this.state.selected_app_idx)
                    && let Some(a) = app.actions.get_mut(this.state.selected_action_idx)
                {
                    a.activate_window = None;
                    this.state.sync_apps();
                }
                cx.notify();
            })),
        )
        .child(
            choice(
                "btn-act-win-on",
                "始终唤醒",
                act.activate_window == Some(true),
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(app) = this.state.apps.rules.get_mut(this.state.selected_app_idx)
                    && let Some(a) = app.actions.get_mut(this.state.selected_action_idx)
                {
                    a.activate_window = Some(true);
                    this.state.sync_apps();
                }
                cx.notify();
            })),
        )
        .child(
            choice(
                "btn-act-win-off",
                "不唤醒",
                act.activate_window == Some(false),
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(app) = this.state.apps.rules.get_mut(this.state.selected_app_idx)
                    && let Some(a) = app.actions.get_mut(this.state.selected_action_idx)
                {
                    a.activate_window = Some(false);
                    this.state.sync_apps();
                }
                cx.notify();
            })),
        );

    let gest_badge_text = if act.gesture_name.trim().is_empty() {
        "未绑定".to_string()
    } else if missing_template {
        "模板缺失".to_string()
    } else if touch.is_some() {
        "触控".to_string()
    } else if bound_fingers == 1 {
        match state.config.mouse_gesture_button {
            gs_core::MouseButton::Right => "按住右键",
            gs_core::MouseButton::Middle => "按住中键",
            gs_core::MouseButton::XButton1 => "按住侧键 1",
            gs_core::MouseButton::XButton2 => "按住侧键 2",
            _ => "鼠标单笔",
        }
        .to_string()
    } else if bound_fingers > 1 {
        format!("{bound_fingers}指")
    } else {
        "已绑定".to_string()
    };
    let gest_badge_color = if missing_template {
        theme.warning
    } else if act.gesture_name.trim().is_empty() {
        theme.muted
    } else {
        theme.accent
    };

    let is_touch = touch.is_some();
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(
            action_btn(
                "btn-toggle-gesture-picker",
                if state.action_gesture_picker_open {
                    "收起手势编辑"
                } else {
                    "更换手势"
                },
                false,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.action_gesture_picker_open = !this.state.action_gesture_picker_open;
                cx.notify();
            })),
        )
        .when(!act.gesture_name.trim().is_empty(), |el| {
            el.child(
                action_btn("btn-unbind-gesture", "解绑", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.state.bind_selected_action_gesture("");
                        cx.notify();
                    },
                )),
            )
        })
        .child(
            action_btn(
                "btn-jump-gestures-lib",
                if touch.is_some() {
                    "点按与边缘"
                } else {
                    "手势库"
                },
                false,
                theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(gi) = bound_gesture_idx {
                    this.state.selected_gesture_idx = gi;
                }
                this.state.search_query.clear();
                this.state.gesture_finger_filter = 0;
                this.navigate(if is_touch {
                    NavTab::TipTapEdges
                } else {
                    NavTab::Gestures
                });
                this.gesture_scroll.reset();
                cx.notify();
            })),
        );
    let command = match act.commands.iter().find(|cmd| cmd.is_enabled) {
        Some(cmd) => command_preview(cmd, theme),
        None => div()
            .text_color(theme.warning)
            .child("暂无启用的命令")
            .into_any_element(),
    };
    let gesture_summary_row = div()
        .flex()
        .items_center()
        .gap(px(if shell.wide { 20. } else { 12. }))
        .when_some(bound_thumb, |el, thumb| el.child(thumb))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(badge(gest_badge_text, gest_badge_color, theme))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(if act.gesture_name.is_empty() {
                                    "选择或录制一个手势".into()
                                } else {
                                    format!(
                                        "触发手势    {}",
                                        touch.as_deref().unwrap_or(&act.gesture_name)
                                    )
                                }),
                        ),
                )
                .child(command)
                .child(controls),
        );

    let mut gesture_section = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(gesture_summary_row);

    if !conflicts.is_empty() {
        gesture_section = gesture_section.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .bg(theme.card)
                .border_1()
                .border_color(theme.danger)
                .text_size(px(theme.meta_px()))
                .text_color(theme.danger)
                .child(format!(
                    "手势冲突：当前应用中「{}」也绑定了相同手势，运行时将只执行排在最前面的动作。",
                    conflicts.join("、")
                )),
        );
    } else if missing_template {
        gesture_section = gesture_section.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .bg(theme.card)
                .border_1()
                .border_color(theme.warning)
                .text_size(px(theme.meta_px()))
                .text_color(theme.warning)
                .child("未在手势库中找到该模板，请更换为已有模板或直接在下方重新绘制并绑定。"),
        );
    } else if let Some(global_name) = global_override {
        gesture_section = gesture_section.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .bg(theme.card)
                .border_1()
                .border_color(theme.accent)
                .text_size(px(theme.meta_px()))
                .text_color(theme.accent)
                .child(format!(
                    "优先覆盖：在当前应用中，此手势将覆盖全局动作「{global_name}」。"
                )),
        );
    }

    if state.action_gesture_picker_open {
        let used_by_others: HashSet<&str> = state
            .apps
            .rules
            .get(app_idx)
            .map(|r| {
                r.actions
                    .iter()
                    .enumerate()
                    .filter(|(i, a)| *i != act_idx && a.is_enabled && !a.gesture_name.is_empty())
                    .map(|(_, a)| a.gesture_name.as_str())
                    .collect()
            })
            .unwrap_or_default();

        let filter_pills = [
            (1_usize, "鼠标/单笔"),
            (2_usize, "多指手势"),
            (0_usize, "全部模板"),
        ];
        let mut filter_row = div().flex().flex_wrap().items_center().gap(px(6.0)).child(
            div()
                .text_size(px(theme.meta_px()))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.muted)
                .child("选择手势，灰色表示已占用"),
        );
        for (f_mode, label) in filter_pills {
            let active = state.action_gesture_filter == f_mode;
            filter_row = filter_row.child(
                choice(("act-g-filter", f_mode), label, active, theme).on_click(cx.listener(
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
            let is_used = used_by_others.contains(gest.name.as_str());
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
            let mut tile = focus_target(("pick-gest", g_idx))
                .role(gpui::Role::Button)
                .aria_label(format!("绑定手势 {}", gest.name))
                .aria_selected(is_bound)
                .focus_visible(|s| s.border_color(theme.text))
                .w(px(94.0))
                .p(px(6.0))
                .rounded(px(8.0))
                .bg(if is_bound {
                    theme.accent_soft
                } else {
                    theme.card
                })
                .border_1()
                .border_color(if is_bound {
                    theme.accent
                } else if is_used {
                    theme.warning
                } else {
                    theme.border
                })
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
                    .text_color(if is_used && !is_bound {
                        theme.muted
                    } else {
                        theme.text
                    })
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(if is_used && !is_bound {
                        format!("{} (已用)", gest.name)
                    } else {
                        gest.name.clone()
                    }),
            );
            picker_grid = picker_grid.child(tile);
        }

        let pad_strokes = state.pad_strokes.clone();
        let active_stroke = state.active_pad_stroke.clone();
        let pad_bounds = state.pad_bounds.clone();
        let stroke_color = theme.stroke;
        let stroke_w = state.config.visual_feedback_width.clamp(2.0, 14.0);
        let matched_name = state.pad_preview_match.clone();
        let draft_editing = state.active_input == Some(ActiveTextInput::DraftName);
        let draft_display = shell.field_text(
            ActiveTextInput::DraftName,
            &state.draft_name,
            "新手势名称，留空自动生成",
        );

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
            .child(crate::pages::gestures::save_template_button(
                shell, true, cx,
            ));
        if let Some(matched) = matched_name.clone() {
            let m_bind = matched.clone();
            draw_row = draw_row.child(
                action_btn(
                    "btn-act-pad-use-match",
                    format!(
                        "直接绑定「{}」",
                        if matched.chars().count() > 16 {
                            format!("{}…", matched.chars().take(15).collect::<String>())
                        } else {
                            matched.clone()
                        }
                    ),
                    false,
                    theme,
                )
                .aria_description(matched)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.pad_strokes.clear();
                    this.state.active_pad_stroke.clear();
                    this.state.pad_preview_match = None;
                    this.state.bind_selected_action_gesture(&m_bind);
                    cx.notify();
                })),
            );
        }

        gesture_section = gesture_section.child(filter_row).child(picker_grid).child(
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
                        .child(if let Some(name) = matched_name.as_deref() {
                            format!("匹配手势「{name}」。可直接绑定，或将轨迹另存为新模板。")
                        } else if state.pad_strokes.is_empty() {
                            "也可以按住鼠标左键，在画板上绘制新手势。".into()
                        } else {
                            "没有匹配的手势，可保存并绑定新模板。".into()
                        }),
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
                                this.state.status_banner = None;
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
                    shell
                        .input_box(
                            "action-draft-gesture-input",
                            ActiveTextInput::DraftName,
                            "新手势名称",
                            &state.draft_name,
                            cx,
                        )
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .bg(theme.card)
                        .border_1()
                        .border_color(if draft_editing {
                            theme.accent
                        } else {
                            theme.border
                        })
                        .text_size(px(theme.body_px()))
                        .text_color(if state.draft_name.is_empty() && !draft_editing {
                            theme.muted
                        } else {
                            theme.text
                        })
                        .child(draft_display),
                )
                .child(draw_row),
        );
    }

    div()
        .flex()
        .flex_col()
        .child(action_name_box)
        .gap(px(16.))
        .child(gesture_section)
        .child(
            div()
                .border_t_1()
                .border_color(theme.border)
                .pt(px(16.))
                .child(render_commands_section(shell, act, theme, cx)),
        )
        .child(
            div()
                .border_t_1()
                .border_color(theme.border)
                .pt(px(16.))
                .child(activate_row),
        )
        .child(act_toolbar)
        .into_any_element()
}
