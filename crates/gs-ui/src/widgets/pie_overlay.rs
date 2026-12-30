//! Native GPUI vector rendering and click-to-run overlay for GestureSign V2 Radial Pie Menu.

use crate::shell::GestureSignShell;
use crate::theme::GsTheme;
use crate::widgets::icons::{IconKind, render_icon};
use crate::widgets::scroll::{ScrollArea, focus_target};
use gpui::{
    AnyElement, Bounds, BoxShadow, Context, PathBuilder, Pixels, Point, Window, canvas, div, hsla,
    point, prelude::*, px,
};
use gs_core::{PieItem, PieItemKind, PieLayout, PieMenu, PieTheme};
use gs_plugins::{HotKeySettings, PlatformActuator, RunCommandSettings};

/// Keep the editor preview and the global popup's interaction state independent.
pub(crate) trait PieHost: Sized + 'static {
    fn hover(&mut self, index: Option<usize>);
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn select(&mut self, item: &PieItem, window: &mut Window, cx: &mut Context<Self>);
}

impl PieHost for GestureSignShell {
    fn hover(&mut self, index: Option<usize>) {
        self.state.hovered_pie_wedge = index;
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_pie_preview(window, cx);
    }

    fn select(&mut self, item: &PieItem, window: &mut Window, cx: &mut Context<Self>) {
        self.state.status_banner = Some(execute_pie_item(item));
        if self.state.show_pie_overlay {
            self.close_pie_preview(window, cx);
        }
        self.state.hovered_pie_wedge = None;
    }
}

// RadialMenus.json uses a bare URI scheme for the default browser action.
fn opens_default_browser(item: &PieItem) -> bool {
    item.kind == PieItemKind::Uri && matches!(item.data.trim(), "https://" | "http://")
}

pub(crate) fn pie_item_description(item: &PieItem, with_kind: bool) -> String {
    if opens_default_browser(item) {
        return "打开默认浏览器".into();
    }
    if !with_kind {
        return item.data.clone();
    }
    let kind = match item.kind {
        PieItemKind::Hotkey => "快捷键",
        PieItemKind::Command => "命令脚本",
        PieItemKind::Uri => "网址/路径",
        PieItemKind::Submenu => "子菜单",
        PieItemKind::Macro => "宏输入",
        PieItemKind::Redirect => "重定向",
    };
    format!("{kind}    {}", item.data)
}

pub(crate) fn pie_size(radius: f32) -> f32 {
    radius * 2.0 + 132.0
}

/// Check actual button rectangles, including custom angles near the start of the circle.
fn radial_positions(
    angles: &[f64],
    radius: f32,
    width: f32,
    height: f32,
) -> Option<Vec<(f32, f32)>> {
    let mut positions: Vec<(f32, f32)> = Vec::with_capacity(angles.len());
    for degrees in angles {
        let radians = (degrees - 90.).to_radians() as f32;
        let x = radius * 0.88 * radians.cos();
        let y = radius * 0.88 * radians.sin();
        let overlaps_center =
            x.abs() < (width + 100.) * 0.5 + 6. && y.abs() < (height + 44.) * 0.5 + 6.;
        if overlaps_center
            || positions
                .iter()
                .any(|(vx, vy)| (vx - x).abs() < width + 6. && (vy - y).abs() < height + 6.)
        {
            return None;
        }
        positions.push((x, y));
    }
    Some(positions)
}

