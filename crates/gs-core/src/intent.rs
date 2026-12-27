//! Local intent learning: bounded trace capture, 16-feature extraction,
//! session-split L2 logistic regression trainer, and AI veto scoring.

use serde::{Deserialize, Serialize};

/// Operating mode for the local intent engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IntentMode {
    /// Disabled.
    #[default]
    Off,
    /// Recording scroll samples.
    RecordScroll,
    /// Recording intentional gesture samples.
    RecordGesture,
    /// Passive observation mode.
    Observe,
    /// Smart-close protection mode.
    ProtectSmartClose,
    /// Background sample collection.
    BackgroundLearn,
    /// Active AI veto mode.
    ExperimentalVeto,
}

/// User preferences for local intent learning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IntentPreferences {
    /// Whether background learning samples are collected.
    pub background_learning: bool,
    /// Whether AI veto suppresses ambiguous scroll gestures.
    pub ai_veto: bool,
}

/// Ground-truth label for an intent sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IntentLabel {
    /// Unlabeled sample.
    #[default]
    Unknown,
    /// Normal scrolling / panning motion.
    Scroll,
    /// Intentional multi-finger gesture.
    Gesture,
}

/// Single contact coordinate in an [`IntentFrame`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IntentPoint {
    /// Hardware contact identifier.
    #[serde(rename = "Contact")]
    pub contact: i32,
    /// Horizontal position.
    #[serde(rename = "X")]
    pub x: f64,
    /// Vertical position.
    #[serde(rename = "Y")]
    pub y: f64,
}

/// Timestamped multi-contact frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntentFrame {
    /// Timestamp in milliseconds relative to trace start.
    #[serde(rename = "Milliseconds")]
    pub milliseconds: f64,
    /// Active contacts at this timestamp.
    #[serde(rename = "Points")]
    pub points: Vec<IntentPoint>,
}

/// Control state persisted for timed recording sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentControl {
    /// Schema version (`1`).
    pub version: i32,
    /// Active mode.
    pub mode: IntentMode,
    /// Session identifier.
    pub session: String,
    /// Session start epoch ms.
    pub starts_ms: i64,
    /// Session expiry epoch ms.
    pub expires_ms: i64,
}

/// Prediction returned by [`IntentModel::score`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntentPrediction {
    /// Uncalibrated logistic score in `[0.0, 1.0]`.
    pub gesture_score: f32,
    /// Inference backend name (`"RustCpu"`).
    pub backend: String,
    /// Optional diagnostic error string.
    pub error: Option<String>,
}

impl IntentPrediction {
    /// Returns `true` when score meets the `0.85` pass threshold without errors.
    #[must_use]
    pub fn allows(&self) -> bool {
        self.error.is_none() && self.gesture_score.is_finite() && self.gesture_score >= 0.85
    }
}

/// Labeled or observed multi-contact trace sample.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntentSample {
    /// Schema version (`1`).
    #[serde(rename = "Version", default = "default_version")]
    pub version: i32,
    /// Sample UUID (hex).
    #[serde(rename = "Id", default)]
    pub id: String,
    /// Recording session identifier.
    #[serde(rename = "Session", default)]
    pub session: String,
    /// Ground-truth label.
    #[serde(rename = "Label", default)]
    pub label: IntentLabel,
    /// Captured timestamped frames.
    #[serde(rename = "Frames", default)]
    pub frames: Vec<IntentFrame>,
    /// Gap since previous gesture/scroll in ms.
    #[serde(rename = "PreviousGapMs", default = "default_gap")]
    pub previous_gap_ms: f64,
    /// Candidate gesture name if matched.
    #[serde(rename = "Candidate", default)]
    pub candidate: Option<String>,
    /// Model prediction if scored.
    #[serde(rename = "Prediction", default)]
    pub prediction: Option<IntentPrediction>,
    /// Whether the gesture was blocked.
    #[serde(rename = "Blocked", default)]
    pub blocked: bool,
}

const fn default_version() -> i32 {
    1
}
const fn default_gap() -> f64 {
    5000.0
}

/// Bounded time-preserving trace collector prior to distance filtering.
#[derive(Debug, Clone, Default)]
pub struct IntentTrace {
    frames: Vec<IntentFrame>,
    overflow: bool,
}

