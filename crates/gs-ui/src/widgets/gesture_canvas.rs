//! GPU-accelerated GPUI vector gesture thumbnail & interactive drawing canvas.

use crate::theme::GsTheme;
use gpui::{
    AnyElement, Bounds, Hsla, PathBuilder, Pixels, Point, Window, canvas, div, hsla, point,
    prelude::*, px,
};
use gs_core::{Point2, PointPattern};

/// Renders a crisp scaled thumbnail preview of a multi-finger [`PointPattern`].
#[must_use]
pub fn render_gesture_thumbnail(
    pattern: &PointPattern,
    width: f32,
    height: f32,
    theme: GsTheme,
    show_numbers: bool,
) -> AnyElement {
    let strokes = pattern.points.clone();
    let showcase = height >= 100.;
    div()
        .flex_shrink_0()
        .w(px(width))
        .h(px(height))
        .rounded(px(8.0))
        .when(showcase, |el| el.bg(theme.bg))
        .relative()
        .overflow_hidden()
        .child(
            canvas(
                move |_bounds, _window, _cx| {},
                move |bounds, _, window, _cx| {
                    if showcase {
                        paint_grid(bounds, theme.stroke, 16., window);
                    }
                    paint_normalized_strokes(
                        bounds,
                        &strokes,
                        theme,
                        if width >= 96. { 3.0 } else { 2.0 },
                        window,
                    );
                },
            )
            .size_full(),
        )
        .when(
            show_numbers && width >= 96.0 && !pattern.points.is_empty(),
            |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(4.0))
                        .left(px(6.0))
                        .text_size(px(theme.meta_px()))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.muted)
                        .child(format!("{} 指", pattern.points.len())),
                )
            },
        )
        .into_any_element()
}

/// Paints multi-finger strokes scaled cleanly inside `bounds` with directional start dots.
pub fn paint_normalized_strokes(
    bounds: Bounds<Pixels>,
    strokes: &[Vec<Point2>],
    theme: GsTheme,
    line_width: f32,
    window: &mut Window,
) {
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for s in strokes {
        for p in s {
            min_x = min_x.min(p.x as f32);
            max_x = max_x.max(p.x as f32);
            min_y = min_y.min(p.y as f32);
            max_y = max_y.max(p.y as f32);
        }
    }
    if !min_x.is_finite() {
        return;
    }

    let pad = if f32::from(bounds.size.width) >= 96. {
        16.
    } else {
        8.
    };
    let avail_w = (f32::from(bounds.size.width) - pad * 2.0).max(8.0);
    let avail_h = (f32::from(bounds.size.height) - pad * 2.0).max(8.0);
    let src_w = (max_x - min_x).max(1.0);
    let src_h = (max_y - min_y).max(1.0);
    let scale = (avail_w / src_w).min(avail_h / src_h);
    let ox = f32::from(bounds.origin.x) + pad + (avail_w - src_w * scale) * 0.5;
    let oy = f32::from(bounds.origin.y) + pad + (avail_h - src_h * scale) * 0.5;

    let palette: [Hsla; 5] = [
        theme.stroke,
        theme.success.into(),
        theme.warning.into(),
        theme.danger.into(),
        theme.text.into(),
    ];

    for (idx, stroke) in strokes.iter().enumerate() {
        let color = palette[idx % palette.len()];
        let map_pt = |p: Point2| -> Point<Pixels> {
            point(
                px(ox + (p.x as f32 - min_x) * scale),
                px(oy + (p.y as f32 - min_y) * scale),
            )
        };
        if stroke.len() == 1 {
            let c = map_pt(stroke[0]);
            let r = px(line_width.max(3.0));
            window.paint_quad(gpui::fill(
                Bounds::new(point(c.x - r, c.y - r), gpui::size(r * 2.0, r * 2.0)),
                color,
            ));
            continue;
        }
        if stroke.len() >= 2 {
            let mut pb = PathBuilder::stroke(px(line_width));
            pb.move_to(map_pt(stroke[0]));
            for &pt in &stroke[1..] {
                pb.line_to(map_pt(pt));
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
            // Start marker dot
            let s = map_pt(stroke[0]);
            let r = px((line_width * 1.1).max(3.2));
            window.paint_quad(gpui::PaintQuad {
                corner_radii: r.into(),
                ..gpui::fill(
                    Bounds::new(point(s.x - r, s.y - r), gpui::size(r * 2., r * 2.)),
                    color,
                )
            });
            // End directional arrowhead so direction & U-turns remain visually unmistakable
            let end_p = map_pt(stroke[stroke.len() - 1]);
            if let Some(prev_raw) = stroke[..stroke.len() - 1]
                .iter()
                .rev()
                .find(|p| p.x != stroke[stroke.len() - 1].x || p.y != stroke[stroke.len() - 1].y)
            {
                let prev_p = map_pt(*prev_raw);
                let dx = f32::from(end_p.x) - f32::from(prev_p.x);
                let dy = f32::from(end_p.y) - f32::from(prev_p.y);
                let len = (dx * dx + dy * dy).sqrt();
                if len > 1.0 {
                    let ux = dx / len;
                    let uy = dy / len;
                    let arrow_len = (line_width * 2.5).max(5.5);
                    let spread = arrow_len * 0.58;
                    let base_x = f32::from(end_p.x) - ux * arrow_len;
                    let base_y = f32::from(end_p.y) - uy * arrow_len;
                    let wing_x = -uy * spread;
                    let wing_y = ux * spread;
                    let mut ab = PathBuilder::stroke(px((line_width * 0.85).max(1.8)));
                    ab.move_to(point(px(base_x + wing_x), px(base_y + wing_y)));
                    ab.line_to(end_p);
                    ab.line_to(point(px(base_x - wing_x), px(base_y - wing_y)));
                    if let Ok(arrow_path) = ab.build() {
                        window.paint_path(arrow_path, color);
                    }
                }
            }
        }
    }
}

/// Paints raw pixel-space strokes with a subtle tactical dot-grid backdrop.
pub fn paint_raw_strokes(
    bounds: Bounds<Pixels>,
    strokes: &[Vec<Point2>],
    active: &[Point2],
    primary: Hsla,
    line_width: f32,
    window: &mut Window,
) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);

    paint_grid(bounds, primary, 24., window);
    for stroke in strokes
        .iter()
        .map(Vec::as_slice)
        .chain(std::iter::once(active))
    {
        if stroke.len() < 2 {
            continue;
        }
        let mut pb = PathBuilder::stroke(px(line_width));
        pb.move_to(point(
            px(ox + stroke[0].x as f32),
            px(oy + stroke[0].y as f32),
        ));
        for &pt in &stroke[1..] {
            pb.line_to(point(px(ox + pt.x as f32), px(oy + pt.y as f32)));
        }
        if let Ok(path) = pb.build() {
            window.paint_path(path, primary);
        }
    }
}

fn paint_grid(bounds: Bounds<Pixels>, primary: Hsla, spacing: f32, window: &mut Window) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    let dot_col = hsla(primary.h, primary.s * 0.3, 0.55, 0.16);
    let mut gx = spacing * 0.5;
    while gx < bw - 8.0 {
        let mut gy = spacing * 0.5;
        while gy < bh - 8.0 {
            window.paint_quad(gpui::fill(
                Bounds::new(
                    point(px(ox + gx), px(oy + gy)),
                    gpui::size(px(2.0), px(2.0)),
                ),
                dot_col,
            ));
            gy += spacing;
        }
        gx += spacing;
    }
}
