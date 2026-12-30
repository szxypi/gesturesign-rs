//! Multi-stage matching, reusable scratch buffers, shape extent comparison, and retrace checks.

use crate::gesture::{Gesture, GestureMatch, PROBABILITY_THRESHOLD, PointPattern};
use crate::point_pattern::{Point2, score_angular_slices, score_angular_slices_budget};
use crate::template_bank::MatchWorkspace;
use std::cell::RefCell;
use std::collections::HashSet;

#[derive(Debug, Clone, Default)]
pub(crate) struct MatchScratch {
    strokes: Vec<MatchWorkspace>,
    order: Vec<usize>,
}

// A preview borrows the manager immutably and never invokes a caller-provided filter.
// Keep its temporary buffers separate from captures and from other threads.
thread_local! {
    static PREVIEW: RefCell<MatchScratch> = RefCell::new(MatchScratch::default());
}

pub(crate) fn sort_strokes(strokes: &[Vec<Point2>], indices: &mut [usize]) {
    for (i, index) in indices.iter_mut().enumerate() {
        *index = i;
    }
    // Keep the input order on ties and put missing start points last.
    indices.sort_by_key(|&i| {
        strokes[i]
            .first()
            .map_or((true, 0, 0), |p| (false, p.x, p.y))
    });
}

impl MatchScratch {
    pub(crate) fn prepare(&mut self, captured: &[Vec<Point2>]) {
        self.order.clear();
        while self.strokes.len() < captured.len() {
            self.strokes.push(MatchWorkspace::default());
        }
        for (ws, points) in self.strokes.iter_mut().zip(captured) {
            ws.prepare_margins(points);
        }
    }