impl IntentTrace {
    /// Appends a frame if within `[0, 5000]ms`, `<= 4` contacts, `>= 4ms` interval, `<= 1251` frames.
    pub fn add(&mut self, milliseconds: f64, points: Vec<IntentPoint>) {
        if self.overflow || !milliseconds.is_finite() || milliseconds < 0.0 || points.is_empty() {
            return;
        }
        if milliseconds > 5000.0 || points.len() > 4 {
            self.overflow = true;
            return;
        }
        if let Some(last) = self.frames.last()
            && milliseconds - last.milliseconds < 4.0
        {
            return;
        }
        if self.frames.len() >= 1251 {
            self.overflow = true;
            return;
        }
        if points
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite())
        {
            self.overflow = true;
            return;
        }
        self.frames.push(IntentFrame {
            milliseconds,
            points,
        });
    }

    /// Validates contact identity consistency and returns the completed frames.
    #[must_use]
    pub fn finish(&self) -> Option<Vec<IntentFrame>> {
        if self.overflow {
            return None;
        }
        let max_contacts = self.frames.iter().map(|f| f.points.len()).max().unwrap_or(0);
        if max_contacts == 0 {
            return None;
        }
        let frames: Vec<IntentFrame> = self
            .frames
            .iter()
            .filter(|f| f.points.len() == max_contacts)
            .cloned()
            .collect();
        if frames.len() < 6 {
            return None;
        }
        let duration = frames.last()?.milliseconds - frames.first()?.milliseconds;
        if duration < 30.0 {
            return None;
        }
        let mut base_ids: Vec<i32> = frames[0].points.iter().map(|p| p.contact).collect();
        base_ids.sort_unstable();
        base_ids.dedup();
        if base_ids.len() != max_contacts {
            return None;
        }
        let consistent = frames.iter().all(|f| {
            let mut ids: Vec<i32> = f.points.iter().map(|p| p.contact).collect();
            ids.sort_unstable();
            ids == base_ids
        });
        consistent.then_some(frames)
    }
}

/// 16-dimensional kinematic & temporal feature extractor matching `IntentFeatures.Extract`.
pub struct IntentFeatures;

impl IntentFeatures {
    /// Schema version.
    pub const VERSION: i32 = 1;
    /// Feature vector length.
    pub const COUNT: usize = 16;

