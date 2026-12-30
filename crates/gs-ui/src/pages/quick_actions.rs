//! Quick Actions & Native GPUI Radial Pie Menu Editor.

use crate::pages::common::{action_btn, badge, card, choice, empty_state, section_header};
use crate::shell::GestureSignShell;
use crate::widgets::icons::{IconKind, render_icon};
use crate::widgets::pie_overlay::{pie_item_description, render_pie_widget};
use gpui::{AnyElement, Context, div, prelude::*, px};
use gs_core::{PieItem, PieItemKind, PieMenu, PieTheme};

/// Renders the Quick Actions / Radial Pie Menu configuration & live preview page.
pub fn render(shell: &GestureSignShell, cx: &mut Context<GestureSignShell>) -> AnyElement {
    let state = &shell.state;
    let theme = state.theme();
    let store = &state.radial_menus;
    let menu = store.menus.get(state.selected_menu_idx);
    let empty = menu.is_none_or(|m| m.items.is_empty());

    let themes = [
        (PieTheme::FluentLight, "浅色"),
        (PieTheme::FluentDark, "深色"),
        (PieTheme::NeonGlass, "霓虹玻璃"),
        (PieTheme::Minimalist, "极简轮廓"),
    ];
    let mut theme_row = div().flex().flex_wrap().gap(px(8.0));
    for (idx, (pt, label)) in themes.into_iter().enumerate() {
        let active = store.theme == pt;
        theme_row = theme_row.child(choice(("pie-theme", idx), label, active, theme).on_click(
            cx.listener(move |this, _, _, cx| {
                this.state.radial_menus.theme = pt;
                this.state.sync_radial_menus();
                cx.notify();
            }),
        ));
    }

    let mut item_list = div().flex().flex_col();
    if let Some(m) = menu {
        for (i_idx, item) in m.items.iter().enumerate() {
            let hovered = state.hovered_pie_wedge == Some(i_idx);
            item_list = item_list.child(
                div()
                    .id(("pie-item-row", i_idx))
                    .px(px(10.0))
                    .py(px(8.))
                    .rounded(px(6.))
                    .bg(if hovered {
                        theme.accent_soft
                    } else {
                        theme.card
                    })
                    .border_b_1()
                    .border_color(if hovered { theme.accent } else { theme.border })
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
                            .child(div().flex_shrink_0().child(render_icon(
                                IconKind::Radial,
                                17.0,
                                theme.accent,
                            )))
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
                                            .child(pie_item_description(item, true)),
                                    ),
                            ),
                    )
                    .child(shell.remove_button(
                        ("pie-del", i_idx),
                        "移除",
                        format!("轮盘扇区「{}」", item.name),
                        cx,
                        move |this| {
                            if let Some(m) = this
                                .state
                                .radial_menus
                                .menus
                                .get_mut(this.state.selected_menu_idx)
                                && i_idx < m.items.len()
                            {
                                m.items.remove(i_idx);
                                this.state.hovered_pie_wedge = None;
                                this.state.sync_radial_menus();
                            }
                        },
                    )),
            );
        }
    }

    if empty {
        item_list = item_list.child(empty_state(
            "还没有轮盘动作",
            "点击“新增扇区”添加第一个快捷动作。默认快捷键 Win+D 可显示桌面。",
            theme,
        ));
    }
    let preview = menu.filter(|m| !m.items.is_empty()).map(|m| {
        render_pie_widget(
            "pie-preview",
            m,
            (store.theme, theme),
            150.,
            state.hovered_pie_wedge,
            &shell.pie_scroll,
            cx,
        )
    });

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
                    "快捷轮盘",
                    format!(
                        "按 {} 打开轮盘，点击项目执行命令。",
                        state.config.quick_actions_hotkey
                    ),
                    theme,
                ))
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            action_btn("btn-add-wedge", "新增扇区", empty, theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    if this.state.radial_menus.menus.is_empty() {
                                        this.state.selected_menu_idx = 0;
                                        this.state.radial_menus.menus.push(PieMenu {
                                            name: "快捷轮盘".into(),
                                            shortcut: this
                                                .state
                                                .config
                                                .quick_actions_hotkey
                                                .clone(),
                                            condition: String::new(),
                                            centered: false,
                                            items: Vec::new(),
                                        });
                                    }
                                    if let Some(m) = this
                                        .state
                                        .radial_menus
                                        .menus
                                        .get_mut(this.state.selected_menu_idx)
                                    {
                                        m.items.push(PieItem {
                                            name: format!("快捷动作 {}", m.items.len() + 1),
                                            icon: String::new(),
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
                        .when(!empty, |el| {
                            el.child(
                                action_btn(
                                    "btn-toggle-pie-overlay",
                                    if state.show_pie_overlay {
                                        "关闭浮层预览"
                                    } else {
                                        "预览轮盘"
                                    },
                                    true,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| this.open_pie_preview(window, cx),
                                )),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .when(shell.compact, |el| el.flex_col_reverse())
                .gap(px(20.0))
                .child(
                    card(theme)
                        .flex_1()
                        .min_w(px(320.0))
                        .when(shell.compact, |el| el.w_full().flex_none())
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
                .when_some(preview, |el, preview| {
                    el.child(
                        div()
                            .w(px(432.))
                            .when(shell.compact, |el| el.w_full())
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(preview),
                    )
                }),
        )
        .into_any_element()
}
