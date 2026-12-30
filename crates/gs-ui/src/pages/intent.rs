//! Local AI Intent Learning & Veto calibration page with live GPUI sample pad.

use crate::pages::common::{action_btn, card, choice, section_header, toggle_row};
use crate::shell::GestureSignShell;
use crate::state::PadMode;
use crate::widgets::gesture_canvas::paint_raw_strokes;
use gpui::{AnyElement, Context, MouseButton as GpuiMouseButton, canvas, div, prelude::*, px};
use gs_core::{IntentFrame, IntentLabel, IntentModel, IntentPoint, IntentSample, XorShift64};

/// Renders the Local Intent Learning dashboard, interactive pad, trainer, and scorecard.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();

    let scroll_cnt = state
        .intent_samples
        .iter()
        .filter(|s| s.label == IntentLabel::Scroll)
        .count();
    let gest_cnt = state
        .intent_samples
        .iter()
        .filter(|s| s.label == IntentLabel::Gesture)
        .count();

    let model_summary = match &state.intent_model {
        Some(m) => format!(
            "验证结果    滚动 {} 条，误报 {} 条。手势 {} 条，漏报 {} 条。{}",
            m.validation_scrolls,
            m.false_activations,
            m.validation_gestures,
            m.missed_gestures,
            if m.eligible_for_protection() {
                "已达到防误触要求。"
            } else {
                "尚未达到防误触要求。"
            }
        ),
        None => "滚动和手势各需至少 40 条样本，每类分 4 组以上采集。也可生成校准样本。".into(),
    };

    let is_scroll_mode = state.pad_mode == PadMode::IntentScroll;
    let is_gest_mode = !is_scroll_mode;
    let intent_stroke = state.intent_stroke.clone();
    let active_stroke = state.active_pad_stroke.clone();
    let pad_bounds = state.pad_bounds.clone();
    let stroke_color = theme.stroke;

    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(section_header(
            "意图识别",
            "区分滚动和手势，减少误触。样本和模型都保留在本机。",
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(10.0))
                .child(
                    toggle_row(
                        "tog-intent-bg",
                        "后台静默采集样本",
                        "在日常使用时收集纠正样本",
                        state.config.intent_background_learning,
                        theme,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.config.intent_background_learning =
                            !this.state.config.intent_background_learning;
                        this.state.sync_config();
                        cx.notify();
                    })),
                )
                .child(
                    toggle_row(
                        "tog-intent-veto",
                        "防误触拦截",
                        "当意图置信度低于 0.85 时拦截双指滚动引起的误识别",
                        state.config.intent_ai_veto,
                        theme,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.config.intent_ai_veto = !this.state.config.intent_ai_veto;
                        this.state.sync_config();
                        cx.notify();
                    })),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(12.0))
                .child(
                    card(theme)
                        .flex_1()
                        .min_w(px(320.0))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(theme.subhead_px()))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child("样本采集与训练"),
                        )
                        .child(sample_progress("滚动样本", scroll_cnt, theme))
                        .child(sample_progress("手势样本", gest_cnt, theme))
                        .child(
                            div()
                                .text_size(px(theme.meta_px()))
                                .text_color(theme.muted)
                                .child(model_summary),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(8.0))
                                .child(
                                    choice(
                                        "btn-mode-scroll",
                                        "录制滚动样本",
                                        is_scroll_mode,
                                        theme,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.state.pad_mode = PadMode::IntentScroll;
                                            this.state.intent_stroke.clear();
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    choice("btn-mode-gest", "录制手势样本", is_gest_mode, theme)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.pad_mode = PadMode::IntentGesture;
                                            this.state.intent_stroke.clear();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    action_btn(
                                        "btn-seed-intent",
                                        "生成 80 条校准样本",
                                        false,
                                        theme,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            let added = add_calibration_samples(
                                                &mut this.state.intent_samples,
                                            );
                                            this.state.status_banner = Some(if added == 0 {
                                                "已添加过校准样本，无需重复生成。".into()
                                            } else {
                                                format!("已添加 {added} 条校准样本。")
                                            });
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    action_btn("btn-train-intent", "训练本地模型", true, theme)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            match IntentModel::train(&this.state.intent_samples) {
                                                Ok(model) => {
                                                    this.state.daemon.intent_model =
                                                        Some(model.clone());
                                                    this.state.intent_model = Some(model);
                                                    this.state.status_banner = Some(
                                                        "已在本地完成意图模型训练与验证".into(),
                                                    );
                                                }
                                                Err(err) => {
                                                    this.state.status_banner =
                                                        Some(training_error(&err));
                                                }
                                            }
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(
                    card(theme)
                        .flex_1()
                        .min_w(px(320.))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(theme.subhead_px()))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(match state.pad_mode {
                                    PadMode::IntentScroll => "样本画板（当前标注：滚动）",
                                    PadMode::IntentGesture | PadMode::GestureTemplate => {
                                        "样本画板（当前标注：手势）"
                                    }
                                }),
                        )
                        .child(
                            div()
                                .id("intent-draw-pad")
                                .w_full()
                                .h(px(180.0))
                                .rounded(px(8.0))
                                .bg(theme.surface)
                                .border_1()
                                .border_color(theme.accent)
                                .overflow_hidden()
                                .on_mouse_down(
                                    GpuiMouseButton::Left,
                                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                                        if this.state.pad_mode == PadMode::GestureTemplate {
                                            this.state.pad_mode = PadMode::IntentGesture;
                                        }
                                        this.state.status_banner = None;
                                        this.state.intent_stroke.clear();
                                        this.state.active_pad_stroke.clear();
                                        let pt = this.state.window_to_pad_point(
                                            f32::from(ev.position.x),
                                            f32::from(ev.position.y),
                                        );
                                        this.state.active_pad_stroke.push(pt);
                                        cx.notify();
                                    }),
                                )
                                .on_mouse_move(cx.listener(
                                    |this, ev: &gpui::MouseMoveEvent, _, cx| {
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
                                        this.state.active_pad_stroke.push(pt);
                                        cx.notify();
                                    },
                                ))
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
                                                std::slice::from_ref(&intent_stroke),
                                                &active_stroke,
                                                stroke_color,
                                                3.0,
                                                window,
                                            );
                                        },
                                    )
                                    .size_full(),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

