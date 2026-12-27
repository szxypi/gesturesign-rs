//! Native GPUI vector rendering and click-to-run overlay for GestureSign V2 Radial Pie Menu.

use crate::shell::GestureSignShell;
use crate::theme::GsTheme;
use crate::widgets::icons::{IconKind, render_icon};
use gpui::{
    AnyElement, Bounds, BoxShadow, Context, PathBuilder, Pixels, Point, Window, canvas, div, hsla,
    point, prelude::*, px,
};
use gs_core::{PieItem, PieItemKind, PieLayout, PieMenu, PieTheme};
use gs_plugins::{HotKeySettings, PlatformActuator, RunCommandSettings};

/// Renders an interactive radial pie menu preview / overlay widget with zero WebView2 overhead.
pub fn render_pie_widget(
    id_prefix: &'static str,
    menu: &PieMenu,
    pie_theme: PieTheme,
    radius: f32,
    hovered_idx: Option<usize>,
    ui_theme: GsTheme,
    cx: &mut Context<GestureSignShell>,
) -> AnyElement {
    let angles = PieLayout::arrange(&menu.items, None);
    let items = menu.items.clone();
    let eff_radius = radius.max(150.0);
    let size_px = eff_radius * 2.0 + 132.0;
    let center = size_px * 0.5;

    let (ring_bg, accent) = match pie_theme {
        PieTheme::FluentDark => (hsla(0.60, 0.22, 0.16, 0.94), hsla(0.54, 0.92, 0.58, 1.0)),
        PieTheme::FluentLight => (hsla(0.60, 0.14, 0.95, 0.95), hsla(0.57, 0.92, 0.42, 1.0)),
        PieTheme::NeonGlass => (hsla(0.75, 0.38, 0.12, 0.92), hsla(0.84, 0.95, 0.62, 1.0)),
        PieTheme::Minimalist => (hsla(0.0, 0.0, 0.12, 0.86), hsla(0.0, 0.0, 0.92, 1.0)),
    };

    let angles_for_paint = angles.clone();

    let mut container = div()
        .id(id_prefix)
        .w(px(size_px))
        .h(px(size_px))
        .relative()
        .rounded(px(size_px * 0.5))
        .bg(ui_theme.surface)
        .border_1()
        .border_color(ui_theme.border)
        .shadow(vec![BoxShadow {
            color: hsla(0.61, 0.35, 0.04, 0.35),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(24.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .on_click(cx.listener(|_, _, _, _| {}))
        .child(
            canvas(
                move |_bounds, _window, _cx| {},
                move |bounds: Bounds<Pixels>, _, window: &mut Window, _cx| {
                    let cx_p = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
                    let cy_p = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;

                    paint_ring(window, cx_p, cy_p, eff_radius, 2.0, ring_bg);
                    paint_ring(window, cx_p, cy_p, eff_radius * 0.35, 1.5, accent);

                    for (idx, &deg) in angles_for_paint.iter().enumerate() {
                        let rad = (deg - 90.0).to_radians() as f32;
                        let inner_r = eff_radius * 0.37;
                        let outer_r = eff_radius * 0.86;
                        let mut pb = PathBuilder::stroke(px(if hovered_idx == Some(idx) { 3.5 } else { 1.5 }));
                        pb.move_to(point(px(cx_p + inner_r * rad.cos()), px(cy_p + inner_r * rad.sin())));
                        pb.line_to(point(px(cx_p + outer_r * rad.cos()), px(cy_p + outer_r * rad.sin())));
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

    // Center hub badge (>= 14px)
    container = container.child(
        div()
            .absolute()
            .left(px(center - 50.0))
            .top(px(center - 22.0))
            .w(px(100.0))
            .h(px(44.0))
            .rounded(px(22.0))
            .bg(ui_theme.card)
            .border_1()
            .border_color(ui_theme.accent)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(ui_theme.meta_px()))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(ui_theme.text)
            .child(menu.name.clone()),
    );

    // Positioned interactive wedge pills (>= 14px text + crisp vector icon)
    for (idx, (item, deg)) in items.into_iter().zip(angles).enumerate() {
        let rad = (deg - 90.0).to_radians() as f32;
        let item_r = eff_radius * 0.72;
        let x = center + item_r * rad.cos() - 58.0;
        let y = center + item_r * rad.sin() - 20.0;
        let active = hovered_idx == Some(idx);
        let item_for_click = item.clone();
        let wedge_icon = match item.kind {
            PieItemKind::Hotkey => IconKind::Bolt,
            PieItemKind::Command => IconKind::Sliders,
            PieItemKind::Uri => IconKind::Info,
            PieItemKind::Submenu => IconKind::Radial,
            PieItemKind::Macro | PieItemKind::Redirect => IconKind::Spark,
        };

        container = container.child(
            div()
                .id((id_prefix, idx))
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(116.0))
                .h(px(40.0))
                .px(px(10.0))
                .rounded(px(20.0))
                .bg(if active { ui_theme.accent_soft } else { ui_theme.card })
                .border_1()
                .border_color(if active { ui_theme.accent } else { ui_theme.border })
                .cursor_pointer()
                .hover(|s| s.border_color(ui_theme.accent))
                .on_hover(cx.listener(move |this, &is_hov, _, cx| {
                    this.state.hovered_pie_wedge = if is_hov { Some(idx) } else { None };
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let msg = execute_pie_item(&item_for_click);
                    this.state.status_banner = Some(msg);
                    this.state.show_pie_overlay = false;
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
                .child(item.name),
        );
    }

    container.into_any_element()
}

fn execute_pie_item(item: &PieItem) -> String {
    let actuator = gs_win32::Win32Actuator;
    let res = match item.kind {
        PieItemKind::Hotkey => {
            let hk = HotKeySettings::parse_shortcut(&item.data);
            actuator.send_hotkey(&hk)
        }
        PieItemKind::Command => actuator.run_script(&RunCommandSettings {
            command: item.data.clone(),
            ..RunCommandSettings::default()
        }),
        PieItemKind::Uri => actuator.launch_path(&item.data, ""),
        PieItemKind::Macro => actuator.send_text(&item.data),
        PieItemKind::Submenu | PieItemKind::Redirect => Ok(()),
    };
    match res {
        Ok(()) => format!("已执行轮盘动作「{}」（{}）", item.name, item.data),
        Err(err) => format!("轮盘动作「{}」执行失败：{err}", item.name),
    }
}

fn paint_ring(
    window: &mut Window,
    cx: f32,
    cy: f32,
    radius: f32,
    width: f32,
    color: gpui::Hsla,
) {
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
