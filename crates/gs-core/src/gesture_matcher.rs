//! Multi-stage matching, reusable scratch buffers, shape extent comparison, and retrace checks.

use crate::gesture::{Gesture, GestureMatch, for_comparison};
use crate::point_pattern::{Point2, score_angular_slices, score_angular_slices_budget};
use crate::template_bank::MatchWorkspace;

/// Reusable per-manager capture scratch buffers eliminating hot-loop allocations.
#[derive(Debug, Clone)]
pub(crate) struct MatchScratch {
    pub ws: MatchWorkspace,
    pub raw_margins: Vec<Vec<f64>>,
    pub raw_lens: Vec<usize>,
    pub ord_margins: Vec<Vec<f64>>,
    pub ord_lens: Vec<usize>,
}

impl Default for MatchScratch {
    fn default() -> Self {
        Self {
            ws: MatchWorkspace::new(100),
            raw_margins: Vec::with_capacity(4),
            raw_lens: Vec::with_capacity(4),
            ord_margins: Vec::with_capacity(4),
            ord_lens: Vec::with_capacity(4),
        }
    }
}

fn fill_capture_buffers(
    strokes: &[Vec<Point2>],
    ws: &mut MatchWorkspace,
    margins_out: &mut Vec<Vec<f64>>,
    lens_out: &mut Vec<usize>,
) {
    while margins_out.len() < strokes.len() {
        margins_out.push(Vec::with_capacity(99));
    }
    lens_out.clear();
    for (idx, stroke) in strokes.iter().enumerate() {
        lens_out.push(stroke.len());
        let src = ws.prepare_margins(stroke);
        let dst = &mut margins_out[idx];
        dst.clear();
        dst.extend_from_slice(src);
    }
}

pub(crate) fn match_at_level_scratch(
    captured: &[Vec<Point2>],
    source: &[Gesture],
    filter: impl Fn(&str) -> bool,
    level: usize,
    threshold: f64,
    order_by_location: bool,
    scratch: &mut MatchScratch,
) -> GestureMatch {
    const SCALE: f64 = 31.830_988_618_379_067;
    if captured.is_empty() || source.is_empty() {
        return GestureMatch {
            gesture_name: None,
            pending_stage_candidates: Vec::new(),
            total_score: 0.0,
        };
    }

    fill_capture_buffers(
        captured,
        &mut scratch.ws,
        &mut scratch.raw_margins,
        &mut scratch.raw_lens,
    );
    let mut ord_ready = false;
    let max_delta_budget = (100.0 - threshold).max(0.0) * (100.0 / SCALE);

    let mut pending = Vec::new();
    let mut best_name: Option<String> = None;
    let mut best_sum = f64::NEG_INFINITY;

    for gesture in source {
        if !filter(&gesture.name) {
            continue;
        }
        let Some(pat) = gesture.point_patterns.get(level) else {
            continue;
        };
        if pat.points.len() != captured.len() {
            continue;
        }
        let tpl_cached = pat.cached_data(order_by_location);
        let use_ordered = order_by_location || pat.order_by_start_position;

        if use_ordered && !ord_ready {
            // Reorder indices on stack without cloning point Vecs unless needed
            let ordered = for_comparison(captured, true);
            fill_capture_buffers(
                &ordered,
                &mut scratch.ws,
                &mut scratch.ord_margins,
                &mut scratch.ord_lens,
            );
            ord_ready = true;
        }

        let (cap_margins, cap_lens): (&[Vec<f64>], &[usize]) = if use_ordered {
            (&scratch.ord_margins, &scratch.ord_lens)
        } else {
            (&scratch.raw_margins, &scratch.raw_lens)
        };

        let mut all_pass = true;
        let mut sum = 0.0;
        for (i, t_margins) in tpl_cached.margins.iter().enumerate() {
            let c_len = cap_lens[i];
            let t_len = tpl_cached.lens[i];
            let prob = if t_len == 1 || c_len <= 1 {
                if c_len == t_len { 100.0 } else { 0.0 }
            } else {
                let Some(p) =
                    score_angular_slices_budget(t_margins, &cap_margins[i], 100, max_delta_budget)
                else {
                    all_pass = false;
                    break;
                };
                p
            };
            if prob <= threshold {
                all_pass = false;
                break;
            }
            sum += prob;
        }
        if !all_pass {
            continue;
        }
        if gesture.point_patterns.len() > level + 1 {
            pending.push(gesture.clone());
        } else if sum > best_sum {
            best_sum = sum;
            best_name = Some(gesture.name.clone());
        }
    }

    GestureMatch {
        gesture_name: best_name,
        pending_stage_candidates: pending,
        total_score: if best_sum.is_finite() { best_sum } else { 0.0 },
    }
}

