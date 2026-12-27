//! Directional turn and interior loop validation matching `TemplateTurnEvidence`.

use crate::point_pattern::{Point2, PointF};
use std::f64::consts::PI;

/// Directional turn and interior loop validation matching `TemplateTurnEvidence`.
pub struct TemplateTurnEvidence;

impl TemplateTurnEvidence {
    /// Returns true if a two-finger curved match clearly beats the runner-up.
    #[must_use]
    pub fn strong_match(
        captured: &[Vec<Point2>],
        template: &[Vec<Point2>],
        score: f64,
        other_score: Option<f64>,
    ) -> bool {
        if captured.len() != 2 || template.len() != 2 || !score.is_finite() || score < 85.0 {
            return false;
        }
        if let Some(other) = other_score
            && (!other.is_finite() || score - other < 10.0)
        {
            return false;
        }
        (0..2).all(|i| {
            let expected = Self::turn(&template[i]);
            let actual = Self::turn(&captured[i]);
            if expected < 45.0 {
                Self::has_matching_interior_turn(&template[i], &captured[i])
            } else {
                actual >= 40.0 && (expected - actual).abs() <= 25.0
            }
        })
    }

    fn has_matching_interior_turn(template: &[Point2], captured: &[Point2]) -> bool {
        let Some(expected) = Self::sample_arc(template, true) else {
            return false;
        };
        let Some(actual) = Self::sample_arc(captured, true) else {
            return false;
        };
        for i in 5..=15 {
            let tpl_turn = Self::signed_turn(expected[i - 4], expected[i], expected[i + 4]);
            let cap_turn = Self::signed_turn(actual[i - 4], actual[i], actual[i + 4]);
            if tpl_turn.abs() >= 65.0
                && cap_turn.abs() >= 55.0
                && (tpl_turn - cap_turn).abs() <= 25.0
            {
                return true;
            }
        }
        false
    }

    fn signed_turn(a: PointF, b: PointF, c: PointF) -> f64 {
        let ax = f64::from(b.x - a.x);
        let ay = f64::from(b.y - a.y);
        let bx = f64::from(c.x - b.x);
        let by = f64::from(c.y - b.y);
        if ax * ax + ay * ay < 4.0 || bx * bx + by * by < 4.0 {
            return 0.0;
        }
        (ax * by - ay * bx).atan2(ax * bx + ay * by) * 180.0 / PI
    }

    fn sample_arc(points: &[Point2], sample_interior: bool) -> Option<Vec<PointF>> {
        if points.len() < 3 {
            return None;
        }
        let mut dist = vec![0.0_f64; points.len()];
        for i in 1..points.len() {
            let dx = f64::from(points[i].x - points[i - 1].x);
            let dy = f64::from(points[i].y - points[i - 1].y);
            dist[i] = dist[i - 1] + (dx * dx + dy * dy).sqrt();
        }
        let length = *dist.last()?;
        if length < 4.0 {
            return None;
        }
        let at = |fraction: f64| -> PointF {
            let target = length * fraction;
            let mut i = 1;
            while i < points.len() - 1 && dist[i] < target {
                i += 1;
            }
            let t = (target - dist[i - 1]) / (dist[i] - dist[i - 1]).max(0.000_001);
            PointF {
                x: (f64::from(points[i - 1].x) + t * f64::from(points[i].x - points[i - 1].x))
                    as f32,
                y: (f64::from(points[i - 1].y) + t * f64::from(points[i].y - points[i - 1].y))
                    as f32,
            }
        };
        if sample_interior {
            Some((0..=20).map(|i| at(f64::from(i) / 20.0)).collect())
        } else {
            Some(vec![at(0.05), at(0.30), at(0.70), at(0.95)])
        }
    }

    /// Net angular change in degrees between the start and end segments of `points`.
    #[must_use]
    pub fn turn(points: &[Point2]) -> f64 {
        let Some(arc) = Self::sample_arc(points, false) else {
            return 0.0;
        };
        let (a, b, c, d) = (arc[0], arc[1], arc[2], arc[3]);
        let ax = f64::from(b.x - a.x);
        let ay = f64::from(b.y - a.y);
        let bx = f64::from(d.x - c.x);
        let by = f64::from(d.y - c.y);
        let norm = ((ax * ax + ay * ay) * (bx * bx + by * by)).sqrt();
        if norm < 0.001 {
            0.0
        } else {
            ((ax * bx + ay * by) / norm).clamp(-1.0, 1.0).acos() * 180.0 / PI
        }
    }

    /// True if every template stroke turns strongly while every captured stroke is nearly straight.
    #[must_use]
    pub fn missing_turn(captured: &[Vec<Point2>], template: &[Vec<Point2>]) -> bool {
        if !(1..=4).contains(&captured.len()) || template.len() != captured.len() {
            return false;
        }
        (0..captured.len()).all(|i| {
            let t = Self::turn(&template[i]);
            (55.0..=125.0).contains(&t) && Self::turn(&captured[i]) < 25.0
        })
    }
}