    pub(crate) fn score(
        &mut self,
        captured: &[Vec<Point2>],
        pattern: &PointPattern,
        order_by_location: bool,
        mode: MatchMode,
    ) -> Option<f64> {
        let ordered = captured.len() > 1 && (order_by_location || pattern.order_by_start_position);
        if ordered && self.order.is_empty() {
            self.order.resize(captured.len(), 0);
            sort_strokes(captured, &mut self.order);
        }
        let template = pattern.cached_data();
        let threshold = match mode {
            MatchMode::Capture => PROBABILITY_THRESHOLD,
            MatchMode::Preview(threshold) => threshold,
            MatchMode::Evidence => f64::NEG_INFINITY,
        };
        let mut sum = 0.0;
        for i in 0..captured.len() {
            let (c, t) = if ordered {
                (self.order[i], template.order[i])
            } else {
                (i, i)
            };
            let c_len = captured[c].len();
            let t_len = pattern.points[t].len();
            let prob = if t_len == 1 || c_len <= 1 {
                if c_len == t_len { 100.0 } else { 0.0 }
            } else {
                let angles = self.strokes[c].margins();
                let reference = &template.margins[t];
                match mode {
                    MatchMode::Capture => {
                        const SCALE: f64 = 31.830_988_618_379_067;
                        const BUDGET: f64 = (100.0 - PROBABILITY_THRESHOLD) * (100.0 / SCALE);
                        score_angular_slices_budget(reference, angles, 100, BUDGET)?
                    }
                    MatchMode::Preview(_) | MatchMode::Evidence => {
                        score_angular_slices(reference, angles, 100)
                    }
                }
            };
            if prob <= threshold {
                return None;
            }
            sum += prob;
        }
        Some(sum)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum MatchMode {
    Capture,
    Preview(f64),
    Evidence,
}

pub(crate) fn match_at_level(
    captured: &[Vec<Point2>],
    source: &[Gesture],
    filter: impl Fn(&str) -> bool,
    level: usize,
    mode: MatchMode,
    order_by_location: bool,
    scratch: &mut MatchScratch,
) -> GestureMatch {
    if captured.is_empty() {
        return GestureMatch {
            gesture_name: None,
            pending_stage_candidates: Vec::new(),
            total_score: 0.0,
        };
    }
    let mut ready = false;
    let mut pending = Vec::new();
    let mut best_name = None;
    let mut best_sum = f64::NEG_INFINITY;

    for gesture in source {
        let Some(pat) = gesture.point_patterns.get(level) else {
            continue;
        };
        let intermediate = gesture.point_patterns.len() > level + 1;
        if pat.points.len() != captured.len()
            || (intermediate && matches!(mode, MatchMode::Preview(_)))
            || !filter(&gesture.name)
        {
            continue;
        }
        if !ready {
            scratch.prepare(captured);
            ready = true;
        }
        let Some(sum) = scratch.score(captured, pat, order_by_location, mode) else {
            continue;
        };
        if intermediate {
            pending.push(gesture.clone());
        } else if sum > best_sum {
            best_sum = sum;
            best_name = Some(&gesture.name);
        }
    }
    GestureMatch {
        gesture_name: best_name.cloned(),
        pending_stage_candidates: pending,
        total_score: if best_sum.is_finite() { best_sum } else { 0.0 },
    }
}

pub(crate) fn preview_at_level(
    captured: &[Vec<Point2>],
    source: &[Gesture],
    preferred: &HashSet<String>,
    level: usize,
    threshold: f64,
    order_by_location: bool,
) -> Option<String> {
    let name = PREVIEW.with_borrow_mut(|scratch| {
        match_at_level(
            captured,
            source,
            |name| preferred.contains(name),
            level,
            MatchMode::Preview(threshold),
            order_by_location,
            scratch,
        )
        .gesture_name
    })?;
    let matched = source
        .iter()
        .find(|g| g.name.eq_ignore_ascii_case(&name) && preferred.contains(&g.name))?;
    let pattern = matched.point_patterns.get(level)?;
    check_stroke_pairs(
        captured,
        &pattern.points,
        order_by_location || pattern.order_by_start_position,
        has_comparable_shape_extents,
    )
    .then_some(name)
}

/// Compare by reference, also for ordered multi-finger strokes.
pub(crate) fn check_stroke_pairs(
    captured: &[Vec<Point2>],
    template: &[Vec<Point2>],
    ordered: bool,
    check: impl Fn(&[Point2], &[Point2]) -> bool,
) -> bool {
    if captured.len() != template.len() {
        return false;
    }
    if !ordered || captured.len() < 2 {
        return captured.iter().zip(template).all(|(c, t)| check(c, t));
    }
    let count = captured.len();
    let mut small = [0; 16];
    let mut large;
    let indices = if count <= 8 {
        &mut small[..2 * count]
    } else {
        large = vec![0; 2 * count];
        &mut large[..]
    };
    let (c_order, t_order) = indices.split_at_mut(count);
    sort_strokes(captured, c_order);
    sort_strokes(template, t_order);
    (0..count).all(|i| check(&captured[c_order[i]], &template[t_order[i]]))
}

fn has_comparable_shape_extents(c: &[Point2], t: &[Point2]) -> bool {
    let cb = axis_balance(c);
    let tb = axis_balance(t);
    let larger = cb.max(tb);
    if larger >= 0.18 && cb.min(tb) / larger < 0.45 {
        return false;
    }
    !has_missing_retrace(axis_retrace(c, true), axis_retrace(t, true))
        && !has_missing_retrace(axis_retrace(c, false), axis_retrace(t, false))
}

fn axis_balance(points: &[Point2]) -> f64 {
    if points.len() < 2 {
        return 0.0;
    }
    let (mut min_x, mut max_x) = (i32::MAX, i32::MIN);
    let (mut min_y, mut max_y) = (i32::MAX, i32::MIN);
    for p in points {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let w = (max_x - min_x) as f64;
    let h = (max_y - min_y) as f64;
    let major = w.max(h);
    if major <= 0.0 { 0.0 } else { w.min(h) / major }
}

fn has_missing_retrace(captured: f64, template: f64) -> bool {
    template >= 0.22 && captured < (template * 0.4).max(0.08)
}

pub(crate) fn has_lost_retrace(captured: f64, template: f64) -> bool {
    template >= 0.22 && captured < (template * 0.12).max(0.025)
}

pub(crate) fn axis_retrace(points: &[Point2], horizontal: bool) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for p in points {
        let v = if horizontal { p.x } else { p.y };
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let extent = (hi - lo) as f64;
    if extent <= 0.0 {
        return 0.0;
    }
    let jitter = (extent * 0.015).max(2.0);
    let mut pos = 0.0_f64;
    let mut neg = 0.0_f64;
    for w in points.windows(2) {
        let delta = if horizontal {
            f64::from(w[1].x - w[0].x)
        } else {
            f64::from(w[1].y - w[0].y)
        };
        if delta.abs() < jitter {
            continue;
        }
        if delta > 0.0 {
            pos += delta;
        } else {
            neg -= delta;
        }
    }
    let larger = pos.max(neg);
    if larger <= 0.0 { 0.0 } else { pos.min(neg) / larger }
}
