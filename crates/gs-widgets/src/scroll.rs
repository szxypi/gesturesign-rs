//! Keep tab targets visible through nested scroll panes and provide draggable thumbs.

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, MouseButton, MouseMoveEvent, MouseUpEvent, PaintQuad,
    Pixels, ScrollHandle, Stateful, Window, canvas, div, fill, point, prelude::*, px, size,
};
use std::{cell::Cell, rc::Rc};

/// A focused control supplies its bounds. Each scrolling ancestor adjusts them in turn.
#[derive(Clone, Default, PartialEq, gpui::Action)]
#[action(no_json)]
struct RevealFocus(Cell<Option<Bounds<Pixels>>>);

pub fn reveal_focus(window: &mut Window, cx: &mut App) {
    window.dispatch_action(Box::<RevealFocus>::default(), cx);
}

pub fn focus_target(id: impl Into<ElementId>) -> Stateful<Div> {
    let bounds = Rc::new(Cell::new(None));
    let measured = bounds.clone();
    div()
        .id(id)
        .relative()
        .focusable()
        .tab_stop(true)
        .child(
            canvas(move |rect, _, _| measured.set(Some(rect)), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .on_action(move |request: &RevealFocus, _, cx| {
            if request.0.get().is_none() {
                request.0.set(bounds.get());
            }
            cx.propagate();
        })
}

#[derive(Clone, Default)]
pub struct ScrollArea {
    pub handle: ScrollHandle,
    grab: Rc<Cell<Option<f32>>>,
}

impl ScrollArea {
    pub fn reset(&self) {
        self.handle.set_offset(point(px(0.), px(0.)));
        self.grab.set(None);
    }

    pub fn pane(&self, id: &'static str) -> Stateful<Div> {
        let handle = self.handle.clone();
        div()
            .id(id)
            .min_h(px(0.))
            .min_w(px(0.))
            .overflow_y_scroll()
            .track_scroll(&self.handle)
            .on_action(move |request: &RevealFocus, window, cx| {
                if let Some(mut target) = request.0.get() {
                    let viewport = handle.bounds();
                    let top = viewport.top() + px(6.);
                    let bottom = viewport.bottom() - px(6.);
                    let dy = if target.top() < top {
                        top - target.top()
                    } else {
                        (bottom - target.bottom()).min(px(0.))
                    };
                    let offset = handle.offset();
                    let y = (offset.y + dy).clamp(-handle.max_offset().y, px(0.));
                    if y != offset.y {
                        target.origin.y += y - offset.y;
                        request.0.set(Some(target));
                        handle.set_offset(point(offset.x, y));
                        window.refresh();
                    }
                }
                cx.propagate();
            })
    }

    fn metrics(&self) -> Option<(f32, f32, f32)> {
        let max = f32::from(self.handle.max_offset().y);
        let height = f32::from(self.handle.bounds().size.height);
        let track = height - 12.;
        if max <= 2. || track <= 28. {
            return None;
        }
        let thumb = (track * height / (height + max)).max(28.);
        let travel = track - thumb;
        let offset = (-f32::from(self.handle.offset().y) / max).clamp(0., 1.) * travel;
        Some((thumb, travel, offset))
    }

    fn drag_to(&self, mouse_y: Pixels) {
        let Some((thumb, travel, offset)) = self.metrics() else {
            return;
        };
        let y = f32::from(mouse_y - self.handle.bounds().top()) - 6.;
        let grab = self.grab.get().unwrap_or_else(|| {
            let within = y - offset;
            if (0. ..=thumb).contains(&within) {
                within
            } else {
                thumb * 0.5
            }
        });
        self.grab.set(Some(grab));
        let ratio = ((y - grab) / travel).clamp(0., 1.);
        self.handle.set_offset(point(
            self.handle.offset().x,
            -self.handle.max_offset().y * ratio,
        ));
    }

    /// The bar occupies the outer edge of a relative wrapper, outside the content gutter.
    pub fn bar(&self, id: &'static str, muted: gpui::Rgba, accent: gpui::Rgba) -> AnyElement {
        let area = self.clone();
        let drag = self.clone();
        div()
            .id(id)
            .absolute()
            .top(px(6.))
            .bottom(px(6.))
            .right(px(1.))
            .w(px(12.))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                drag.drag_to(event.position.y);
                window.prevent_default();
                window.refresh();
                cx.stop_propagation();
            })
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds: Bounds<Pixels>, _, window, _| {
                        let Some((thumb, _, offset)) = area.metrics() else {
                            return;
                        };
                        let active = area.grab.get().is_some();
                        if active {
                            let drag = area.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, _| {
                                    if phase.capture() {
                                        if event.pressed_button == Some(MouseButton::Left) {
                                            drag.drag_to(event.position.y);
                                        } else {
                                            drag.grab.set(None);
                                        }
                                        window.refresh();
                                    }
                                },
                            );
                            let grab = area.grab.clone();
                            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
                                if phase.capture() {
                                    grab.set(None);
                                    window.refresh();
                                }
                            });
                        }
                        let tint = |alpha| gpui::Rgba { a: alpha, ..muted };
                        let x = bounds.left() + px(3.);
                        for (y, h, color) in [
                            (bounds.top(), bounds.size.height, tint(0.10)),
                            (
                                bounds.top() + px(offset),
                                px(thumb),
                                if active { accent } else { tint(0.68) },
                            ),
                        ] {
                            let rect = Bounds::new(point(x, y), size(px(6.), h));
                            window.paint_quad(PaintQuad {
                                corner_radii: px(3.).into(),
                                ..fill(rect, color)
                            });
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }
}
