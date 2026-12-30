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
    // Replaced tips can only make this bound wider than the current trail.
    stroke_bounds: Rect,
    // Conservative horizontal spans touched by the trail or GDI hint on each row.
    painted_rows: Vec<(i32, i32)>,
}

pub(super) struct Update {
    pub dirty: Rect,
    pub full: bool,
    pub paint_pill: bool,
    pub pill_off_trail: bool,
}

// Grow in larger steps for typical drags. Use finer steps for small hints
// and large desktop spans where a full upload touches many more pixels.
fn bucket_dim(v: i32, limit: i32) -> i32 {
    let step = if v <= 256 || v > 1536 { 256 } else { 512 };
    ((v + step - 1) / step * step).min(limit)
}

pub(super) fn bitmap_capacity(
    current: (i32, i32),
    required: (i32, i32),
    visible: bool,
) -> (i32, i32) {
    // Reuse up to 8 MiB between gestures. Larger strokes can still use the
    // full surface, but do not retain its unused area for the next drag.
    const MAX_CACHED_PIXELS: i32 = 2048 * 1024;
    let width = current.0.max(required.0);
    let height = current.1.max(required.1);
    if width * height <= MAX_CACHED_PIXELS {
        (width, height)
    } else if visible && width == current.0 && height == current.1 {
        current
    } else {
        required
    }
}

impl TrailRaster {
    pub fn reset(&mut self) {
        self.painted_rows.clear();
        self.hide();
    }

    pub fn hide(&mut self) {
        self.previous = None;
        self.points.clear();
    }

    // A large retained bitmap need not become a large layered window.
    // Resize only when the stroke or its label would leave the viewport.
    pub fn viewport(
        &self,
        layout: OverlayLayout,
        mon: &DisplayMetrics,
        start: Point2,
        tail: Point2,
    ) -> OverlayLayout {
        let (vl, vt, vr, vb) = mon.virtual_rect;
        let x = layout.origin_x;
        let y = layout.origin_y;
        let mut view = if let Some((prev, _)) = self.previous
            && prev.origin_x >= vl
            && prev.origin_y >= vt
            && prev.origin_x + prev.width <= vr
            && prev.origin_y + prev.height <= vb
            && prev.origin_x <= x
            && prev.origin_y <= y
            && prev.origin_x + prev.width >= x + layout.width
            && prev.origin_y + prev.height >= y + layout.height
        {
            prev
        } else {
            // When resizing, grow both axes with some headroom so a diagonal
            // doesn't require two full uploads just a few samples apart.
            let reserve = if self.previous.is_some() { 64 } else { 0 };
            let width =
                bucket_dim((layout.width + reserve).max(512), super::MAX_SURFACE_W).min(vr - vl);
            let height = bucket_dim(layout.height + reserve, super::MAX_SURFACE_H).min(vb - vt);
            // Leave space behind the starting point for the centered hint.
            let margin = if self.previous.is_none() && layout.pill_rect.is_none() {
                let extra = super::MIN_HINT_WIDTH * 0.5 - super::TRAIL_PADDING;
                (extra * mon.dpi_scale).round() as i32 + 8
            } else {
                0
            };
            let spare = width - layout.width;
            let left = match tail.x.cmp(&start.x) {
                std::cmp::Ordering::Less => x - spare + margin.min(spare / 2),
                std::cmp::Ordering::Equal => x - spare / 2,
                std::cmp::Ordering::Greater => x - margin.min(spare / 2),
            };
            let top = if tail.y < start.y {
                y + layout.height - height + margin.min((height - layout.height) / 2)
            } else {
                y
            };
            OverlayLayout {
                origin_x: left.clamp(vl, vr - width),
                origin_y: top.clamp(vt, vb - height),
                width,
                height,
                pill_rect: None,
            }
        };
        view.pill_rect = layout
            .pill_rect
            .map(|(px, py, w, h)| (px + x - view.origin_x, py + y - view.origin_y, w, h));
        view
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
        // Clear a fresh DIB once. The same DIB may serve many gestures.
        if self.painted_rows.is_empty() {
            self.painted_rows
                .resize(pixels.len() / stride as usize, (0, stride));
        }
        let mut canvas = Canvas {
            painted_rows: &mut self.painted_rows,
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
                let added = canvas.draw(&points[keep - 1..], bounds);
                self.stroke_bounds.include(added);
                dirty.include(added);
            }
            if let Some(old) = prev.pill_rect {
                let rect = Rect::from_pill(old).intersect(bounds);
                if !label_changed && layout.pill_rect == Some(old) && dirty.intersect(rect).empty()
                {
                    paint_pill = false;
                } else {
                    let underneath: &[Point2] = if self.stroke_bounds.intersect(rect).empty() {
                        &[]
                    } else {
                        points
                    };
                    canvas.restore(rect, underneath);
                    dirty.include(rect);
                }
            }
        } else {
            canvas.clear_painted_rows();
            self.stroke_bounds = if pen.argb >> 24 != 0 {
                canvas.draw(points, bounds)
            } else {
                Rect::default()
            };
            dirty = bounds;
        }
        let mut pill_off_trail = false;
        if paint_pill && let Some(pill) = layout.pill_rect {
            let rect = Rect::from_pill(pill).intersect(bounds);
            pill_off_trail = self.stroke_bounds.intersect(rect).empty();
            for y in rect.top..rect.bottom {
                canvas.mark(y, rect.left, rect.right);
            }
            dirty.include(rect);
        }
        self.previous = Some((layout, pen));
        self.points.truncate(keep);
        self.points.extend_from_slice(&points[keep..]);
        Update {
            dirty,
            full: keep == 0,
            paint_pill,
            pill_off_trail,
        }
    }
}

struct Canvas<'a> {
    painted_rows: &'a mut [(i32, i32)],
    pixels: &'a mut [u32],
    stride: i32,
    layout: OverlayLayout,
    pen: Pen,
}

impl Canvas<'_> {
    fn mark(&mut self, y: i32, left: i32, right: i32) {
        let span = &mut self.painted_rows[y as usize];
        span.0 = span.0.min(left);
        span.1 = span.1.max(right);
    }

    fn clear_painted_rows(&mut self) {
        let rows = self.pixels.chunks_exact_mut(self.stride as usize);
        for (row, span) in rows.zip(self.painted_rows.iter_mut()) {
            if span.0 < span.1 {
                row[span.0 as usize..span.1 as usize].fill(0);
                *span = (self.stride, 0);
            }
        }
    }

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
            self.mark(py, left, right);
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
