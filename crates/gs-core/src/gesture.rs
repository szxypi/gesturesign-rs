//! Gesture library, multi-stage matching, stroke ordering, and `.gest` JSON persistence.

use crate::gesture_io::{parse_gest_json, serialize_gest_json};
use crate::gesture_matcher::{
    MatchMode, MatchScratch, axis_retrace, check_stroke_pairs, has_lost_retrace, match_at_level,
    preview_at_level, sort_strokes,
};
use crate::point_pattern::{Point2, compute_angular_margins};
use crate::turn_evidence::TemplateTurnEvidence;
use std::collections::HashSet;
use std::f64::consts::PI;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

/// Probability threshold (`0..=100`) above which a gesture candidate matches.
pub const PROBABILITY_THRESHOLD: f64 = 80.0;

/// Multi-stage gesture stage timeout in milliseconds.
pub const GESTURE_STACK_TIMEOUT_MS: u64 = 800;

/// Orders multi-finger strokes deterministically by start position `(X, then Y)`.
pub fn order_strokes_by_start<T, F>(items: &[T], start_xy: F) -> Vec<usize>
where
    F: Fn(&T) -> (f64, f64),
{
    let mut indices: Vec<usize> = (0..items.len()).collect();
    indices.sort_by(|&a, &b| {
        let (ax, ay) = start_xy(&items[a]);
        let (bx, by) = start_xy(&items[b]);
        ax.total_cmp(&bx).then_with(|| ay.total_cmp(&by))
    });
    indices
}

/// Angular margins in input order, plus a permutation for position-based matching.
#[derive(Debug)]
pub(crate) struct CachedPatternMargins {
    pub margins: Vec<Vec<f64>>,
    pub order: Vec<usize>,
}

/// One stage of a multi-stage gesture pattern containing 1..N finger strokes.
#[derive(Debug)]
pub struct PointPattern {
    /// Finger strokes for this stage.
    pub points: Vec<Vec<Point2>>,
    /// Whether finger strokes should be ordered left-to-right before comparison.
    pub order_by_start_position: bool,
    cache: OnceLock<CachedPatternMargins>,
}

impl Clone for PointPattern {
    fn clone(&self) -> Self {
        // Only the manager reads the cache. An owned copy can be edited before
        // being inserted again, even if the endpoints and length stay the same.
        Self::new(self.points.clone(), self.order_by_start_position)
    }
}

impl PartialEq for PointPattern {
    fn eq(&self, other: &Self) -> bool {
        self.points == other.points
            && self.order_by_start_position == other.order_by_start_position
    }
}

impl Eq for PointPattern {}

impl PointPattern {
    /// Creates a new [`PointPattern`].
    #[must_use]
    pub fn new(points: Vec<Vec<Point2>>, order_by_start_position: bool) -> Self {
        Self {
            points,
            order_by_start_position,
            cache: OnceLock::new(),
        }
    }

    /// Returns strokes ordered for comparison if `order_by_location || self.order_by_start_position`.
    #[must_use]
    pub fn comparison_points(&self, order_by_location: bool) -> Vec<Vec<Point2>> {
        for_comparison(&self.points, order_by_location || self.order_by_start_position)
    }

    pub(crate) fn cached_data(&self) -> &CachedPatternMargins {
        self.cache.get_or_init(|| {
            let mut order = Vec::new();
            if self.points.len() > 1 {
                order.resize(self.points.len(), 0);
                sort_strokes(&self.points, &mut order);
            }
            let margins = self
                .points
                .iter()
                .map(|s| compute_angular_margins(s, 100))
                .collect();
            CachedPatternMargins { margins, order }
        })
    }
}

/// Orders `points` by each stroke's first coordinate when `order_by_start` is true.
#[must_use]
pub fn for_comparison(points: &[Vec<Point2>], order_by_start: bool) -> Vec<Vec<Point2>> {
    if !order_by_start {
        return points.to_vec();
    }
    let order = order_strokes_by_start(points, |s| {
        s.first()
            .map_or((f64::INFINITY, f64::INFINITY), |p| (f64::from(p.x), f64::from(p.y)))
    });
    order.into_iter().map(|i| points[i].clone()).collect()
}

/// A named gesture template consisting of 1..3 sequential [`PointPattern`] stages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gesture {
    /// Unique display name (e.g. `双指上滑`, `S形手势`).
    pub name: String,
    /// Sequential stages (typically length 1; multi-stage supports 2–3).
    pub point_patterns: Vec<PointPattern>,
}

