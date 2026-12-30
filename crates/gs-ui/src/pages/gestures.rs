//! Gesture Library & Interactive Multi-Stage GPUI Drawing Canvas.

use crate::pages::common::{action_btn, card, choice, empty_state, section_header};
use crate::shell::GestureSignShell;
use crate::state::{ActiveTextInput, PadMode};
use crate::widgets::gesture_canvas::{paint_raw_strokes, render_gesture_thumbnail};
use crate::widgets::scroll::focus_target;
use gpui::{AnyElement, Context, MouseButton as GpuiMouseButton, canvas, div, prelude::*, px};

fn template_usage(shell: &GestureSignShell, name: &str) -> usize {
    shell
        .state
        .apps
        .rules
        .iter()
        .flat_map(|app| &app.actions)
        .filter(|act| act.gesture_name == name)
        .count()
}

/// Both drawing pads share the same explicit overwrite confirmation.
pub(super) fn save_template_button(
    shell: &GestureSignShell,
    bind: bool,
    cx: &Context<GestureSignShell>,
) -> gpui::Stateful<gpui::Div> {
    let (id, label) = if bind {
        ("btn-act-pad-save-bind", "保存并绑定")
    } else {
        ("btn-pad-save", "保存模板")
    };
    let theme = shell.state.theme();
    let name = shell.state.draft_name.trim();
    let existing = !name.is_empty()
        && shell
            .state
            .gestures
            .gestures()
            .iter()
            .any(|g| g.name == name);
    let save = move |this: &mut GestureSignShell| {
        if bind {
            this.state.save_pad_and_bind_to_selected_action();
        } else if let Some(name) = this.state.save_pad_as_gesture() {
            this.state.gesture_finger_filter = 0;
            this.state.search_query.clear();
            if let Some(index) = this
                .state
                .gestures
                .gestures()
                .iter()
                .position(|g| g.name == name)
            {
                this.state.selected_gesture_idx = index;
            }
            if !existing {
                this.gesture_scroll.handle.scroll_to_bottom();
            }
        }
    };
    if existing && !shell.state.pad_strokes.is_empty() {
        let used = template_usage(shell, name);
        let prompt =
            format!("覆盖手势「{name}」？使用它的 {used} 个动作将改用新轨迹。按 Esc 取消。");
        shell.confirm_button(
            id,
            prompt,
            |id, armed| {
                let title = if !armed {
                    label
                } else if bind {
                    "覆盖并绑定"
                } else {
                    "确认覆盖"
                };
                action_btn(id, title, !armed, theme)
                    .when(armed, |el| {
                        el.text_color(theme.danger).border_color(theme.danger)
                    })
                    .aria_description(format!("覆盖已有手势「{name}」"))
            },
            cx,
            save,
        )
    } else {
        action_btn(id, label, true, theme).on_click(cx.listener(move |this, _, _, cx| {
            save(this);
            cx.notify();
        }))
    }
}