/// Both the settings preview and the independent popup use the same hit targets.
pub(crate) fn render_pie_widget<T: PieHost>(
    id_prefix: &'static str,
    menu: &PieMenu,
    (pie_theme, ui_theme): (PieTheme, GsTheme),
    radius: f32,
    hovered_idx: Option<usize>,
    scroll: &ScrollArea,
    cx: &mut Context<T>,
) -> AnyElement {
    let angles = PieLayout::arrange(&menu.items, None);
    let size_px = pie_size(radius);
    let center = size_px * 0.5;
    let (width, height) = if ui_theme.large_controls {
        (132., 46.)
    } else {
        (120., 40.)
    };
    let positions = radial_positions(&angles, radius, width, height);

    let ui_theme = if ui_theme.high_contrast {
        ui_theme
    } else {
        match pie_theme {
            PieTheme::FluentDark => GsTheme::dark(false, ui_theme.large_controls),
            PieTheme::FluentLight => GsTheme::light(false, ui_theme.large_controls),
            PieTheme::NeonGlass => GsTheme {
                accent: gpui::rgb(0xf4afff),
                surface: gpui::rgb(0x2c1a3f),
                ..GsTheme::dark(false, ui_theme.large_controls)
            },
            PieTheme::Minimalist => GsTheme {
                accent: ui_theme.text,
                accent_soft: ui_theme.card_hover,
                ..ui_theme
            },
        }
    };
    let ring_bg = ui_theme.border.into();
    let accent: gpui::Hsla = ui_theme.accent.into();
    let angles_for_paint = angles;
    let radial = positions.is_some() && !menu.items.is_empty();
    let eff_radius = radius;

    let mut container = div()
        .id(id_prefix)
        .w(px(size_px))
        .h(px(size_px))
        .relative()
        .flex_shrink_0()
        .rounded(px(if radial { size_px * 0.5 } else { 16. }))
        .bg(ui_theme.surface)
        .border_1()
        .border_color(ui_theme.border)
        .shadow(vec![BoxShadow {
            color: hsla(0.61, 0.35, 0.04, 0.14),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(24.0),
            spread_radius: px(0.0),
            inset: false,
        }]);

    if radial {
        container = container.child(
            canvas(
                move |_bounds, _window, _cx| {},
                move |bounds: Bounds<Pixels>, _, window: &mut Window, _cx| {
                    let cx_p = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
                    let cy_p = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;

                    paint_ring(window, cx_p, cy_p, eff_radius, 2.0, ring_bg);
                    paint_ring(window, cx_p, cy_p, eff_radius * 0.42, 1.5, accent);

                    for (idx, &deg) in angles_for_paint.iter().enumerate() {
                        let rad = (deg - 90.0).to_radians() as f32;
                        let inner_r = eff_radius * 0.42;
                        let outer_r = eff_radius * 0.88;
                        let mut pb = PathBuilder::stroke(px(if hovered_idx == Some(idx) {
                            3.5
                        } else {
                            1.5
                        }));
                        pb.move_to(point(
                            px(cx_p + inner_r * rad.cos()),
                            px(cy_p + inner_r * rad.sin()),
                        ));
                        pb.line_to(point(
                            px(cx_p + outer_r * rad.cos()),
                            px(cy_p + outer_r * rad.sin()),
                        ));
                        if let Ok(path) = pb.build() {
                            let col = if hovered_idx == Some(idx) {
                                accent
                            } else {
                                hsla(accent.h, accent.s, accent.l, 0.42)
                            };
                            window.paint_path(path, col);
                        }
                    }
                },
            )
            .size_full(),
        );

        container = container.child(
            div()
                .absolute()
                .left(px(center - 50.0))
                .top(px(center - 22.0))
                .w(px(100.0))
                .h(px(44.0))
                .rounded(px(22.0))
                .bg(ui_theme.accent)
                .border_1()
                .border_color(ui_theme.accent)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(ui_theme.meta_px()))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(ui_theme.on_accent())
                .child(
                    div()
                        .min_w(px(0.))
                        .px(px(8.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(menu.name.clone()),
                ),
        );
    } else {
        container = container
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .overflow_hidden()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(ui_theme.subhead_px()))
                            .text_color(ui_theme.text)
                            .child(menu.name.clone()),
                    )
                    .child(
                        div()
                            .text_color(ui_theme.muted)
                            .text_size(px(ui_theme.meta_px()))
                            .child(format!("{} 项", menu.items.len())),
                    ),
            );
        if menu.items.is_empty() {
            return container
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(14.))
                        .child(render_icon(IconKind::Radial, 40., ui_theme.accent))
                        .child(
                            div()
                                .text_color(ui_theme.text)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_size(px(ui_theme.subhead_px()))
                                .child("轮盘还没有动作"),
                        )
                        .child(
                            div()
                                .text_size(px(ui_theme.body_px()))
                                .text_color(ui_theme.muted)
                                .text_center()
                                .child("请在“快捷轮盘”页选择“新增扇区”。"),
                        )
                        .child(
                            crate::pages::common::action_btn(
                                "empty-close",
                                "关闭",
                                false,
                                ui_theme,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.close(window, cx);
                                    cx.stop_propagation();
                                },
                            )),
                        ),
                )
                .into_any_element();
        }
    }

    let mut list = scroll
        .pane("pie-list")
        .size_full()
        .pr(px(16.))
        .flex()
        .flex_col()
        .gap(px(6.));
    for (idx, item) in menu.items.iter().enumerate() {
        let active = hovered_idx == Some(idx);
        let item_for_click = item.clone();
        let wedge_icon = match item.kind {
            PieItemKind::Hotkey => IconKind::Bolt,
            PieItemKind::Command => IconKind::Sliders,
            PieItemKind::Uri => IconKind::Info,
            PieItemKind::Submenu => IconKind::Radial,
            PieItemKind::Macro | PieItemKind::Redirect => IconKind::Spark,
        };

        let description = pie_item_description(item, false);
        let button = focus_target((id_prefix, idx))
            .role(gpui::Role::Button)
            .aria_label(item.name.clone())
            .aria_description(description.clone())
            .focus_visible(|s| s.border_color(ui_theme.accent).bg(ui_theme.accent_soft))
            .flex_shrink_0()
            .h(px(height))
            .px(px(10.0))
            .rounded(px(10.0))
            .bg(if active {
                ui_theme.accent_soft
            } else {
                ui_theme.card
            })
            .border_1()
            .border_color(if active {
                ui_theme.accent
            } else {
                ui_theme.border
            })
            .cursor_pointer()
            .hover(|s| s.border_color(ui_theme.accent))
            .on_hover(cx.listener(move |this, &is_hov: &bool, _, cx| {
                this.hover(is_hov.then_some(idx));
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select(&item_for_click, window, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .text_size(px(ui_theme.meta_px()))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(ui_theme.text)
            .child(render_icon(wedge_icon, 14.0, ui_theme.accent))
            .child(
                div()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(item.name.clone()),
            );
        if let Some(positions) = &positions {
            let (x, y) = positions[idx];
            container = container.child(
                button
                    .absolute()
                    .left(px(center + x - width * 0.5))
                    .top(px(center + y - height * 0.5))
                    .w(px(width)),
            );
        } else {
            list = list.child(
                button.w_full().justify_start().child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_right()
                        .text_color(ui_theme.muted)
                        .child(description),
                ),
            );
        }
    }

    if !radial {
        container = container.child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.))
                .child(list)
                .child(scroll.bar("pie-scrollbar", ui_theme.muted, ui_theme.accent)),
        );
    }
    container.into_any_element()
}

