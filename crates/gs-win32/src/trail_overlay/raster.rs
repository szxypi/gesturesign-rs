//! Retained mouse trail pixels. All rectangles are half-open and local to the DIB.

use super::{DisplayMetrics, OverlayLayout, Point2};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    fn from_pill((x, y, w, h): (i32, i32, i32, i32)) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }

    pub fn empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    fn intersect(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    fn include(&mut self, other: Self) {
        if other.empty() {
            return;
        }
        if self.empty() {
            *self = other;
        } else {
            self.left = self.left.min(other.left);
            self.top = self.top.min(other.top);
            self.right = self.right.max(other.right);
            self.bottom = self.bottom.max(other.bottom);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Pen {
    pub argb: u32,
    pub radius: f32,
}

#[derive(Default)]
pub(super) struct TrailRaster {
    previous: Option<(OverlayLayout, Pen)>,
    points: Vec<Point2>,
}

pub(super) struct Update {
    pub dirty: Rect,
    pub full: bool,
    pub paint_pill: bool,
}

impl TrailRaster {
    pub fn reset(&mut self) {
        self.previous = None;
        self.points.clear();
    }

    // Keep the window fixed within each allocation bucket. Leave the extra space
    // on the side the pointer is moving towards, including left/up drags.
    pub fn viewport(
        &self,
        mut layout: OverlayLayout,
        mon: &DisplayMetrics,
        tail: Point2,
        stride: i32,
        rows: i32,
    ) -> OverlayLayout {
        let (vl, vt, vr, vb) = mon.virtual_rect;
        let width = stride.min(vr - vl);
        let height = rows.min(vb - vt);
        let x = layout.origin_x;
        let y = layout.origin_y;
        let (ox, oy) = if let Some((prev, _)) = self.previous
            && prev.width == width
            && prev.height == height
            && prev.origin_x >= vl
            && prev.origin_y >= vt
            && prev.origin_x + width <= vr
            && prev.origin_y + height <= vb
            && prev.origin_x <= x
            && prev.origin_y <= y
            && prev.origin_x + width >= x + layout.width
            && prev.origin_y + height >= y + layout.height
        {
            (prev.origin_x, prev.origin_y)
        } else {
            let left = if tail.x < x + layout.width / 2 {
                x + layout.width - width
            } else {
                x
            };
            let top = if tail.y < y + layout.height / 2 {
                y + layout.height - height
            } else {
                y
            };
            (left.clamp(vl, vr - width), top.clamp(vt, vb - height))
        };
        if let Some((px, py, _, _)) = &mut layout.pill_rect {
            *px += x - ox;
            *py += y - oy;
        }
        layout.origin_x = ox;
        layout.origin_y = oy;
        layout.width = width;
        layout.height = height;
        layout
    }

    pub fn paint(
        &mut self,
        pixels: &mut [u32],
        stride: i32,
        layout: OverlayLayout,
        points: &[Point2],
        pen: Pen,
        label_changed: bool,
    ) -> Update {
        let bounds = Rect {
            right: layout.width,
            bottom: layout.height,
            ..Rect::default()
        };
        let mut canvas = Canvas {
            pixels,
            stride,
            layout,
            pen,
        };
        let mut dirty = Rect::default();
        let mut paint_pill = layout.pill_rect.is_some();
        let mut keep = 0;
        if let Some((prev, old_pen)) = self.previous
            && pen == old_pen
            && prev.origin_x == layout.origin_x
            && prev.origin_y == layout.origin_y
            && prev.width == layout.width
            && prev.height == layout.height
            && self.points.len() >= 2
            && points.starts_with(&self.points[..self.points.len() - 1])
        {
            // A live preview can replace its last, not-yet-sampled point.
            keep = self.points.len() - 1;
            if points.get(keep) == self.points.last() {
                keep += 1;
            } else if pen.argb >> 24 != 0 {
                let tip = canvas
                    .segment_bounds(self.points[keep - 1], self.points[keep])
                    .intersect(bounds);
                canvas.restore(tip, &points[..keep]);
                dirty.include(tip);
            }
            if pen.argb >> 24 != 0 {
                dirty.include(canvas.draw(&points[keep - 1..], bounds));
            }
            if let Some(old) = prev.pill_rect {
                let rect = Rect::from_pill(old).intersect(bounds);
                if !label_changed && layout.pill_rect == Some(old) && dirty.intersect(rect).empty()
                {
                    paint_pill = false;
                } else {
                    canvas.restore(rect, points);
                    dirty.include(rect);
                }
            }
        } else {
            canvas.restore(bounds, points);
            dirty = bounds;
        }
        if paint_pill && let Some(pill) = layout.pill_rect {
            dirty.include(Rect::from_pill(pill).intersect(bounds));
        }
        self.previous = Some((layout, pen));
        self.points.truncate(keep);
        self.points.extend_from_slice(&points[keep..]);
        Update {
            dirty,
            full: keep == 0,
            paint_pill,
        }
    }
}

struct Canvas<'a> {
    pixels: &'a mut [u32],
    stride: i32,
    layout: OverlayLayout,
    pen: Pen,
}

impl Canvas<'_> {
    fn segment_bounds(&self, a: Point2, b: Point2) -> Rect {
        let pad = self.pen.radius.ceil() as i32 + 2;
        Rect {
            left: a.x.min(b.x) - self.layout.origin_x - pad,
            top: a.y.min(b.y) - self.layout.origin_y - pad,
            right: a.x.max(b.x) - self.layout.origin_x + pad + 1,
            bottom: a.y.max(b.y) - self.layout.origin_y + pad + 1,
        }
    }

    fn restore(&mut self, clip: Rect, points: &[Point2]) {
        if clip.empty() {
            return;
        }
        for y in clip.top..clip.bottom {
            let start = y * self.stride;
            self.pixels[(start + clip.left) as usize..(start + clip.right) as usize].fill(0);
        }
        if self.pen.argb >> 24 != 0 {
            self.draw(points, clip);
        }
    }

    fn draw(&mut self, points: &[Point2], clip: Rect) -> Rect {
        let mut dirty = Rect::default();
        for pair in points.windows(2) {
            let area = self.segment_bounds(pair[0], pair[1]).intersect(clip);
            if !area.empty() {
                self.draw_segment(pair[0], pair[1], area);
                dirty.include(area);
            }
        }
        dirty
    }

    fn draw_segment(&mut self, start: Point2, end: Point2, area: Rect) {
        let x0 = (start.x - self.layout.origin_x) as f32;
        let y0 = (start.y - self.layout.origin_y) as f32;
        let x1 = (end.x - self.layout.origin_x) as f32;
        let y1 = (end.y - self.layout.origin_y) as f32;
        let radius = self.pen.radius;
        let [alpha, r, g, b] = self.pen.argb.to_be_bytes().map(f32::from);
        let alpha = alpha / 255.0;
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len_sq = vx * vx + vy * vy;
        let outer = radius + 0.85;
        let outer_sq = outer * outer;
        // Inside the antialiased edge the coverage is constant.
        let inner_sq = (radius - 0.25) * (radius - 0.25);
        let color =
            |cov: f32| u32::from_be_bytes([255.0, r, g, b].map(|v| (v * cov).round() as u8));
        let solid = color(alpha);

        // A covered pixel is at most 'outer' away in each axis. Project this
        // square onto the scanline to avoid scanning a diagonal's entire box.
        let slope = if vy != 0.0 { vx / vy } else { 0.0 };
        let reach = outer * (1.0 + slope.abs()) + 1.0;
        for py in area.top..area.bottom {
            let row_off = (py * self.stride) as usize;
            let wy = (py as f32) + 0.5 - y0;
            let (left, right) = if vy != 0.0 && reach * 2.0 < (area.right - area.left) as f32 {
                let center = x0 + wy * slope;
                (
                    area.left.max((center - reach).floor() as i32),
                    area.right.min((center + reach).ceil() as i32),
                )
            } else {
                (area.left, area.right)
            };
            for px in left..right {
                let wx = (px as f32) + 0.5 - x0;
                let t = if len_sq > 1e-4 {
                    ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = wx - t * vx;
                let dy = wy - t * vy;
                let dist_sq = dx * dx + dy * dy;
                if dist_sq >= outer_sq {
                    continue;
                }
                let idx = row_off + px as usize;
                let da = (self.pixels[idx] >> 24) as f32 / 255.0;
                if dist_sq <= inner_sq {
                    if alpha > 0.01 && alpha > da {
                        self.pixels[idx] = solid;
                    }
                } else {
                    let cov = (radius + 0.8 - dist_sq.sqrt()).clamp(0.0, 1.0) * alpha;
                    if cov > 0.01 && cov > da {
                        self.pixels[idx] = color(cov);
                    }
                }
            }
        }
    }
}