fn sample_progress(label: &'static str, count: usize, theme: crate::theme::GsTheme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .py(px(8.))
        .child(
            div().flex().justify_between().child(label).child(
                div()
                    .text_color(theme.accent)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(format!("{count} / 40")),
            ),
        )
        .child(
            div()
                .w_full()
                .h(px(6.))
                .rounded_full()
                .bg(theme.surface)
                .child(
                    div()
                        .w(gpui::relative(count.min(40) as f32 / 40.))
                        .h_full()
                        .rounded_full()
                        .bg(theme.accent),
                ),
        )
}

fn training_error(error: &str) -> String {
    match error {
        "Need >= 40 samples across >= 4 independent sessions per label." => {
            "样本不足。请分组录制滚动和手势，每类至少 4 组、共 40 条。也可以生成校准样本。".into()
        }
        "Samples must belong to recording sessions." => "样本缺少录制分组，请重新录制。".into(),
        "Insufficient training samples after session holdout split." => {
            "预留验证数据后，训练样本不足。请录制更多样本。".into()
        }
        "Stationary trace."
        | "Invalid trace."
        | "Unsupported or incomplete trace."
        | "Invalid duration."
        | "Non-monotonic sample time."
        | "Non-finite features."
        | "Invalid feature vector." => "样本中有无效轨迹。请按住左键，在画板上连续拖动。".into(),
        _ => format!("训练失败。{error}"),
    }
}

// Training deduplicates by ID. Keep the visible sample count on the same basis.
fn add_calibration_samples(samples: &mut Vec<IntentSample>) -> usize {
    let initial = samples.len();
    for sample in build_calibration_samples() {
        if !samples.iter().any(|s| s.id == sample.id) {
            samples.push(sample);
        }
    }
    samples.len() - initial
}

fn build_calibration_samples() -> Vec<IntentSample> {
    let mut rng = XorShift64::new(2026);
    let mut out = Vec::with_capacity(80);
    for idx in 0..80_usize {
        let is_gesture = idx >= 40;
        let sess = format!("sess_{}", idx % 8);
        let mut frames = Vec::with_capacity(14);
        let mut x = 120.0;
        let mut y = 120.0;
        for f in 0..14 {
            if is_gesture {
                let angle = (f as f64) * 0.22;
                x += angle.cos() * 24.0;
                y += angle.sin() * 24.0;
            } else {
                y += 18.0 + rng.next_f64() * 4.0;
                x += (rng.next_f64() - 0.5) * 1.5;
            }
            frames.push(IntentFrame {
                milliseconds: (f as f64) * 16.0,
                points: vec![
                    IntentPoint { contact: 1, x, y },
                    IntentPoint {
                        contact: 2,
                        x: x + 42.0,
                        y: y + 6.0,
                    },
                ],
            });
        }
        out.push(IntentSample {
            version: 1,
            id: format!("{idx:032x}"),
            session: sess,
            label: if is_gesture {
                IntentLabel::Gesture
            } else {
                IntentLabel::Scroll
            },
            frames,
            previous_gap_ms: if is_gesture { 1800.0 } else { 150.0 },
            candidate: None,
            prediction: None,
            blocked: false,
        });
    }
    out
}
