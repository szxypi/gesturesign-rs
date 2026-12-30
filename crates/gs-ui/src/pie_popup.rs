//! Standalone quick actions window. The settings window can be minimized or closed.

use crate::WindowState;
use crate::shell::GestureSignShell;
use crate::theme::GsTheme;
use crate::widgets::pie_overlay::{PieHost, execute_pie_item, pie_size, render_pie_widget};
use crate::widgets::scroll::{ScrollArea, reveal_focus};
use gpui::{
    Bounds, Context, DisplayId, Entity, FocusHandle, KeyDownEvent, Pixels, Point, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, point, prelude::*,
    px, size,
};
use gs_core::{PieItem, PieItemKind, PieMenu, PieTheme};
use gs_win32::pie::{PieTarget, cursor_location};

struct PiePopup {
    shell: Entity<GestureSignShell>,
    target: PieTarget,
    focus: FocusHandle,
    menu: PieMenu,
    theme: PieTheme,
    radius: f32,
    ui_theme: GsTheme,
    hovered: Option<usize>,
    scroll: ScrollArea,
}

fn popup_bounds(work: Bounds<Pixels>, center: Point<Pixels>, side: Pixels) -> Bounds<Pixels> {
    let mut bounds = Bounds::centered_at(center, size(side, side));
    bounds.origin.x = bounds.origin.x.min(work.right() - side).max(work.left());
    bounds.origin.y = bounds.origin.y.min(work.bottom() - side).max(work.top());
    bounds
}

/// A hotkey toggles the popup. Tray and IPC requests only show it.
pub(crate) fn show(
    shell: &mut GestureSignShell,
    target: PieTarget,
    toggle: bool,
    cx: &mut Context<GestureSignShell>,
) {
    if let Some(handle) = cx.windows().iter().find_map(|w| w.downcast::<PiePopup>()) {
        let _ = handle.update(cx, |popup, window, _| {
            if toggle {
                popup.dismiss(window);
            } else {
                window.activate_window();
            }
        });
        return;
    }
    if cx.global::<WindowState>().opening_pie {
        return;
    }

    let store = &shell.state.radial_menus;
    let Some(menu) = store.menus.get(shell.state.selected_menu_idx).cloned() else {
        shell.state.status_banner = Some("未配置快捷轮盘".into());
        cx.notify();
        return;
    };
    let cursor = cursor_location();
    let display = cursor
        .and_then(|(id, _, _)| cx.find_display(DisplayId::new(id)))
        .or_else(|| cx.primary_display());
    let Some(display) = display else { return };
    let work = display.visible_bounds();
    let center = match cursor {
        Some((_, x, y)) if !menu.centered => point(px(x), px(y)),
        _ => work.center(),
    };
    let theme = store.theme;
    let max_radius = (f32::from(work.size.width.min(work.size.height)) - 132.0) / 2.0;
    let radius = store.radius.max(150.).min(max_radius.max(0.));
    let bounds = popup_bounds(work, center, px(pie_size(radius)));
    let ui_theme = shell.state.theme();
    let entity = cx.entity();
    cx.global_mut::<WindowState>().opening_pie = true;
    let opening = cx.open_window(
        WindowOptions {
            kind: WindowKind::PopUp,
            display_id: Some(display.id()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_background: WindowBackgroundAppearance::Transparent,
            titlebar: None,
            focus: true,
            is_resizable: false,
            is_minimizable: false,
            is_movable: false,
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx: &mut Context<PiePopup>| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                cx.observe_window_activation(window, |_, window, _| {
                    if !window.is_window_active() {
                        window.remove_window();
                    }
                })
                .detach();
                PiePopup {
                    shell: entity,
                    target,
                    focus,
                    menu,
                    theme,
                    radius,
                    ui_theme,
                    hovered: None,
                    scroll: ScrollArea::default(),
                }
            })
        },
    );
    cx.spawn(async move |shell, cx| {
        let result = opening.await;
        cx.update(|cx| {
            cx.global_mut::<WindowState>().opening_pie = false;
            match result {
                Ok(handle) => {
                    let _ = handle.update(cx, |_, window, _| window.activate_window());
                }
                Err(err) => {
                    let _ = shell.update(cx, |shell, cx| {
                        shell.state.status_banner = Some(format!("无法打开快捷轮盘：{err}"));
                        cx.notify();
                    });
                }
            }
        });
    })
    .detach();
}

