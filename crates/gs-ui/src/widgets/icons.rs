//! Crisp uniform-stroke GPU vector icons rendered natively with GPUI `PathBuilder`.

use gpui::{AnyElement, Bounds, Hsla, PathBuilder, Pixels, Window, canvas, div, point, prelude::*, px};

/// Unified icon vocabulary replacing OS-dependent Unicode emojis across `gs-ui`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    /// Lightning bolt (Actions).
    Bolt,
    /// Circle slash (Ignored apps).
    Ban,
    /// Drawn gesture ribbon (Gestures).
    Gesture,
    /// Stacked library cards (Library).
    Library,
    /// Concentric radial ring (Quick Actions / Pie Menu).
    Radial,
    /// Touch tap concentric dot (TipTap & Edges).
    Touch,
    /// Neural nodes (Intent Learning).
    Spark,
    /// Sliders (Options).
    Sliders,
    /// Info circle (About).
    Info,
    /// Magnifying glass (Global Search).
    Search,
}

/// Renders a pixel-aligned vector icon at `size_px` using `color` and unified stroke width.
#[must_use]
pub fn render_icon(kind: IconKind, size_px: f32, color: impl Into<Hsla>) -> AnyElement {
    let col: Hsla = color.into();
    div()
        .w(px(size_px))
        .h(px(size_px))
        .flex_shrink_0()
        .child(
            canvas(
                move |_b, _w, _cx| {},
                move |bounds: Bounds<Pixels>, _, window: &mut Window, _cx| {
                    paint_icon(kind, bounds, col, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn paint_icon(kind: IconKind, b: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let ox = f32::from(b.origin.x);
    let oy = f32::from(b.origin.y);
    let w = f32::from(b.size.width).max(12.0);
    let h = f32::from(b.size.height).max(12.0);
    let pt = |nx: f32, ny: f32| point(px(ox + nx * w), px(oy + ny * h));
    let stroke = (w * 0.1).clamp(1.4, 2.2);

    let emit = |window: &mut Window, pts: &[(f32, f32)], closed: bool| {
        if pts.is_empty() {
            return;
        }
        let mut pb = PathBuilder::stroke(px(stroke));
        pb.move_to(pt(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            pb.line_to(pt(x, y));
        }
        if closed {
            pb.line_to(pt(pts[0].0, pts[0].1));
        }
        if let Ok(path) = pb.build() {
            window.paint_path(path, color);
        }
    };

    match kind {
        IconKind::Bolt => {
            emit(window, &[(0.58, 0.12), (0.24, 0.54), (0.52, 0.54), (0.42, 0.88), (0.76, 0.44), (0.50, 0.44)], true);
        }
        IconKind::Ban => {
            paint_circle(window, ox + w * 0.5, oy + h * 0.5, w * 0.36, stroke, color);
            emit(window, &[(0.26, 0.26), (0.74, 0.74)], false);
        }
        IconKind::Gesture => {
            emit(window, &[(0.18, 0.72), (0.36, 0.24), (0.64, 0.62), (0.84, 0.28)], false);
            paint_circle(window, ox + w * 0.84, oy + h * 0.28, w * 0.08, stroke, color);
        }
        IconKind::Library => {
            emit(window, &[(0.18, 0.22), (0.82, 0.22), (0.82, 0.78), (0.18, 0.78)], true);
            emit(window, &[(0.34, 0.44), (0.66, 0.44)], false);
            emit(window, &[(0.34, 0.60), (0.58, 0.60)], false);
        }
        IconKind::Radial => {
            paint_circle(window, ox + w * 0.5, oy + h * 0.5, w * 0.37, stroke, color);
            paint_circle(window, ox + w * 0.5, oy + h * 0.5, w * 0.12, stroke, color);
            emit(window, &[(0.50, 0.13), (0.50, 0.36)], false);
            emit(window, &[(0.82, 0.68), (0.61, 0.56)], false);
        }
        IconKind::Touch => {
            paint_circle(window, ox + w * 0.5, oy + h * 0.40, w * 0.22, stroke, color);
            emit(window, &[(0.50, 0.38), (0.50, 0.86)], false);
            emit(window, &[(0.28, 0.62), (0.50, 0.86), (0.72, 0.62)], false);
        }
        IconKind::Spark => {
            emit(window, &[(0.50, 0.12), (0.59, 0.41), (0.88, 0.50), (0.59, 0.59), (0.50, 0.88), (0.41, 0.59), (0.12, 0.50), (0.41, 0.41)], true);
        }
        IconKind::Sliders => {
            emit(window, &[(0.16, 0.32), (0.84, 0.32)], false);
            emit(window, &[(0.16, 0.68), (0.84, 0.68)], false);
            paint_circle(window, ox + w * 0.36, oy + h * 0.32, w * 0.09, stroke, color);
            paint_circle(window, ox + w * 0.64, oy + h * 0.68, w * 0.09, stroke, color);
        }
        IconKind::Info => {
            paint_circle(window, ox + w * 0.5, oy + h * 0.5, w * 0.37, stroke, color);
            emit(window, &[(0.50, 0.46), (0.50, 0.72)], false);
            emit(window, &[(0.50, 0.29), (0.50, 0.33)], false);
        }
        IconKind::Search => {
            paint_circle(window, ox + w * 0.44, oy + h * 0.44, w * 0.26, stroke, color);
            emit(window, &[(0.64, 0.64), (0.84, 0.84)], false);
        }
    }
}

fn paint_circle(window: &mut Window, cx: f32, cy: f32, r: f32, stroke: f32, color: Hsla) {
    const N: usize = 20;
    let mut pb = PathBuilder::stroke(px(stroke));
    for i in 0..=N {
        let a = (i as f32 / N as f32) * std::f32::consts::TAU;
        let p = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
        if i == 0 {
            pb.move_to(p);
        } else {
            pb.line_to(p);
        }
    }
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
}
