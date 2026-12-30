//! Resampled angular-margin point-pattern matching, SoA template bank, and turn evidence.
//!
//! Fixes legacy NaN propagation on zero-length segments, empty-stroke panics,
//! and unchecked slice indexing while preserving numerical parity with the
//! legacy `PointPatternMath` algorithm.

use std::f64::consts::PI;
use thiserror::Error;

/// Integer 2D input sample coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Point2 {
    /// Horizontal pixel or sensor coordinate.
    pub x: i32,
    /// Vertical pixel or sensor coordinate.
    pub y: i32,
}

impl Point2 {
    /// Creates a new [`Point2`].
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Floating-point interpolated stroke sample (`f32` coordinates matching GDI+ `PointF`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointF {
    /// Horizontal coordinate.
    pub x: f32,
    /// Vertical coordinate.
    pub y: f32,
}

impl PointF {
    /// Converts an integer [`Point2`] into [`PointF`].
    #[must_use]
    pub const fn from_point(p: Point2) -> Self {
        Self {
            x: p.x as f32,
            y: p.y as f32,
        }
    }
}

/// Errors returned by point-pattern validation and matching.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PointPatternError {
    /// Stroke slice was empty.
    #[error("stroke must contain at least one point")]
    EmptyStroke,
    /// Requested resampling segment count was not at least 2.
    #[error("segments ({0}) must be >= 2")]
    InvalidSegments(usize),
}

/// Result of comparing a captured stroke against a single template stroke.
#[derive(Debug, Clone, PartialEq)]
pub struct PointPatternMatch {
    /// Template name.
    pub name: String,
    /// Similarity score in `[0.0, 100.0]`.
    pub probability: f64,
}

/// Resampled single-stroke pattern with lazily or eagerly cached angular margins.
#[derive(Debug, Clone, PartialEq)]
pub struct PointsPatternSet {
    /// Template name.
    pub name: String,
    /// Raw input points.
    pub points: Vec<Point2>,
    cached_precision: usize,
    cached_margins: Vec<f64>,
}

impl PointsPatternSet {
    /// Creates a new pattern set from raw stroke points.
    #[must_use]
    pub fn new(name: impl Into<String>, points: Vec<Point2>) -> Self {
        Self {
            name: name.into(),
            points,
            cached_precision: 0,
            cached_margins: Vec::new(),
        }
    }

    /// Computes or returns cached angular margins for `precision` resampled points.
    pub fn angular_margins(&mut self, precision: usize) -> &[f64] {
        if self.cached_precision != precision {
            self.cached_margins = compute_angular_margins(&self.points, precision);
            self.cached_precision = precision;
        }
        &self.cached_margins
    }
}

/// Idiomatic analyzer matching the legacy `PointPatternAnalyzer` API safely.
#[derive(Debug, Clone)]
pub struct PointPatternAnalyzer {
    /// Target number of interpolated points (default: `100`).
    pub precision: usize,
    /// Registered template patterns.
    pub patterns: Vec<PointsPatternSet>,
}

impl Default for PointPatternAnalyzer {
    fn default() -> Self {
        Self {
            precision: 100,
            patterns: Vec::new(),
        }
    }
}

impl PointPatternAnalyzer {
    /// Creates an analyzer with `patterns` and `precision`.
    #[must_use]
    pub fn new(patterns: Vec<PointsPatternSet>, precision: usize) -> Self {
        Self {
            precision: precision.max(2),
            patterns,
        }
    }

    /// Scores `points` against every registered [`PointsPatternSet`].
    pub fn match_results(&mut self, points: &[Point2]) -> Vec<PointPatternMatch> {
        let mut target = PointsPatternSet::new("capture", points.to_vec());
        let precision = self.precision;
        self.patterns
            .iter_mut()
            .map(|tpl| {
                let prob = Self::match_pair(tpl, &mut target, precision);
                PointPatternMatch {
                    name: tpl.name.clone(),
                    probability: prob,
                }
            })
            .collect()
    }