/// Renders the Gestures library grid + interactive drawing & recording pad.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let q = state.search_query.trim().to_ascii_lowercase();

    let empty = state.gestures.gestures().is_empty();
    let filters = [
        (0, "全部"),
        (1, "单笔/鼠标"),
        (2, "双指"),
        (3, "三指"),
        (4, "四指"),
        (5, "五指"),
    ];
    let mut filter_bar = div().flex().flex_wrap().gap(px(6.0));
    for (f_cnt, label) in filters {
        let active = state.gesture_finger_filter == f_cnt;
        filter_bar = filter_bar.child(choice(("g-filter", f_cnt), label, active, theme).on_click(
            cx.listener(move |this, _, _, cx| {
                this.state.gesture_finger_filter = f_cnt;
                this.gesture_scroll.reset();
                cx.notify();
            }),
        ));
    }

    let mut grid = div().flex().flex_wrap().gap(px(12.));
    let mut found = false;
    let mut selected_name = None;
    for (idx, gest) in state.gestures.gestures().iter().enumerate() {
        let fingers = gest.point_patterns.first().map_or(0, |p| p.points.len());
        if state.gesture_finger_filter != 0 && fingers != state.gesture_finger_filter {
            continue;
        }
        if !q.is_empty() && !gest.name.to_ascii_lowercase().contains(&q) {
            continue;
        }
        let selected = idx == state.selected_gesture_idx;
        found = true;
        if selected {
            selected_name = Some(gest.name.clone());
        }
        let thumb = gest.point_patterns.first().map(|p| {
            render_gesture_thumbnail(
                p,
                124.0,
                80.0,
                theme,
                state.config.accessibility_trail_numbers,
            )
        });
        let mut tile = focus_target(("gest-tile", idx))
            .role(gpui::Role::Button)
            .aria_label(gest.name.clone())
            .aria_selected(selected)
            .focus_visible(|s| s.border_color(theme.text))
            .hover(|s| s.border_color(theme.accent))
            .w(px(142.0))
            .p(px(8.0))
            .rounded(px(10.0))
            .bg(if selected {
                theme.accent_soft
            } else {
                theme.card
            })
            .border_1()
            .border_color(if selected { theme.accent } else { theme.border })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.selected_gesture_idx = idx;
                cx.notify();
            }))
            .flex()
            .flex_col()
            .gap(px(6.0));
        if let Some(t) = thumb {
            tile = tile.child(t);
        }
        tile = tile.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(theme.body_px()))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(gest.name.clone()),
                )
                .when(fingers > 1, |el| {
                    el.child(
                        div()
                            .text_size(px(theme.meta_px()))
                            .text_color(theme.muted)
                            .child(format!("{fingers} 指")),
                    )
                }),
        );
        grid = grid.child(tile);
    }

    if !found && !empty {
        grid = grid.child(div().w_full().child(empty_state(
            "没有匹配的手势",
            "切换手指数筛选，或清空搜索词。",
            theme,
        )));
    }
    let pad_strokes = state.pad_strokes.clone();
    let active_stroke = state.active_pad_stroke.clone();
    let pad_bounds = state.pad_bounds.clone();
    let stroke_color = theme.stroke;
    let stroke_w = state.config.visual_feedback_width.clamp(2.0, 14.0);

    let recorder = card(theme)
        .w_full()
        .max_w(px(360.0))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_size(px(theme.subhead_px()))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("录制新手势"),
        )
        .child(
            div()
                .id("gesture-draw-pad")
                .w_full()
                .h(px(230.0))
                .rounded(px(10.0))
                .bg(theme.surface)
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
                    let pt = this
                        .state
                        .window_to_pad_point(f32::from(ev.position.x), f32::from(ev.position.y));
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
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child(if let Some(name) = &state.pad_preview_match {
                    format!("匹配手势「{name}」")
                } else if state.pad_strokes.is_empty() {
                    "按住鼠标左键，在画板上绘制手势。".into()
                } else {
                    "没有匹配的手势，可将轨迹保存为新模板。".into()
                }),
        )
        .child(
            shell
                .input_box(
                    "draft-name-input",
                    ActiveTextInput::DraftName,
                    "新手势名称",
                    &state.draft_name,
                    cx,
                )
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .bg(theme.surface)
                .border_1()
                .border_color(if state.active_input == Some(ActiveTextInput::DraftName) {
                    theme.accent
                } else {
                    theme.border
                })
                .text_size(px(theme.body_px()))
                .text_color(if state.draft_name.is_empty() {
                    theme.muted
                } else {
                    theme.text
                })
                .child(shell.field_text(
                    ActiveTextInput::DraftName,
                    &state.draft_name,
                    "新手势名称，留空自动生成",
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    action_btn("btn-pad-clear", "清空", false, theme).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.state.pad_strokes.clear();
                            this.state.active_pad_stroke.clear();
                            this.state.pad_preview_match = None;
                            cx.notify();
                        },
                    )),
                )
                .child(save_template_button(shell, false, cx))
                .when_some(selected_name, |el, name| {
                    let used = template_usage(shell, &name);
                    let subject = if used > 0 {
                        format!("手势「{name}」（{used} 个动作将失去触发轨迹）")
                    } else {
                        format!("手势「{name}」")
                    };
                    el.child(shell.remove_button(
                        "btn-del-gest",
                        "删除所选",
                        subject,
                        cx,
                        move |this| {
                            this.state.gestures.delete_gesture(&name);
                            this.state.selected_gesture_idx = 0;
                            this.gesture_scroll.reset();
                            this.state.sync_gestures();
                            this.state.status_banner = Some(format!("已删除手势「{name}」"));
                        },
                    ))
                }),
        );

    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(section_header(
                    "手势库",
                    if empty {
                        "还没有手势。请在画板上画出第一个手势，输入名称后保存模板。".into()
                    } else {
                        format!(
                            "共 {} 个模板。圆点标记起点，箭头指示方向。",
                            state.gestures.gestures().len()
                        )
                    },
                    theme,
                ))
                .when(!empty, |el| el.child(filter_bar)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(12.0))
                .when(shell.compact, |el| el.flex_col())
                .when(!empty, |el| {
                    el.child(
                        div()
                            .min_w(px(0.))
                            .relative()
                            .when(shell.compact, |el| el.w_full())
                            .when(!shell.compact, |el| el.flex_1())
                            .child(
                                shell
                                    .gesture_scroll
                                    .pane("gesture-results")
                                    .pr(px(16.))
                                    .max_h(px(if shell.compact {
                                        278.
                                    } else {
                                        (shell.viewport_height - 212.).clamp(272., 680.)
                                    }))
                                    .child(grid),
                            )
                            .child(shell.gesture_scroll.bar(
                                "gesture-scrollbar",
                                theme.muted,
                                theme.accent,
                            )),
                    )
                })
                .child(
                    recorder
                        .when(shell.compact, |el| el.max_w_full())
                        .when(empty && !shell.compact, |el| el.max_w(px(580.))),
                ),
        )
        .into_any_element()
}
