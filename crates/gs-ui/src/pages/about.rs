//! About page: Safe Rust + GPUI architecture summary and runtime health.

use crate::pages::common::{badge, card, section_header};
use crate::shell::GestureSignShell;
use gpui::{AnyElement, Context, div, prelude::*, px};

/// Renders the About & Runtime Telemetry page.
pub fn render(shell: &GestureSignShell, _cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let health = state.daemon.health();

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(section_header(
            "GestureSign RS V2 — 鼠标手势优先版",
            "100% Safe Rust (#![forbid(unsafe_code)]) 与 DirectX 11 GPUI 硬件加速渲染引擎。",
            theme,
        ))
        .child(
            card(theme)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(badge("版本 2.0.0-rs", theme.accent, theme))
                        .child(badge(format!("手势模板：{}", health.gesture_count), theme.success, theme))
                        .child(badge(format!("应用规则：{}", health.app_rule_count), theme.accent, theme))
                        .child(badge(format!("已执行动作：{}", health.executed_actions), theme.success, theme))
                        .child(badge(format!("AI 防误触拦截：{}", health.vetoed_gestures), theme.warning, theme)),
                )
                .child(
                    div()
                        .text_size(px(theme.body_px()))
                        .text_color(theme.text)
                        .child(format!("共享配置目录：{}", state.data_dir.display())),
                )
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .child("完全兼容原版 .gest / .gsa / RadialMenus.json 配置格式；默认以鼠标右键手势与浅色主题运行。"),
                ),
        )
        .into_any_element()
}
