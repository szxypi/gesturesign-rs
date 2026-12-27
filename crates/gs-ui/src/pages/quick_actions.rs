//! Quick Actions & Native GPUI Radial Pie Menu Editor.

use crate::pages::common::{action_btn, badge, card, danger_btn, section_header};
use crate::shell::GestureSignShell;
use crate::widgets::icons::{IconKind, render_icon};
use crate::widgets::pie_overlay::render_pie_widget;
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{PieItem, PieItemKind, PieTheme};

/// Renders the Quick Actions / Radial Pie Menu configuration & live preview page.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let store = &state.radial_menus;
    let menu = store.menus.get(state.selected_menu_idx);

    let themes = [
        (PieTheme::FluentLight, "Fluent 浅色 (默认)"),
        (PieTheme::FluentDark, "Fluent 深色"),
        (PieTheme::NeonGlass, "霓虹玻璃"),
        (PieTheme::Minimalist, "极简轮廓"),
    ];
    let mut theme_row = div().flex().flex_wrap().gap(px(8.0));
    for (idx, (pt, label)) in themes.into_iter().enumerate() {
        let active = store.theme == pt;
        theme_row = theme_row.child(
            action_btn(("pie-theme", idx), label, active, theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.state.radial_menus.theme = pt;
                    this.state.sync_radial_menus();
                    cx.notify();
                },
            )),
        );
    }

    let mut item_list = div().flex().flex_col().gap(px(8.0));
    if let Some(m) = menu {
        for (i_idx, item) in m.items.iter().enumerate() {
            let hovered = state.hovered_pie_wedge == Some(i_idx);
            item_list = item_list.child(
                div()
                    .id(("pie-item-row", i_idx))
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(if hovered { theme.accent_soft } else { theme.surface })
                    .border_1()
                    .border_color(if hovered { theme.accent } else { theme.border })
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this, &is_hov, _, cx| {
                        this.state.hovered_pie_wedge = if is_hov { Some(i_idx) } else { None };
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
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(div().flex_shrink_0().child(render_icon(IconKind::Radial, 17.0, theme.accent)))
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
                                            .child(item.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme.meta_px()))
                                            .text_color(theme.muted)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(format!(
                                                "{} • {}",
                                                match item.kind {
                                                    PieItemKind::Hotkey => "快捷键",
                                                    PieItemKind::Command => "命令脚本",
                                                    PieItemKind::Uri => "网址/路径",
                                                    PieItemKind::Submenu => "子菜单",
                                                    PieItemKind::Macro => "宏输入",
                                                    PieItemKind::Redirect => "重定向",
                                                },
                                                item.data
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        danger_btn(("pie-del", i_idx), "移除", theme).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(m) =
                                    this.state.radial_menus.menus.get_mut(this.state.selected_menu_idx)
                                    && i_idx < m.items.len()
                                {
                                    m.items.remove(i_idx);
                                    this.state.sync_radial_menus();
                                }
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
    }

    let preview = if let Some(m) = menu {
        render_pie_widget(
            "pie-preview",
            m,
            store.theme,
            store.radius,
            state.hovered_pie_wedge,
            theme,
            cx,
        )
    } else {
        div().text_color(theme.muted).child("暂未配置环形轮盘菜单").into_any_element()
    };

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
                    "快捷动作轮盘（原生 GPUI 菜单）",
                    format!(
                        "全局唤起快捷键：{} • 零 WebView2 内存开销",
                        state.config.quick_actions_hotkey
                    ),
                    theme,
                ))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            action_btn("btn-add-wedge", "+ 新增扇区", false, theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    if let Some(m) =
                                        this.state.radial_menus.menus.get_mut(this.state.selected_menu_idx)
                                    {
                                        m.items.push(PieItem {
                                            name: format!("快捷动作 {}", m.items.len() + 1),
                                            icon: "✨".into(),
                                            angle: None,
                                            kind: PieItemKind::Hotkey,
                                            data: "Win+D".into(),
                                            children: Vec::new(),
                                        });
                                        this.state.sync_radial_menus();
                                    }
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(
                            action_btn(
                                "btn-toggle-pie-overlay",
                                if state.show_pie_overlay {
                                    "关闭浮层预览"
                                } else {
                                    "测试浮层效果"
                                },
                                true,
                                theme,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.show_pie_overlay = !this.state.show_pie_overlay;
                                cx.notify();
                            })),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(14.0))
                .child(
                    card(theme)
                        .flex_1()
                        .min_w(px(320.0))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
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
                                        .child("轮盘样式与扇区列表"),
                                )
                                .child(badge(
                                    format!("共 {} 项", menu.map_or(0, |m| m.items.len())),
                                    theme.accent,
                                    theme,
                                )),
                        )
                        .child(theme_row)
                        .child(item_list),
                )
                .child(
                    card(theme)
                        .w(px(440.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(preview),
                ),
        )
        .into_any_element()
}