    /// Extracts 16 normalized features from `sample`.
    ///
    /// # Errors
    ///
    /// Returns an error if the trace is too short, non-monotonic, stationary, or non-finite.
    pub fn extract(sample: &IntentSample) -> Result<[f32; Self::COUNT], String> {
        let f = &sample.frames;
        if sample.version != Self::VERSION || !(6..=1251).contains(&f.len()) {
            return Err("Unsupported or incomplete trace.".into());
        }
        let first_contacts = f[0].points.len();
        if !(1..=4).contains(&first_contacts)
            || f.iter().any(|fr| {
                fr.points.len() != first_contacts
                    || !fr.milliseconds.is_finite()
                    || fr
                        .points
                        .iter()
                        .any(|p| !p.x.is_finite() || !p.y.is_finite())
            })
        {
            return Err("Invalid trace.".into());
        }

        let inv_n = 1.0 / (first_contacts as f64);
        let centroid = |fr: &IntentFrame| -> (f64, f64) {
            let (mut sx, mut sy) = (0.0_f64, 0.0_f64);
            for p in &fr.points {
                sx += p.x;
                sy += p.y;
            }
            (sx * inv_n, sy * inv_n)
        };

        let (first_x, first_y) = centroid(&f[0]);
        let (mut min_x, mut max_x) = (first_x, first_x);
        let (mut min_y, mut max_y) = (first_y, first_y);
        let (mut prev_cx, mut prev_cy) = (first_x, first_y);
        for fr in &f[1..] {
            let (cx, cy) = centroid(fr);
            min_x = min_x.min(cx);
            max_x = max_x.max(cx);
            min_y = min_y.min(cy);
            max_y = max_y.max(cy);
            prev_cx = cx;
            prev_cy = cy;
        }
        let w = max_x - min_x;
        let h = max_y - min_y;
        let scale = (w * w + h * h).sqrt().max(1.0);
        let duration = f[f.len() - 1].milliseconds - f[0].milliseconds;
        if !(30.0..=5000.0).contains(&duration) {
            return Err("Invalid duration.".into());
        }

        let mut speeds = [0.0_f64; 1250];
        let seg_count = f.len() - 1;
        let mut speed_sum = 0.0_f64;
        let (mut turn_max, mut turn_sum) = (0.0_f64, 0.0_f64);
        let (mut path, mut abs_x, mut abs_y) = (0.0_f64, 0.0_f64, 0.0_f64);
        let (mut early, mut late, mut tail_path) = (0.0_f64, 0.0_f64, 0.0_f64);
        let (mut prev_dx, mut prev_dy, mut prev_len) = (0.0_f64, 0.0_f64, 0.0_f64);

        let mut lx = first_x;
        let mut ly = first_y;
        for i in 1..f.len() {
            let dt = f[i].milliseconds - f[i - 1].milliseconds;
            if dt <= 0.0 {
                return Err("Non-monotonic sample time.".into());
            }
            let (cx, cy) = centroid(&f[i]);
            let dx = cx - lx;
            let dy = cy - ly;
            lx = cx;
            ly = cy;
            let len = (dx * dx + dy * dy).sqrt();
            path += len;
            abs_x += dx.abs();
            abs_y += dy.abs();
            let spd = (len / scale) / (dt / 1000.0);
            speeds[i - 1] = spd;
            speed_sum += spd;
            let t = (f[i].milliseconds - f[0].milliseconds) / duration;
            if t < 0.3 {
                early += len;
            }
            if t > 0.7 {
                late += len;
            }
            if t > 0.8 {
                tail_path += len;
            }
            if len > scale * 0.005 && prev_len > scale * 0.005 {
                let cos_a = ((dx * prev_dx + dy * prev_dy) / (len * prev_len)).clamp(-1.0, 1.0);
                let turn = cos_a.acos() / std::f64::consts::PI;
                turn_max = turn_max.max(turn);
                turn_sum += turn;
            }
            if len > scale * 0.005 {
                prev_dx = dx;
                prev_dy = dy;
                prev_len = len;
            }
        }
        if path < 1.0 {
            return Err("Stationary trace.".into());
        }

        let mean = speed_sum / (seg_count as f64);
        let speed_std = (speeds[..seg_count]
            .iter()
            .map(|s| (s - mean).powi(2))
            .sum::<f64>()
            / (seg_count as f64))
            .sqrt();

        let (mut min_spread, mut max_spread) = (f64::INFINITY, f64::NEG_INFINITY);
        for fr in f {
            let spread = if fr.points.len() <= 1 {
                0.0
            } else {
                let mut sum = 0.0_f64;
                let mut cnt = 0_usize;
                for (i, p) in fr.points.iter().enumerate() {
                    for q in &fr.points[i + 1..] {
                        sum += ((p.x - q.x).powi(2) + (p.y - q.y).powi(2)).sqrt();
                        cnt += 1;
                    }
                }
                sum / (cnt as f64)
            };
            min_spread = min_spread.min(spread);
            max_spread = max_spread.max(spread);
        }

        let dx_net = prev_cx - first_x;
        let dy_net = prev_cy - first_y;
        let displacement = (dx_net * dx_net + dy_net * dy_net).sqrt();

        let raw = [
            (1.0 + duration / 100.0).ln(),
            w.min(h) / w.max(h).max(1.0),
            displacement / path,
            path / scale,
            abs_x / path,
            abs_y / path,
            (abs_x - dx_net.abs()) / path,
            (abs_y - dy_net.abs()) / path,
            turn_max,
            turn_sum,
            (1.0 + mean).ln(),
            speed_std / mean.max(0.01),
            (late - early) / path,
            tail_path / path,
            (max_spread - min_spread) / scale,
            (1.0 + sample.previous_gap_ms.clamp(0.0, 5000.0) / 100.0).ln(),
        ];

        let mut out = [0.0_f32; Self::COUNT];
        for (dst, val) in out.iter_mut().zip(raw) {
            if !val.is_finite() {
                return Err("Non-finite features.".into());
            }
            *dst = val.clamp(-50.0, 50.0) as f32;
        }
        Ok(out)
    }
}