/// Result of matching a completed capture against a [`GestureManager`].
#[derive(Debug, Clone, PartialEq)]
pub struct GestureMatch {
    /// Best matched gesture name (if a final stage completed).
    pub gesture_name: Option<String>,
    /// Multi-stage candidates waiting for the next stage.
    pub pending_stage_candidates: Vec<Gesture>,
    /// Aggregate similarity score across strokes.
    pub total_score: f64,
}

/// Gesture library and multi-stage matcher.
#[derive(Debug, Clone, Default)]
pub struct GestureManager {
    gestures: Vec<Gesture>,
    gesture_level: usize,
    pending_candidates: Vec<Gesture>,
    last_stage_ms: Option<u64>,
    scratch: MatchScratch,
}

impl GestureManager {
    /// Creates an empty [`GestureManager`].
    #[must_use]
    pub fn new(gestures: Vec<Gesture>) -> Self {
        Self {
            gestures,
            gesture_level: 0,
            pending_candidates: Vec::new(),
            last_stage_ms: None,
            scratch: MatchScratch::default(),
        }
    }

    /// Loads gestures from a GestureSign V2 `.gest` JSON file.
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        Self::from_json_str(&text)
    }

    /// Parses gestures from `.gest` JSON text.
    pub fn from_json_str(json: &str) -> Result<Self, String> {
        parse_gest_json(json).map(Self::new)
    }

    /// Serializes the gesture library back to `.gest` JSON format.
    pub fn to_json_string(&self) -> Result<String, String> {
        serialize_gest_json(&self.gestures)
    }

    /// Returns all stored gesture templates.
    #[must_use]
    pub fn gestures(&self) -> &[Gesture] {
        &self.gestures
    }

    /// Adds or replaces a gesture template.
    pub fn upsert_gesture(&mut self, gesture: Gesture) {
        if let Some(existing) = self.gestures.iter_mut().find(|g| g.name == gesture.name) {
            *existing = gesture;
        } else {
            self.gestures.push(gesture);
        }
    }

    /// Deletes all templates matching `name` (trimmed).
    pub fn delete_gesture(&mut self, name: &str) {
        let trimmed = name.trim();
        self.gestures.retain(|g| g.name.trim() != trimmed);
    }

    /// Resets any multi-stage gesture stack if elapsed time exceeds `GESTURE_STACK_TIMEOUT_MS`.
    pub fn check_stage_timeout(&mut self, now_ms: u64) {
        if let Some(prev) = self.last_stage_ms
            && now_ms.saturating_sub(prev) > GESTURE_STACK_TIMEOUT_MS
        {
            self.gesture_level = 0;
            self.pending_candidates.clear();
            self.last_stage_ms = None;
        }
    }

    /// Matches `captured` strokes against `eligible_names` (or all gestures if `None`).
    pub fn match_capture(
        &mut self,
        captured: &[Vec<Point2>],
        eligible_names: Option<&HashSet<String>>,
        order_by_location: bool,
        training_mode: bool,
        now_ms: u64,
    ) -> GestureMatch {
        self.match_capture_filtered(
            captured,
            |name| eligible_names.is_none_or(|set| set.contains(name)),
            order_by_location,
            training_mode,
            now_ms,
        )
    }

    /// Matches eligible names without allocating a separate collection of candidates.
    pub fn match_capture_filtered(
        &mut self,
        captured: &[Vec<Point2>],
        filter: impl Fn(&str) -> bool,
        order_by_location: bool,
        training_mode: bool,
        now_ms: u64,
    ) -> GestureMatch {
        if training_mode {
            self.gesture_level = 0;
            self.pending_candidates.clear();
        } else {
            self.check_stage_timeout(now_ms);
        }

        let level = self.gesture_level;
        let source_slice: &[Gesture] = if level == 0 {
            &self.gestures
        } else {
            &self.pending_candidates
        };

        let result = match_at_level(
            captured,
            source_slice,
            filter,
            level,
            MatchMode::Capture,
            order_by_location,
            &mut self.scratch,
        );
        if !training_mode {
            if !result.pending_stage_candidates.is_empty() {
                self.gesture_level += 1;
                self.pending_candidates = result.pending_stage_candidates.clone();
                self.last_stage_ms = Some(now_ms);
            } else {
                self.gesture_level = 0;
                self.pending_candidates.clear();
            }
        }
        result
    }

    /// Previews a candidate gesture while checking comparable shape extents & retrace.
    #[must_use]
    pub fn preview_preferred(
        &self,
        captured: &[Vec<Point2>],
        preferred: &HashSet<String>,
        threshold: f64,
        order_by_location: bool,
    ) -> Option<String> {
        if preferred.is_empty() {
            return None;
        }
        let source = if self.gesture_level == 0 {
            &self.gestures
        } else {
            &self.pending_candidates
        };
        preview_at_level(
            captured,
            source,
            preferred,
            self.gesture_level,
            threshold,
            order_by_location,
        )
    }

    /// Verifies that a scroll-like path did not lose a required directional reversal.
    #[must_use]
    pub fn preserves_required_retrace(
        &self,
        gesture_name: &str,
        captured: &[Vec<Point2>],
        order_by_location: bool,
    ) -> bool {
        let source = if self.gesture_level == 0 {
            &self.gestures
        } else {
            &self.pending_candidates
        };
        let Some(matched) = source
            .iter()
            .rfind(|g| g.name.eq_ignore_ascii_case(gesture_name))
        else {
            return true;
        };
        let Some(pattern) = matched.point_patterns.get(self.gesture_level) else {
            return true;
        };
        if captured.len() != pattern.points.len() {
            return true;
        }
        check_stroke_pairs(
            captured,
            &pattern.points,
            order_by_location || pattern.order_by_start_position,
            |c, t| {
                !has_lost_retrace(axis_retrace(c, true), axis_retrace(t, true))
                    && !has_lost_retrace(axis_retrace(c, false), axis_retrace(t, false))
            },
        )
    }

    /// Builds a diagnostic evidence string for intent-learning review.
    #[must_use]
    pub fn template_evidence(
        &self,
        name: &str,
        captured: &[Vec<Point2>],
        order_by_location: bool,
    ) -> (String, bool, bool) {
        let source = if self.gesture_level == 0 {
            &self.gestures
        } else {
            &self.pending_candidates
        };
        let templates: Vec<&Gesture> = source
            .iter()
            .filter(|g| {
                g.point_patterns
                    .get(self.gesture_level)
                    .is_some_and(|p| p.points.len() == captured.len())
            })
            .collect();
        if templates.is_empty() {
            return ("模板信息不可用".into(), false, false);
        }
        let mut scratch = MatchScratch::default();
        scratch.prepare(captured);
        let mut scored: Vec<(&Gesture, f64)> = templates
            .into_iter()
            .map(|g| {
                let pat = &g.point_patterns[self.gesture_level];
                let sum = scratch
                    .score(captured, pat, order_by_location, MatchMode::Evidence)
                    .unwrap_or_default();
                (g, sum / captured.len().max(1) as f64)
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        let Some((cand, cand_score)) = scored
            .iter()
            .find(|(g, _)| g.name.eq_ignore_ascii_case(name))
            .copied()
        else {
            return ("候选模板不可用".into(), false, false);
        };
        let other = scored
            .iter()
            .find(|(g, _)| !g.name.eq_ignore_ascii_case(name))
            .copied();
        let pat = &cand.point_patterns[self.gesture_level];
        let tpl = pat.comparison_points(order_by_location);
        let cap = for_comparison(captured, order_by_location || pat.order_by_start_position);
        let missing_turn = TemplateTurnEvidence::missing_turn(&cap, &tpl);
        let strong_match = TemplateTurnEvidence::strong_match(&cap, &tpl, cand_score, other.map(|o| o.1));
        let tpl_turns: Vec<String> = tpl.iter().map(|p| format!("{:.0}", TemplateTurnEvidence::turn(p))).collect();
        let cap_turns: Vec<String> = cap.iter().map(|p| format!("{:.0}", TemplateTurnEvidence::turn(p))).collect();
        let summary = format!(
            "模板匹配分数 {cand_score:.1}；其他候选 {} {:.1}；模板转向 {}°，本次 {}°",
            other.map_or("无", |o| o.0.name.as_str()),
            other.map_or(0.0, |o| o.1),
            tpl_turns.join("/"),
            cap_turns.join("/")
        );
        (summary, missing_turn, strong_match)
    }

    /// Computes a compact hexadecimal feature hash string for a pattern (`GetPatternFeatures`).
    #[must_use]
    pub fn pattern_feature_hash(pattern: &[Vec<Point2>]) -> String {
        let mut out = String::new();
        for stroke in pattern {
            if stroke.len() <= 1 {
                out.push('0');
                continue;
            }
            let margins = compute_angular_margins(stroke, 9);
            let mut feat_bits: u32 = 0;
            for angle in margins {
                let mut f = angle / PI + 1.0 - 3.0 / 8.0;
                if f < 0.0 {
                    f += 2.0;
                }
                feat_bits <<= 4;
                feat_bits |= (((f / 2.0) * 8.0) as u32) << 1;
                feat_bits |= 1;
            }
            out.push_str(&format!("{feat_bits:08x}"));
        }
        out
    }
}
