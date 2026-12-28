//! Thread-safe configuration persistence, atomic writes, and OneDrive sync routing.

use crate::app::MouseButton;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Theme selection matching Windows 11 Light / Dark / High-Contrast / System modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    /// Follow OS theme (defaults to light porcelain).
    System,
    /// Light mode (default).
    #[default]
    Light,
    /// Dark mode.
    Dark,
    /// High-contrast accessibility mode.
    HighContrast,
}

/// Configuration storage root (`Local` user profile or `OneDrive` synced folder).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DataLocation {
    /// `%USERPROFILE%\.GestureSignV2` (or `~/.GestureSignV2` on POSIX tests).
    #[default]
    Local,
    /// OneDrive `Apps\GestureSign V2`.
    OneDrive,
}

/// Complete user configuration for GestureSign V2 (Rust + GPUI).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    /// Master toggle for gesture recognition.
    #[serde(default = "default_true")]
    pub recognition_enabled: bool,
    /// Visual trail stroke color (`#RRGGBBAA` hex).
    #[serde(default = "default_trail_color")]
    pub visual_feedback_color: String,
    /// Visual trail stroke width in logical px (`1..=32`).
    #[serde(default = "default_trail_width")]
    pub visual_feedback_width: f32,
    /// Draw the pointer path during a gesture, independently of the action hint.
    #[serde(default = "default_true")]
    pub show_mouse_trail: bool,
    /// Display the recognized gesture and action during capture.
    #[serde(default = "default_true")]
    pub show_gesture_action_hint: bool,
    /// Minimum Euclidean pixel delta before appending a captured sample.
    #[serde(default = "default_min_dist")]
    pub minimum_point_distance: i32,
    /// Minimum drag distance (px) before a mouse hold becomes a gesture instead of a normal click.
    #[serde(default = "default_drag_threshold")]
    pub mouse_drag_threshold: i32,
    /// Enable mouse rocker gestures (e.g., hold Right button + Left click = Back).
    #[serde(default = "default_true")]
    pub mouse_rocker_enabled: bool,
    /// Enable holding mouse gesture button + wheel up/down to switch browser tabs / adjust volume.
    #[serde(default = "default_true")]
    pub mouse_wheel_tab_switch: bool,
    /// Allow hold-trigger + wheel to adjust system volume outside browsers.
    #[serde(default)]
    pub mouse_wheel_volume_global: bool,
    /// Automatically pass triggers through when the target owns the pointer or runs borderless fullscreen.
    #[serde(default = "default_true")]
    pub smart_passthrough: bool,
    /// Hold-still delay (ms) after which dragging hands the native press to the target app (`0` disables).
    #[serde(default = "default_hold_passthrough_ms")]
    pub mouse_hold_passthrough_ms: u32,
    /// Order multi-finger strokes by start `(x, y)` globally.
    #[serde(default)]
    pub is_order_by_location: bool,
    /// Mouse button used to initiate mouse gesture drawing.
    #[serde(default = "default_mouse_button")]
    pub mouse_gesture_button: MouseButton,
    /// Touchscreen edge deadzone percentage (`0..=20`).
    #[serde(default)]
    pub touchscreen_edge_exclusion_pct: u8,
    /// Normalized touchpad edge width (`0.02..=0.25`).
    #[serde(default = "default_edge_width")]
    pub touchpad_edge_width: f64,
    /// Suppress gestures when a fullscreen app is active.
    #[serde(default)]
    pub ignore_fullscreen: bool,
    /// Suppress gestures during fullscreen video playback.
    #[serde(default)]
    pub ignore_fullscreen_video: bool,
    /// Prefer Windows precision touchpad gestures over GestureSign where conflicting.
    #[serde(default)]
    pub prefer_system_touchpad: bool,
    /// Prefer Microsoft Edge built-in mouse gestures.
    #[serde(default)]
    pub prefer_edge_gestures: bool,
    /// Enable TouchPad TipTap recognizer (optional, off by default for mouse-first workflow).
    #[serde(default)]
    pub tip_tap_enabled: bool,
    /// Enable 4-edge click/swipe recognizer (optional, off by default for mouse-first workflow).
    #[serde(default)]
    pub edge_interactions_enabled: bool,
    /// Accessibility: enlarged UI controls and hit targets.
    #[serde(default)]
    pub accessibility_large_controls: bool,
    /// Accessibility: render numeric sequence badges on gesture strokes.
    #[serde(default)]
    pub accessibility_trail_numbers: bool,
    /// BCP-47 UI locale code (e.g. `zh-CN`, `en-US`, `ar-SA`).
    #[serde(default = "default_lang")]
    pub language: String,
    /// Visual theme mode.
    #[serde(default)]
    pub theme_mode: ThemeMode,
    /// Storage location preference.
    #[serde(default)]
    pub data_location: DataLocation,
    /// Hide titlebar & window chrome when Windows Xbox full-screen mode is active.
    #[serde(default = "default_true")]
    pub xbox_big_screen_mode: bool,
    /// Background intent sample collection.
    #[serde(default)]
    pub intent_background_learning: bool,
    /// AI intent veto for ambiguous two-finger scrolls.
    #[serde(default)]
    pub intent_ai_veto: bool,
    /// Quick-actions radial menu global hotkey.
    #[serde(default = "default_quick_hotkey")]
    pub quick_actions_hotkey: String,
    /// Run daemon on Windows login.
    #[serde(default)]
    pub run_at_startup: bool,
    /// Schema migration counter for non-destructive default action additions.
    #[serde(default)]
    pub defaults_version: u32,
}