pub(crate) fn execute_pie_item(item: &PieItem) -> String {
    let actuator = gs_win32::Win32Actuator;
    let res = match item.kind {
        PieItemKind::Hotkey => {
            let hk = HotKeySettings::parse_shortcut(&item.data);
            if hk.key_codes.is_empty() {
                Err("快捷键无效".into())
            } else {
                actuator.send_hotkey(&hk)
            }
        }
        PieItemKind::Command => actuator.run_script(&RunCommandSettings {
            command: item.data.clone(),
            ..RunCommandSettings::default()
        }),
        PieItemKind::Uri if opens_default_browser(item) => actuator.open_default_browser(),
        PieItemKind::Uri => actuator.launch_path(&item.data, ""),
        PieItemKind::Macro => actuator.send_text(&item.data),
        PieItemKind::Submenu if item.children.is_empty() => Err("子菜单没有可用动作".into()),
        PieItemKind::Submenu => Err("请在独立轮盘中打开子菜单".into()),
        PieItemKind::Redirect => Err("暂不支持重定向动作".into()),
    };
    match res {
        Ok(()) => format!(
            "已执行轮盘动作「{}」（{}）",
            item.name,
            pie_item_description(item, false)
        ),
        Err(err) => format!("轮盘动作「{}」执行失败：{err}", item.name),
    }
}

fn paint_ring(window: &mut Window, cx: f32, cy: f32, radius: f32, width: f32, color: gpui::Hsla) {
    const SEGMENTS: usize = 48;
    let mut pb = PathBuilder::stroke(px(width));
    for i in 0..=SEGMENTS {
        let a = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        let pt: Point<Pixels> = point(px(cx + radius * a.cos()), px(cy + radius * a.sin()));
        if i == 0 {
            pb.move_to(pt);
        } else {
            pb.line_to(pt);
        }
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}
