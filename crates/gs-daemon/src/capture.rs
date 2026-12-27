//! Capture session state machine, watchdog, edge-click gate, and hint overlay placement.

use gs_core::{DeviceFlags, MouseButton, Point2};
use std::collections::HashMap;

/// Current gesture capture operating mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureMode {
    /// Normal gesture recognition.
    #[default]
    Normal,
    /// Recording a new gesture template (1..=3 stages).
    Training,
    /// Temporarily paused by user or plugin.
    UserDisabled,
}

/// Rectangle returned by [`GestureHintLayout::place`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HintRect {
    /// Left coordinate relative to overlay origin.
    pub x: f32,
    /// Top coordinate relative to overlay origin.
    pub y: f32,
    /// Box width.
    pub width: f32,
    /// Box height.
    pub height: f32,
}

/// Multi-monitor hint banner placement helper matching `GestureHintLayout.cs`.
pub struct GestureHintLayout;

impl GestureHintLayout {
    /// Places the hint banner centered near the bottom of `work_area`, handling negative monitor origins.
    ///
    /// # Examples
    ///
    /// ```
    /// use gs_daemon::GestureHintLayout;
    ///
    /// let rect = GestureHintLayout::place((-1920, 0, 1920, 1040), (-1920, 0), (320.0, 56.0));
    /// assert_eq!(rect.x, 800.0);
    /// assert_eq!(rect.y, 972.0);
    /// ```
    #[must_use]
    pub fn place(
        work_area: (i32, i32, i32, i32),
        overlay_origin: (i32, i32),
        desired_size: (f32, f32),
    ) -> HintRect {
        let (left, top, work_w, work_h) = work_area;
        let width = desired_size.0.min((work_w - 24).max(1) as f32);
        let height = desired_size.1.min((work_h - 24).max(1) as f32);
        let x = (left - overlay_origin.0) as f32 + (work_w as f32 - width) / 2.0;
        let y = (top + work_h - overlay_origin.1) as f32 - height - 12.0;
        HintRect {
            x,
            y,
            width,
            height,
        }
    }
}

/// Gate suppressing stray pointer clicks around edge interactions.
#[derive(Debug, Clone, Default)]
pub struct EdgeClickGate {
    suppress_until_ms: i64,
}

impl EdgeClickGate {
    /// Arms suppression for `duration_ms` starting at `now_ms`.
    pub fn arm(&mut self, now_ms: i64, duration_ms: i64) {
        self.suppress_until_ms = self.suppress_until_ms.max(now_ms + duration_ms);
    }

    /// Returns `true` if a mouse click at `now_ms` should be suppressed.
    #[must_use]
    pub const fn should_suppress(&self, now_ms: i64) -> bool {
        now_ms < self.suppress_until_ms
    }

    /// Clears the gate immediately.
    pub fn reset(&mut self) {
        self.suppress_until_ms = 0;
    }
}

/// Tracks staggered touchscreen contact releases so multi-finger strokes keep all contacts.
#[derive(Debug, Clone, Default)]
pub struct TouchScreenReleaseTracker {
    active: HashMap<i32, Vec<Point2>>,
    released: HashMap<i32, Vec<Point2>>,
    waiting_for_contact: bool,
}

impl TouchScreenReleaseTracker {
    /// True if awaiting additional staggered touchscreen fingers.
    #[must_use]
    pub const fn waiting_for_contact(&self) -> bool {
        self.waiting_for_contact
    }

    /// Updates active/released contact sets with a frame of `(id, point, is_down)`.
    pub fn update(&mut self, contacts: &[(i32, Point2, bool)], required_fingers: usize) {
        for &(id, pt, is_down) in contacts {
            if is_down {
                self.active.entry(id).or_default().push(pt);
            } else if let Some(stroke) = self.active.remove(&id) {
                self.released.insert(id, stroke);
            }
        }
        let total = self.active.len() + self.released.len();
        self.waiting_for_contact = !self.active.is_empty() && total < required_fingers;
    }

    /// Drains all completed strokes when every finger has lifted.
    pub fn take_completed(&mut self) -> Option<Vec<Vec<Point2>>> {
        if !self.active.is_empty() || self.released.is_empty() {
            return None;
        }
        let mut pairs: Vec<(i32, Vec<Point2>)> = self.released.drain().collect();
        pairs.sort_by_key(|(id, _)| *id);
        self.waiting_for_contact = false;
        Some(pairs.into_iter().map(|(_, pts)| pts).collect())
    }