pub(crate) fn match_at_level(
    captured: &[Vec<Point2>],
    source: &[&Gesture],
    level: usize,
    threshold: f64,
    order_by_location: bool,
) -> GestureMatch {
    if captured.is_empty() || source.is_empty() {
        return GestureMatch {
            gesture_name: None,
            pending_stage_candidates: Vec::new(),
            total_score: 0.0,
        };
    }
    let mut scratch = MatchScratch::default();
    fill_capture_buffers(
        captured,
        &mut scratch.ws,
        &mut scratch.raw_margins,
        &mut scratch.raw_lens,
    );
    let mut ord_ready = false;
    let mut pending = Vec::new();
    let mut best_name: Option<String> = None;
    let mut best_sum = f64::NEG_INFINITY;

    for &gesture in source {
        let Some(pat) = gesture.point_patterns.get(level) else {
            continue;
        };
        if pat.points.len() != captured.len() {
            continue;
        }
        let tpl_cached = pat.cached_data(order_by_location);
        let use_ordered = order_by_location || pat.order_by_start_position;
        if use_ordered && !ord_ready {
            let ordered = for_comparison(captured, true);
            fill_capture_buffers(
                &ordered,
                &mut scratch.ws,
                &mut scratch.ord_margins,
                &mut scratch.ord_lens,
            );
            ord_ready = true;
        }
        let (cap_margins, cap_lens): (&[Vec<f64>], &[usize]) = if use_ordered {
            (&scratch.ord_margins, &scratch.ord_lens)
        } else {
            (&scratch.raw_margins, &scratch.raw_lens)
        };
        let mut all_pass = true;
        let mut sum = 0.0;
        for (i, t_margins) in tpl_cached.margins.iter().enumerate() {
            let c_len = cap_lens[i];
            let t_len = tpl_cached.lens[i];
            let prob = if t_len == 1 || c_len <= 1 {
                if c_len == t_len { 100.0 } else { 0.0 }
            } else {
                score_angular_slices(t_margins, &cap_margins[i], 100)
            };
            if prob <= threshold {
                all_pass = false;
                break;
            }
            sum += prob;
        }
        if !all_pass {
            continue;
        }
        if gesture.point_patterns.len() > level + 1 {
            pending.push(gesture.clone());
        } else if sum > best_sum {
            best_sum = sum;
            best_name = Some(gesture.name.clone());
        }
    }
    GestureMatch {
        gesture_name: best_name,
        pending_stage_candidates: pending,
        total_score: if best_sum.is_finite() { best_sum } else { 0.0 },
    }
}

pub(crate) fn has_comparable_shape_extents(
    captured: &[Vec<Point2>],
    template: &[Vec<Point2>],
) -> bool {
    if captured.len() != template.len() {
        return false;
    }
    for (c, t) in captured.iter().zip(template.iter()) {
        let cb = axis_balance(c);
        let tb = axis_balance(t);
        let larger = cb.max(tb);
        if larger >= 0.18 && cb.min(tb) / larger < 0.45 {
            return false;
        }
        if has_missing_retrace(axis_retrace(c, true), axis_retrace(t, true))
            || has_missing_retrace(axis_retrace(c, false), axis_retrace(t, false))
        {
            return false;
        }
    }
    true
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