const fn default_true() -> bool {
    true
}
fn default_trail_color() -> String {
    "#00BFFFDD".into()
}
const fn default_trail_width() -> f32 {
    9.0
}
const fn default_min_dist() -> i32 {
    10
}
const fn default_drag_threshold() -> i32 {
    8
}
const fn default_hold_passthrough_ms() -> u32 {
    600
}
const fn default_mouse_button() -> MouseButton {
    MouseButton::Right
}
const fn default_edge_width() -> f64 {
    0.08
}
fn default_lang() -> String {
    "zh-CN".into()
}
fn default_quick_hotkey() -> String {
    "Ctrl+Alt+Space".into()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            recognition_enabled: true,
            visual_feedback_color: default_trail_color(),
            visual_feedback_width: default_trail_width(),
            show_mouse_trail: true,
            show_gesture_action_hint: true,
            minimum_point_distance: default_min_dist(),
            mouse_drag_threshold: default_drag_threshold(),
            mouse_rocker_enabled: true,
            mouse_wheel_tab_switch: true,
            mouse_wheel_volume_global: false,
            smart_passthrough: true,
            mouse_hold_passthrough_ms: default_hold_passthrough_ms(),
            is_order_by_location: false,
            mouse_gesture_button: default_mouse_button(),
            touchscreen_edge_exclusion_pct: 0,
            touchpad_edge_width: default_edge_width(),
            ignore_fullscreen: false,
            ignore_fullscreen_video: false,
            prefer_system_touchpad: false,
            prefer_edge_gestures: false,
            tip_tap_enabled: false,
            edge_interactions_enabled: false,
            accessibility_large_controls: false,
            accessibility_trail_numbers: false,
            language: default_lang(),
            theme_mode: ThemeMode::Light,
            data_location: DataLocation::Local,
            xbox_big_screen_mode: true,
            intent_background_learning: false,
            intent_ai_veto: false,
            quick_actions_hotkey: default_quick_hotkey(),
            run_at_startup: false,
            defaults_version: 3,
        }
    }
}

impl AppConfig {
    /// Resolves the shared configuration folder (`%USERPROFILE%\.GestureSignV2` or OneDrive).
    #[must_use]
    pub fn resolve_data_dir(location: DataLocation) -> PathBuf {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        if location == DataLocation::OneDrive
            && let Some(od) = std::env::var_os("OneDrive")
        {
            return PathBuf::from(od).join("Apps").join("GestureSign V2");
        }
        home.join(".GestureSignV2")
    }

    /// Clamps loaded settings to valid finite bounds so corrupt config files cannot break runtime invariants.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if !self.visual_feedback_width.is_finite() {
            self.visual_feedback_width = default_trail_width();
        }
        self.visual_feedback_width = self.visual_feedback_width.clamp(1.0, 32.0);
        self.minimum_point_distance = self.minimum_point_distance.clamp(1, 200);
        self.mouse_drag_threshold = self.mouse_drag_threshold.clamp(3, 40);
        if self.mouse_hold_passthrough_ms != 0 {
            self.mouse_hold_passthrough_ms = self.mouse_hold_passthrough_ms.clamp(200, 5000);
        }
        self.touchscreen_edge_exclusion_pct = self.touchscreen_edge_exclusion_pct.min(20);
        if !self.touchpad_edge_width.is_finite() {
            self.touchpad_edge_width = default_edge_width();
        }
        self.touchpad_edge_width = self.touchpad_edge_width.clamp(0.02, 0.25);
        self
    }

    /// Loads `GestureSign.rs.json` (or defaults if missing).
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let parsed: Self =
            serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;
        Ok(parsed.sanitized())
    }

    /// Atomically saves configuration via write-temp-rename to prevent `0x80070497` / partial writes.
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| format!("serialize: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("write {}: {e}", tmp.display()))?;
        fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))
    }
}
