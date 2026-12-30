//! SoA contiguous template bank and reusable zero-allocation match workspace.

use crate::point_pattern::{
    Point2, PointF, angular_gradient, interpolate_into, score_angular_slices,
    score_angular_slices_budget,
};

/// Pre-allocated scratch workspace for zero-allocation hot-loop gesture matching.
#[derive(Debug, Clone)]
pub struct MatchWorkspace {
    precision: usize,
    interpolated: Vec<PointF>,
    margins: Vec<f64>,
}

impl Default for MatchWorkspace {
    fn default() -> Self {
        Self::new(100)
    }
}

impl MatchWorkspace {
    /// Allocates reusable buffers for `precision` resampled points (`precision - 1` angles).
    #[must_use]
    pub fn new(precision: usize) -> Self {
        let cap = precision.max(2);
        Self {
            precision: cap,
            interpolated: Vec::with_capacity(cap),
            margins: Vec::with_capacity(cap - 1),
        }
    }

    pub(crate) fn margins(&self) -> &[f64] {
        &self.margins
    }

    /// Populates `self.margins` from `points` without heap allocations when capacity suffices.
    pub fn prepare_margins(&mut self, points: &[Point2]) -> &[f64] {
        self.interpolated.clear();
        self.margins.clear();
        if points.len() <= 1 {
            return &self.margins;
        }
        interpolate_into(points, self.precision, &mut self.interpolated);
        // Consecutive resampled steps often have identical deltas. Reuse the
        // angle only for bit-identical vectors, including the sign of zero.
        let mut previous = None;
        let mut angle = 0.0;
        for pair in self.interpolated.windows(2) {
            let delta = (
                (pair[1].x - pair[0].x).to_bits(),
                (pair[1].y - pair[0].y).to_bits(),
            );
            if previous != Some(delta) {
                angle = angular_gradient(pair[0], pair[1]);
                previous = Some(delta);
            }
            self.margins.push(angle);
        }
        &self.margins
    }
}

/// Structure-of-Arrays (SoA) contiguous template bank for cache-friendly,
/// SIMD-vectorizable gesture scoring with zero hot-loop heap allocations.
///
/// # Examples
///
/// ```
/// use gs_core::{MatchWorkspace, Point2, TemplateBank};
///
/// let stroke = vec![Point2::new(0, 0), Point2::new(100, 0), Point2::new(200, 0)];
/// let bank = TemplateBank::from_strokes(100, vec![("Right".into(), stroke.clone())]);
/// let mut ws = MatchWorkspace::new(100);
/// let (best_idx, prob) = bank.best_match(&stroke, &mut ws).unwrap();
/// assert_eq!(best_idx, 0);
/// assert!((prob - 100.0).abs() < 1e-9);
/// ```
#[derive(Debug, Clone)]
pub struct TemplateBank {
    precision: usize,
    angle_stride: usize,
    names: Vec<String>,
    point_counts: Vec<usize>,
    /// Contiguous flat SoA buffer of `names.len() * angle_stride` angular margins.
    margins_soa: Vec<f64>,
}

impl TemplateBank {
    /// Builds an SoA template bank by precomputing angular margins for every template stroke.
    #[must_use]
    pub fn from_strokes(precision: usize, templates: Vec<(String, Vec<Point2>)>) -> Self {
        let precision = precision.max(2);
        let angle_stride = precision - 1;
        let mut names = Vec::with_capacity(templates.len());
        let mut point_counts = Vec::with_capacity(templates.len());
        let mut margins_soa = vec![0.0_f64; templates.len() * angle_stride];
        let mut ws = MatchWorkspace::new(precision);

        for (idx, (name, pts)) in templates.into_iter().enumerate() {
            names.push(name);
            point_counts.push(pts.len());
            if pts.len() > 1 {
                let m = ws.prepare_margins(&pts);
                let dst = &mut margins_soa[idx * angle_stride..(idx + 1) * angle_stride];
                let copy_len = m.len().min(angle_stride);
                dst[..copy_len].copy_from_slice(&m[..copy_len]);
            }
        }

        Self {
            precision,
            angle_stride,
            names,
            point_counts,
            margins_soa,
        }
    }

    /// Number of stored template strokes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Returns `true` if no templates are loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Scores `points` against every template in `self` using pre-allocated `ws`,
    /// writing probabilities into `out_scores` and returning `(best_index, best_prob)`.
    pub fn score_all_into(
        &self,
        points: &[Point2],
        ws: &mut MatchWorkspace,
        out_scores: &mut Vec<f64>,
    ) -> Option<(usize, f64)> {
        out_scores.clear();
        if self.names.is_empty() {
            return None;
        }
        let capture_len = points.len();
        let cap_margins = ws.prepare_margins(points);
        let mut best_idx = 0;
        let mut best_prob = f64::NEG_INFINITY;

        for idx in 0..self.names.len() {
            let tpl_len = self.point_counts[idx];
            let prob = if tpl_len == 1 || capture_len <= 1 {
                if capture_len == tpl_len { 100.0 } else { 0.0 }
            } else {
                let tpl_slice =
                    &self.margins_soa[idx * self.angle_stride..(idx + 1) * self.angle_stride];
                score_angular_slices(tpl_slice, cap_margins, self.precision)
            };
            out_scores.push(prob);
            if prob > best_prob {
                best_prob = prob;
                best_idx = idx;
            }
        }
        Some((best_idx, best_prob))
    }

    /// Finds the highest-scoring template without allocating a results vector,
    /// using mathematical upper-bound early-exit pruning against the running best score.
    pub fn best_match(&self, points: &[Point2], ws: &mut MatchWorkspace) -> Option<(usize, f64)> {
        const SCALE: f64 = 31.830_988_618_379_067;
        if self.names.is_empty() {
            return None;
        }
        let capture_len = points.len();
        let cap_margins = ws.prepare_margins(points);
        let mut best_idx = 0;
        let mut best_prob = f64::NEG_INFINITY;
        let inv_factor = (self.precision as f64) / SCALE;
        let mut delta_budget = f64::INFINITY;

        for idx in 0..self.names.len() {
            let tpl_len = self.point_counts[idx];
            let prob = if tpl_len == 1 || capture_len <= 1 {
                if capture_len == tpl_len { 100.0 } else { 0.0 }
            } else {
                let tpl_slice =
                    &self.margins_soa[idx * self.angle_stride..(idx + 1) * self.angle_stride];
                let Some(p) = score_angular_slices_budget(
                    tpl_slice,
                    cap_margins,
                    self.precision,
                    delta_budget,
                ) else {
                    continue;
                };
                p
            };
            if prob > best_prob {
                best_prob = prob;
                best_idx = idx;
                delta_budget = (100.0 - best_prob).max(0.0) * inv_factor;
            }
        }
        Some((best_idx, best_prob))
    }

    /// Returns template name by index.
    #[must_use]
    pub fn name(&self, idx: usize) -> &str {
        &self.names[idx]
    }
}
