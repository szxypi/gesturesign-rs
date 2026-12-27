//! Touchpad TipTap and 4-edge click/swipe recognizers.

/// A single normalized touchpad contact (`x, y` in `[0.0, 1.0]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TipTapContact {
    /// Hardware contact identifier.
    pub id: i32,
    /// Normalized horizontal coordinate.
    pub x: f64,
    /// Normalized vertical coordinate.
    pub y: f64,
}

/// Output emitted by [`TouchPadTipTapRecognizer::update`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TipTapResult {
    /// Gesture name reported as soon as the tap finger lands (`TouchPadTipTap.*`).
    pub started: Option<String>,
    /// Gesture name confirmed on tap finger release within `[20ms, 300ms]`.
    pub recognized: Option<String>,
    /// Number of anchored fingers (`1..=3`).
    pub held_count: usize,
}

/// Deterministic state machine for TouchPad TipTap gestures.
///
/// A held group of 1–3 fingers must remain steady for `120ms` before one
/// additional finger taps outside the held bounding box.
///
/// # Examples
///
/// ```
/// use gs_core::{TipTapContact, TouchPadTipTapRecognizer};
///
/// let mut rec = TouchPadTipTapRecognizer::new();
/// let _ = rec.update(&[TipTapContact { id: 1, x: 0.3, y: 0.5 }], 100, None);
/// let started = rec.update(
///     &[
///         TipTapContact { id: 1, x: 0.3, y: 0.5 },
///         TipTapContact { id: 2, x: 0.6, y: 0.5 },
///     ],
///     250,
///     None,
/// );
/// assert_eq!(started.started.as_deref(), Some("TouchPadTipTap.Right"));
/// let done = rec.update(&[TipTapContact { id: 1, x: 0.3, y: 0.5 }], 310, None);
/// assert_eq!(done.recognized.as_deref(), Some("TouchPadTipTap.Right"));
/// ```
#[derive(Debug, Clone)]
pub struct TouchPadTipTapRecognizer {
    anchors: Vec<TipTapContact>,
    tap: Option<TipTapContact>,
    stable_since: i64,
    tap_since: i64,
    last_frame: i64,
    direction: Option<String>,
    blocked: bool,
    has_contacts: bool,
}

impl Default for TouchPadTipTapRecognizer {
    fn default() -> Self {
        Self::new()
    }
}

impl TouchPadTipTapRecognizer {
    const HOLD_MS: i64 = 120;
    const MIN_TAP_MS: i64 = 20;
    const MAX_TAP_MS: i64 = 300;
    const STALE_MS: i64 = 1000;
    const TRAVEL: f64 = 0.025;
    const SEPARATION: f64 = 0.04;
    const DOMINANCE: f64 = 1.3;

