//! Gesture Library & Interactive Multi-Stage GPUI Drawing Canvas.

use crate::pages::common::{action_btn, badge, card, danger_btn, section_header};
use crate::shell::GestureSignShell;
use crate::state::{ActiveTextInput, PadMode};
use crate::widgets::gesture_canvas::{paint_raw_strokes, render_gesture_thumbnail};
use gpui::{AnyElement, Context, MouseButton as GpuiMouseButton, canvas, div, prelude::*, px};

/// Renders the Gestures library grid + interactive drawing & recording pad.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let q = state.search_query.trim().to_ascii_lowercase();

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
        filter_bar = filter_bar.child(
            action_btn(("g-filter", f_cnt), label, active, theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.state.gesture_finger_filter = f_cnt;
                    cx.notify();
                },
            )),
        );
    }

    let mut grid = div().flex().flex_wrap().gap(px(10.0));
    for (idx, gest) in state.gestures.gestures().iter().enumerate() {
        let fingers = gest
            .point_patterns
            .first()
            .map_or(0, |p| p.points.len());
        if state.gesture_finger_filter != 0 && fingers != state.gesture_finger_filter {
            continue;
        }
        if !q.is_empty() && !gest.name.to_ascii_lowercase().contains(&q) {
            continue;
        }
        let selected = idx == state.selected_gesture_idx;
        let thumb = gest.point_patterns.first().map(|p| {
            render_gesture_thumbnail(p, 132.0, 92.0, theme, state.config.accessibility_trail_numbers)
        });
        let mut tile = div()
            .id(("gest-tile", idx))
            .w(px(150.0))
            .p(px(8.0))
            .rounded(px(10.0))
            .bg(if selected { theme.accent_soft } else { theme.surface })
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
                .child(badge(
                    if fingers == 1 { "鼠标/1F".into() } else { format!("{fingers}指") },
                    theme.accent,
                    theme,
                )),
        );
        grid = grid.child(tile);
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
                .child("交互式手势录制画板"),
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
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child(format!(
                    "实时识别匹配：{}",
                    state.pad_preview_match.as_deref().unwrap_or("请在上方按住鼠标左键拖动绘制")
                )),
        )
        .child(
            div()
                .id("draft-name-input")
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
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.active_input = Some(ActiveTextInput::DraftName);
                    cx.notify();
                }))
                .text_size(px(theme.body_px()))
                .text_color(if state.draft_name.is_empty() { theme.muted } else { theme.text })
                .child(state.field_text(
                    ActiveTextInput::DraftName,
                    &state.draft_name,
                    "点击此处输入新手势名称...",
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .child(action_btn("btn-pad-clear", "清空", false, theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.state.pad_strokes.clear();
                        this.state.active_pad_stroke.clear();
                        this.state.pad_preview_match = None;
                        cx.notify();
                    },
                )))
                .child(action_btn("btn-pad-save", "保存模板", true, theme).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state.save_pad_as_gesture();
                        cx.notify();
                    }),
                ))
                .child(danger_btn("btn-del-gest", "删除", theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(g) = this
                            .state
                            .gestures
                            .gestures()
                            .get(this.state.selected_gesture_idx)
                            .cloned()
                        {
                            this.state.gestures.delete_gesture(&g.name);
                            this.state.selected_gesture_idx = 0;
                            this.state.sync_gestures();
                        }
                        cx.notify();
                    },
                ))),
        );

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(section_header(
                    "手势模板库",
                    format!(
                        "已加载 {} 个手势模板 • 优先支持鼠标单笔手势（按住鼠标右键触发）及多指触控手势",
                        state.gestures.gestures().len()
                    ),
                    theme,
                ))
                .child(filter_bar),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(12.0))
                .child(card(theme).flex_1().min_w(px(240.0)).overflow_hidden().child(grid))
                .child(recorder),
        )
        .into_any_element()
}