    /// Compares two [`PointsPatternSet`] instances directly.
    pub fn match_pair(
        compare_to: &mut PointsPatternSet,
        points: &mut PointsPatternSet,
        precision: usize,
    ) -> f64 {
        let precision = precision.max(2);
        if compare_to.points.len() == 1 || points.points.len() <= 1 {
            return if points.points.len() == compare_to.points.len() {
                100.0
            } else {
                0.0
            };
        }
        let tpl_angles = compare_to.angular_margins(precision).to_vec();
        let cap_angles = points.angular_margins(precision);
        score_angular_slices(&tpl_angles, cap_angles, precision)
    }
}

pub(crate) fn score_angular_slices(tpl: &[f64], cap: &[f64], precision: usize) -> f64 {
    const TAU: f64 = 2.0 * PI;
    let count = tpl.len().min(cap.len());
    if count == 0 {
        return 0.0;
    }
    let t_s = &tpl[..count];
    let c_s = &cap[..count];
    let mut sum0 = 0.0_f64;
    let mut sum1 = 0.0_f64;
    let mut sum2 = 0.0_f64;
    let mut sum3 = 0.0_f64;
    let mut i = 0_usize;
    while i + 4 <= count {
        let d0 = (t_s[i] - c_s[i]).abs();
        let d1 = (t_s[i + 1] - c_s[i + 1]).abs();
        let d2 = (t_s[i + 2] - c_s[i + 2]).abs();
        let d3 = (t_s[i + 3] - c_s[i + 3]).abs();
        sum0 += d0.min(TAU - d0);
        sum1 += d1.min(TAU - d1);
        sum2 += d2.min(TAU - d2);
        sum3 += d3.min(TAU - d3);
        i += 4;
    }
    let mut rem = 0.0_f64;
    while i < count {
        let d = (t_s[i] - c_s[i]).abs();
        rem += d.min(TAU - d);
        i += 1;
    }
    let delta_sum = (sum0 + sum1) + (sum2 + sum3) + rem;
    probability_from_angular_delta(delta_sum / (precision as f64))
}

/// Branchless chunked angular scorer with early-exit delta budget pruning.
#[inline]
pub(crate) fn score_angular_slices_budget(
    tpl: &[f64],
    cap: &[f64],
    precision: usize,
    max_delta_budget: f64,
) -> Option<f64> {
    const TAU: f64 = 2.0 * PI;
    let count = tpl.len().min(cap.len());
    if count == 0 {
        return Some(0.0);
    }
    let t_s = &tpl[..count];
    let c_s = &cap[..count];
    let mut delta_sum = 0.0_f64;
    let mut i = 0_usize;

    // Evaluate 16-angle SIMD-vectorizable blocks and prune losers early
    while i + 16 <= count {
        let mut s0 = 0.0_f64;
        let mut s1 = 0.0_f64;
        let mut s2 = 0.0_f64;
        let mut s3 = 0.0_f64;
        let end = i + 16;
        while i < end {
            let d0 = (t_s[i] - c_s[i]).abs();
            let d1 = (t_s[i + 1] - c_s[i + 1]).abs();
            let d2 = (t_s[i + 2] - c_s[i + 2]).abs();
            let d3 = (t_s[i + 3] - c_s[i + 3]).abs();
            s0 += d0.min(TAU - d0);
            s1 += d1.min(TAU - d1);
            s2 += d2.min(TAU - d2);
            s3 += d3.min(TAU - d3);
            i += 4;
        }
        delta_sum += (s0 + s1) + (s2 + s3);
        if delta_sum > max_delta_budget {
            return None;
        }
    }

    while i + 4 <= count {
        let d0 = (t_s[i] - c_s[i]).abs();
        let d1 = (t_s[i + 1] - c_s[i + 1]).abs();
        let d2 = (t_s[i + 2] - c_s[i + 2]).abs();
        let d3 = (t_s[i + 3] - c_s[i + 3]).abs();
        delta_sum += (d0.min(TAU - d0) + d1.min(TAU - d1))
            + (d2.min(TAU - d2) + d3.min(TAU - d3));
        i += 4;
    }
    while i < count {
        let d = (t_s[i] - c_s[i]).abs();
        delta_sum += d.min(TAU - d);
        i += 1;
    }
    Some(probability_from_angular_delta(delta_sum / (precision as f64)))
}

/// Resamples `points` to `segments` equidistant [`PointF`] coordinates.
#[must_use]
pub fn interpolated_point_array(points: &[Point2], segments: usize) -> Vec<PointF> {
    let mut out = Vec::with_capacity(segments);
    interpolate_into(points, segments, &mut out);
    out
}

pub(crate) fn interpolate_into(points: &[Point2], segments: usize, out: &mut Vec<PointF>) {
    out.clear();
    if points.is_empty() || segments == 0 {
        return;
    }
    let desired_len = point_array_length(points) / (segments as f64);
    let mut curr_len = 0.0_f64;
    let mut last_pt = PointF::from_point(points[0]);
    out.push(last_pt);

    if desired_len <= f64::EPSILON {
        return;
    }

    let mut idx = 1_usize;
    while idx < points.len() {
        let curr_pt = PointF::from_point(points[idx]);
        // Horizontal and vertical segments need no square root.
        let inc_len = if last_pt.x == curr_pt.x {
            (f64::from(curr_pt.y) - f64::from(last_pt.y)).abs()
        } else if last_pt.y == curr_pt.y {
            (f64::from(curr_pt.x) - f64::from(last_pt.x)).abs()
        } else {
            distance(last_pt, curr_pt)
        };
        let test_len = curr_len + inc_len;

        if test_len < desired_len {
            curr_len = test_len;
            last_pt = curr_pt;
            idx += 1;
            continue;
        }

        let t = if inc_len <= f64::EPSILON {
            0.0
        } else {
            (desired_len - curr_len) * (1.0 / inc_len)
        };
        let interp = PointF {
            x: ((1.0 - t) * f64::from(last_pt.x) + t * f64::from(curr_pt.x)) as f32,
            y: ((1.0 - t) * f64::from(last_pt.y) + t * f64::from(curr_pt.y)) as f32,
        };
        out.push(interp);
        if out.len() == segments {
            break;
        }
        last_pt = interp;
        curr_len = 0.0;
    }
}

/// Computes angular margins in radians for consecutive points.
#[must_use]
pub fn compute_angular_margins(points: &[Point2], precision: usize) -> Vec<f64> {
    if points.len() <= 1 || precision < 2 {
        return Vec::new();
    }
    let interp = interpolated_point_array(points, precision);
    interp
        .windows(2)
        .map(|w| angular_gradient(w[0], w[1]))
        .collect()
}

/// Angle in radians from `start` to `end`.
#[inline]
#[must_use]
pub fn angular_gradient(start: PointF, end: PointF) -> f64 {
    f64::from(end.y - start.y).atan2(f64::from(end.x - start.x))
}

/// Shortest unsigned angle difference in `[0, PI]`.
#[inline]
#[must_use]
pub fn angular_delta(angle1: f64, angle2: f64) -> f64 {
    let ret = (angle1 - angle2).abs();
    ret.min(std::f64::consts::TAU - ret)
}

/// Converts mean angular delta in `[0, PI]` to percentage score `[0, 100]`.
#[inline]
#[must_use]
pub fn probability_from_angular_delta(delta: f64) -> f64 {
    const SCALE: f64 = 31.830_988_618_379_067;
    (delta * SCALE - 100.0).abs()
}

/// Euclidean distance between two [`PointF`] values.
#[inline]
#[must_use]
pub fn distance(a: PointF, b: PointF) -> f64 {
    let dx = f64::from(b.x) - f64::from(a.x);
    let dy = f64::from(b.y) - f64::from(a.y);
    (dx * dx + dy * dy).sqrt()
}

/// Total polyline length of integer stroke points.
#[must_use]
pub fn point_array_length(points: &[Point2]) -> f64 {
    points
        .windows(2)
        .map(|w| distance(PointF::from_point(w[0]), PointF::from_point(w[1])))
        .sum()
}