    /// Creates an idle TipTap recognizer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            anchors: Vec::new(),
            tap: None,
            stable_since: 0,
            tap_since: 0,
            last_frame: -1,
            direction: None,
            blocked: false,
            has_contacts: false,
        }
    }

    /// Returns `true` if any touchpad contacts are currently active.
    #[must_use]
    pub const fn has_contacts(&self) -> bool {
        self.has_contacts
    }

    /// Returns the number of held anchor contacts.
    #[must_use]
    pub fn held_count(&self) -> usize {
        self.anchors.len()
    }

    /// Formats a canonical TipTap gesture name (`TouchPadTipTap.Left` or `TouchPadTipTap.Hold2.Right`).
    #[must_use]
    pub fn gesture_name(held_count: usize, direction: &str) -> String {
        if held_count <= 1 {
            format!("TouchPadTipTap.{direction}")
        } else {
            format!("TouchPadTipTap.Hold{held_count}.{direction}")
        }
    }

    /// Resets the state machine to idle.
    pub fn reset(&mut self) {
        self.anchors.clear();
        self.tap = None;
        self.direction = None;
        self.blocked = false;
        self.has_contacts = false;
        self.last_frame = -1;
    }

    /// Advances the TipTap state machine with the active contacts at timestamp `now` (ms).
    pub fn update(
        &mut self,
        contacts: &[TipTapContact],
        now: i64,
        released: Option<&[TipTapContact]>,
    ) -> TipTapResult {
        if self.last_frame >= 0 && (now < self.last_frame || now - self.last_frame > Self::STALE_MS)
        {
            self.reset();
        }
        self.last_frame = now;
        self.has_contacts = !contacts.is_empty();
        if contacts.is_empty() {
            self.reset();
            return TipTapResult::default();
        }
        if self.blocked {
            return TipTapResult::default();
        }
        if contacts.len() > 4 || has_duplicate_ids(contacts) {
            self.blocked = true;
            return TipTapResult::default();
        }
        if self.anchors.is_empty() {
            if contacts.len() > 3 {
                self.blocked = true;
                return TipTapResult::default();
            }
            self.anchors.extend_from_slice(contacts);
            self.stable_since = now;
            return TipTapResult::default();
        }
        if self
            .anchors
            .iter()
            .any(|a| !contacts.iter().any(|c| c.id == a.id))
        {
            self.blocked = true;
            return TipTapResult::default();
        }

        const ZERO_PT: TipTapContact = TipTapContact {
            id: 0,
            x: 0.0,
            y: 0.0,
        };
        let mut held = [ZERO_PT; 4];
        let mut held_len = 0_usize;
        let mut extra = [ZERO_PT; 4];
        let mut extra_len = 0_usize;
        for &c in contacts {
            if self.anchors.iter().any(|a| a.id == c.id) {
                held[held_len] = c;
                held_len += 1;
            } else {
                extra[extra_len] = c;
                extra_len += 1;
            }
        }
        let held_slice = &held[..held_len];
        let extra_slice = &extra[..extra_len];

        let moved = self.anchors.iter().any(|a| {
            held_slice
                .iter()
                .find(|c| c.id == a.id)
                .is_some_and(|h| Self::moved(*a, *h))
        });

        if self.tap.is_none() {
            if moved {
                self.anchors.clear();
                self.anchors.extend_from_slice(held_slice);
                self.stable_since = now;
            }
            if extra_len == 0 {
                return TipTapResult::default();
            }
            if now - self.stable_since < Self::HOLD_MS && contacts.len() <= 3 {
                self.anchors.clear();
                self.anchors.extend_from_slice(contacts);
                self.stable_since = now;
                return TipTapResult::default();
            }
            if extra_len != 1 || now - self.stable_since < Self::HOLD_MS {
                self.blocked = true;
                return TipTapResult::default();
            }
            let Some(dir) = Self::get_direction(held_slice, extra_slice[0]) else {
                self.blocked = true;
                return TipTapResult::default();
            };
            let name = Self::gesture_name(held_len, dir);
            self.anchors.clear();
            self.anchors.extend_from_slice(held_slice);
            self.tap = Some(extra_slice[0]);
            self.tap_since = now;
            self.direction = Some(name.clone());
            return TipTapResult {
                started: Some(name),
                recognized: None,
                held_count: self.anchors.len(),
            };
        }

        let tap = self.tap.unwrap_or(TipTapContact {
            id: -1,
            x: 0.0,
            y: 0.0,
        });
        let released_moved = released.is_some_and(|rel| {
            rel.iter()
                .any(|c| c.id == tap.id && Self::moved(tap, *c))
        });
        if moved || now - self.tap_since > Self::MAX_TAP_MS || released_moved {
            self.blocked = true;
            return TipTapResult::default();
        }
        if extra_len != 0 {
            if extra_len != 1 || extra_slice[0].id != tap.id || Self::moved(tap, extra_slice[0]) {
                self.blocked = true;
            }
            return TipTapResult::default();
        }

        let recognized = if now - self.tap_since >= Self::MIN_TAP_MS {
            self.direction.take()
        } else {
            self.direction = None;
            None
        };
        self.tap = None;
        TipTapResult {
            started: None,
            recognized,
            held_count: self.anchors.len(),
        }
    }

    fn get_direction(held: &[TipTapContact], tap: TipTapContact) -> Option<&'static str> {
        let n = held.len() as f64;
        let avg_x = held.iter().map(|c| c.x).sum::<f64>() / n;
        let avg_y = held.iter().map(|c| c.y).sum::<f64>() / n;
        let min_x = held.iter().map(|c| c.x).fold(f64::INFINITY, f64::min);
        let max_x = held.iter().map(|c| c.x).fold(f64::NEG_INFINITY, f64::max);
        let min_y = held.iter().map(|c| c.y).fold(f64::INFINITY, f64::min);
        let max_y = held.iter().map(|c| c.y).fold(f64::NEG_INFINITY, f64::max);

        let dx = tap.x - avg_x;
        let dy = tap.y - avg_y;
        if dx.abs() >= dy.abs() * Self::DOMINANCE {
            if tap.x <= min_x - Self::SEPARATION {
                return Some("Left");
            }
            if tap.x >= max_x + Self::SEPARATION {
                return Some("Right");
            }
        }
        if dy.abs() >= dx.abs() * Self::DOMINANCE {
            if tap.y <= min_y - Self::SEPARATION {
                return Some("Up");
            }
            if tap.y >= max_y + Self::SEPARATION {
                return Some("Down");
            }
        }
        None
    }

    fn moved(a: TipTapContact, b: TipTapContact) -> bool {
        (a.x - b.x).abs() > Self::TRAVEL || (a.y - b.y).abs() > Self::TRAVEL
    }
}