impl PiePopup {
    fn dismiss(&self, window: &mut Window) {
        window.remove_window();
        // A click outside the popup already chose another window. Only explicit
        // cancellation should return focus to the application that opened the menu.
        if window.is_window_active() {
            let _ = self.target.restore();
        }
    }
}

impl PieHost for PiePopup {
    fn close(&mut self, window: &mut Window, _: &mut Context<Self>) {
        self.dismiss(window);
    }

    fn hover(&mut self, index: Option<usize>) {
        self.hovered = index;
    }

    fn select(&mut self, item: &PieItem, window: &mut Window, cx: &mut Context<Self>) {
        if item.kind == PieItemKind::Submenu && !item.children.is_empty() {
            self.menu.name.clone_from(&item.name);
            self.menu.items.clone_from(&item.children);
            self.hovered = None;
            self.scroll.reset();
            self.focus.focus(window, cx);
            return;
        }
        window.remove_window();
        let message = if matches!(item.kind, PieItemKind::Hotkey | PieItemKind::Macro)
            && !self.target.restore()
        {
            "无法恢复原窗口焦点，已取消发送按键".into()
        } else {
            execute_pie_item(item)
        };
        self.shell.update(cx, |shell, cx| {
            shell.state.status_banner = Some(message);
            cx.notify();
        });
    }
}

impl Render for PiePopup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("pie-popup")
            .size_full()
            .font_family("Microsoft YaHei UI")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|popup, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    popup.dismiss(window);
                } else if event.keystroke.key == "tab" {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev(cx)
                    } else {
                        window.focus_next(cx)
                    }
                    reveal_focus(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(|popup, _, window, _| popup.dismiss(window)))
            .child(render_pie_widget(
                "pie-popup-menu",
                &self.menu,
                (self.theme, self.ui_theme),
                self.radius,
                self.hovered,
                &self.scroll,
                cx,
            ))
    }
}

#[test]
fn pie_descriptions_distinguish_bare_schemes_from_urls() {
    use crate::widgets::pie_overlay::pie_item_description;

    let mut store = gs_core::RadialMenuStore::default();
    let item = store.menus[0]
        .items
        .iter_mut()
        .find(|it| it.kind == PieItemKind::Uri)
        .unwrap();
    for scheme in ["https://", " http:// "] {
        item.data = scheme.into();
        assert_eq!(pie_item_description(item, false), "打开默认浏览器");
        assert_eq!(pie_item_description(item, true), "打开默认浏览器");
        assert_eq!(item.data, scheme);
    }
    item.data = "https://example.org/path".into();
    assert_eq!(pie_item_description(item, false), item.data);
    assert!(pie_item_description(item, true).ends_with(&item.data));
    item.kind = PieItemKind::Macro;
    item.data = "https://".into();
    assert_eq!(pie_item_description(item, false), item.data);
}

#[test]
fn popup_stays_inside_secondary_monitor_work_area() {
    let work = Bounds::new(point(px(-1280.), px(-100.)), size(px(1280.), px(960.)));
    let side = px(pie_size(148.));
    assert_eq!(
        popup_bounds(work, work.center(), side).center(),
        work.center()
    );
    assert_eq!(popup_bounds(work, work.origin, side).origin, work.origin);
    let bottom_right = popup_bounds(work, point(px(0.), px(900.)), side);
    assert_eq!(bottom_right.right(), work.right());
    assert_eq!(bottom_right.bottom(), work.bottom());
}
