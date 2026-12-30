//! About page: Safe Rust + GPUI architecture summary and runtime health.

use crate::pages::common::card;
use crate::shell::GestureSignShell;
use gpui::{AnyElement, Context, div, prelude::*, px};

/// Displays the binary version and live session totals.
pub fn render(shell: &GestureSignShell, _cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let health = state.daemon.health();

    let mut rows = card(theme).flex().flex_col().gap(px(12.)).child(
        div()
            .text_size(px(theme.subhead_px()))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child("运行概况"),
    );
    for (name, value) in [
        ("手势模板", health.gesture_count.to_string()),
        ("应用规则", health.app_rule_count.to_string()),
        ("本次执行动作", health.executed_actions.to_string()),
        ("防误触拦截", health.vetoed_gestures.to_string()),
    ] {
        rows = rows.child(
            div()
                .pt(px(12.))
                .flex()
                .justify_between()
                .border_t_1()
                .border_color(theme.border)
                .child(div().text_color(theme.muted).child(name))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(value)),
        );
    }
    div()
        .max_w(px(840.))
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(20.))
                .py(px(12.))
                .child(
                    div()
                        .size(px(72.))
                        .flex_shrink_0()
                        .rounded(px(16.))
                        .bg(theme.accent)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(crate::widgets::icons::render_icon(
                            crate::widgets::icons::IconKind::Gesture,
                            42.,
                            theme.on_accent(),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(theme.title_px()))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("GestureSign RS"),
                        )
                        .child(div().text_color(theme.muted).child(concat!(
                            "版本 ",
                            env!("CARGO_PKG_VERSION"),
                            "    Rust / GPUI"
                        ))),
                ),
        )
        .child(rows)
        .child(
            card(theme)
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(theme.subhead_px()))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("配置目录"),
                )
                .child(
                    div()
                        .bg(theme.bg)
                        .p(px(12.))
                        .rounded(px(6.))
                        .child(state.data_dir.display().to_string()),
                )
                .child(div().text_color(theme.muted).child(
                    "兼容 .gest、.gsa 与 RadialMenus.json 配置文件。默认使用鼠标右键和浅色主题。",
                )),
        )
        .into_any_element()
}
