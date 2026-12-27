//! `.gest` JSON serialization and deserialization helpers.

use crate::gesture::{Gesture, PointPattern};
use crate::point_pattern::Point2;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct RawGestureJson {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "PointPatterns")]
    point_patterns: Vec<RawPointPatternJson>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RawPointPatternJson {
    #[serde(rename = "Points")]
    points: Vec<Vec<String>>,
    #[serde(rename = "OrderByStartPosition", default, skip_serializing_if = "is_false")]
    order_by_start_position: bool,
}

const fn is_false(v: &bool) -> bool {
    !*v
}

pub(crate) fn parse_gest_json(json: &str) -> Result<Vec<Gesture>, String> {
    let raw: Vec<RawGestureJson> = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("invalid .gest JSON: {e}"))?;
    let mut gestures = Vec::with_capacity(raw.len());
    for g in raw {
        let mut patterns = Vec::with_capacity(g.point_patterns.len());
        for pat in g.point_patterns {
            let mut strokes = Vec::with_capacity(pat.points.len());
            for stroke_strs in pat.points {
                let mut pts = Vec::with_capacity(stroke_strs.len());
                for s in stroke_strs {
                    if let Some((xs, ys)) = s.split_once(',')
                        && let (Ok(x), Ok(y)) = (xs.trim().parse::<i32>(), ys.trim().parse::<i32>())
                    {
                        pts.push(Point2::new(x, y));
                    }
                }
                strokes.push(pts);
            }
            patterns.push(PointPattern::new(strokes, pat.order_by_start_position));
        }
        gestures.push(Gesture {
            name: g.name,
            point_patterns: patterns,
        });
    }
    Ok(gestures)
}

pub(crate) fn serialize_gest_json(gestures: &[Gesture]) -> Result<String, String> {
    let raw: Vec<RawGestureJson> = gestures
        .iter()
        .map(|g| RawGestureJson {
            name: g.name.clone(),
            point_patterns: g
                .point_patterns
                .iter()
                .map(|p| RawPointPatternJson {
                    points: p
                        .points
                        .iter()
                        .map(|stroke| stroke.iter().map(|pt| format!("{}, {}", pt.x, pt.y)).collect())
                        .collect(),
                    order_by_start_position: p.order_by_start_position,
                })
                .collect(),
        })
        .collect();
    serde_json::to_string(&raw).map_err(|e| format!("failed to serialize gestures: {e}"))
}