fn has_duplicate_ids(contacts: &[TipTapContact]) -> bool {
    for (i, a) in contacts.iter().enumerate() {
        if contacts[i + 1..].iter().any(|b| b.id == a.id) {
            return true;
        }
    }
    false
}

/// Edge side on a touchpad or touchscreen (`Top`, `Bottom`, `Left`, `Right`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EdgeSide {
    /// Upper border.
    Top,
    /// Lower border.
    Bottom,
    /// Left border.
    Left,
    /// Right border.
    Right,
}

/// Interaction type on a screen or touchpad edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EdgeTriggerKind {
    /// Quick tap / click on an edge zone.
    Click,
    /// Directional slide along or inward from an edge zone.
    Swipe,
}

/// Pure normalized edge-zone classifier for TouchPad and TouchScreen interactions.
#[derive(Debug, Clone, Copy)]
pub struct EdgeInteractionRecognizer {
    /// Normalized border band thickness in `(0.0, 0.45]`.
    pub edge_band: f64,
}

impl Default for EdgeInteractionRecognizer {
    fn default() -> Self {
        Self { edge_band: 0.08 }
    }
}

impl EdgeInteractionRecognizer {
    /// Classifies a normalized `(x, y)` point in `[0.0, 1.0]^2` into an [`EdgeSide`].
    #[must_use]
    pub fn classify_edge(&self, x: f64, y: f64) -> Option<EdgeSide> {
        let band = self.edge_band.clamp(0.01, 0.45);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let d_top = y;
        let d_bottom = 1.0 - y;
        let d_left = x;
        let d_right = 1.0 - x;
        let candidates = [
            (EdgeSide::Left, d_left),
            (EdgeSide::Right, d_right),
            (EdgeSide::Top, d_top),
            (EdgeSide::Bottom, d_bottom),
        ];
        candidates
            .into_iter()
            .filter(|&(_, d)| d >= 0.0 && d <= band)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(side, _)| side)
    }

    /// Formats canonical edge gesture names (e.g. `TouchPadEdge.Left.Swipe`).
    #[must_use]
    pub fn gesture_name(is_touchpad: bool, side: EdgeSide, kind: EdgeTriggerKind) -> String {
        let prefix = if is_touchpad {
            "TouchPadEdge"
        } else {
            "TouchScreenEdge"
        };
        let side_str = match side {
            EdgeSide::Top => "Top",
            EdgeSide::Bottom => "Bottom",
            EdgeSide::Left => "Left",
            EdgeSide::Right => "Right",
        };
        let kind_str = match kind {
            EdgeTriggerKind::Click => "Click",
            EdgeTriggerKind::Swipe => "Swipe",
        };
        format!("{prefix}.{side_str}.{kind_str}")
    }
}