    /// Clears all tracked strokes.
    pub fn reset(&mut self) {
        self.active.clear();
        self.released.clear();
        self.waiting_for_contact = false;
    }
}

/// Active stroke capture session with watchdog & distance-filtering.
#[derive(Debug, Clone)]
pub struct CaptureSession {
    /// Current mode.
    pub mode: CaptureMode,
    /// Active input device.
    pub source_device: DeviceFlags,
    /// Mouse button that started capture (if mouse).
    pub active_mouse_button: MouseButton,
    /// Captured strokes per finger.
    pub strokes: Vec<Vec<Point2>>,
    /// Timestamp when capture began (ms).
    pub started_ms: i64,
    /// Minimum Euclidean pixel delta before appending points (`96 DPI` baseline).
    pub min_point_distance: i32,
    /// Active monitor DPI scaling percentage (`100` = 96 DPI, `200` = 192 DPI).
    pub dpi_scale_pct: u16,
    /// Watchdog limit in milliseconds (`5000ms` default).
    pub watchdog_ms: i64,
}

impl Default for CaptureSession {
    fn default() -> Self {
        Self {
            mode: CaptureMode::Normal,
            source_device: DeviceFlags::NONE,
            active_mouse_button: MouseButton::None,
            strokes: Vec::new(),
            started_ms: 0,
            min_point_distance: 20,
            dpi_scale_pct: 100,
            watchdog_ms: 5000,
        }
    }
}

impl CaptureSession {
    /// Starts a mouse capture at default `100%` (`96 DPI`) scaling.
    pub fn begin_mouse(&mut self, button: MouseButton, point: Point2, now_ms: i64) -> bool {
        self.begin_mouse_with_dpi(button, point, now_ms, 100)
    }

    /// Starts a mouse capture with explicit monitor DPI scaling (`dpi_scale_pct` = `100..=400`).
    pub fn begin_mouse_with_dpi(
        &mut self,
        button: MouseButton,
        point: Point2,
        now_ms: i64,
        dpi_scale_pct: u16,
    ) -> bool {
        if self.mode == CaptureMode::UserDisabled || self.source_device != DeviceFlags::NONE {
            return false;
        }
        self.source_device = DeviceFlags::MOUSE;
        self.active_mouse_button = button;
        self.started_ms = now_ms;
        self.dpi_scale_pct = dpi_scale_pct.clamp(100, 400);
        self.strokes.clear();
        self.strokes.push(vec![point]);
        true
    }

    /// Appends a mouse point if Euclidean distance from the previous sample meets DPI-scaled `min_point_distance`.
    pub fn push_mouse_point(&mut self, point: Point2, now_ms: i64) -> bool {
        if self.source_device != DeviceFlags::MOUSE {
            return false;
        }
        if now_ms - self.started_ms > self.watchdog_ms {
            self.cancel();
            return false;
        }
        if let Some(stroke) = self.strokes.first_mut()
            && let Some(&last) = stroke.last()
        {
            let dx = i64::from(point.x - last.x);
            let dy = i64::from(point.y - last.y);
            let min_d = ((i64::from(self.min_point_distance.max(1))
                * i64::from(self.dpi_scale_pct.clamp(100, 400)))
                + 50)
                / 100;
            if dx * dx + dy * dy >= min_d * min_d {
                stroke.push(point);
                return true;
            }
        }
        false
    }

    /// Completes mouse capture and returns the captured strokes.
    pub fn finish_mouse(&mut self, button: MouseButton) -> Option<Vec<Vec<Point2>>> {
        if self.source_device != DeviceFlags::MOUSE || self.active_mouse_button != button {
            return None;
        }
        self.source_device = DeviceFlags::NONE;
        self.active_mouse_button = MouseButton::None;
        Some(std::mem::take(&mut self.strokes))
    }

    /// Cancels and clears active capture state.
    pub fn cancel(&mut self) {
        self.source_device = DeviceFlags::NONE;
        self.active_mouse_button = MouseButton::None;
        self.strokes.clear();
    }
}
