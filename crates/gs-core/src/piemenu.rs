//! Radial Pie Menu model, Kando-compatible wedge angle arrangement, and themes.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Visual theme for the native GPUI radial menu overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PieTheme {
    /// Translucent dark slate ring with cyan selection accent.
    FluentDark,
    /// Crisp frosted light ring (default).
    #[default]
    FluentLight,
    /// High-contrast neon ring for dark desktops / handhelds.
    NeonGlass,
    /// Minimalist outline wedges.
    Minimalist,
}

/// Kind of action performed by a radial [`PieItem`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PieItemKind {
    /// Sends a keyboard shortcut (`Ctrl+C`, `Win+D`, etc.).
    #[default]
    Hotkey,
    /// Launches an executable or script.
    Command,
    /// Opens a URL or file path.
    Uri,
    /// Opens a nested radial submenu.
    Submenu,
    /// Types a macro text snippet.
    Macro,
    /// Copies text to clipboard or redirects to another action.
    Redirect,
}

/// Single item/wedge inside a radial [`PieMenu`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PieItem {
    /// Display label.
    pub name: String,
    /// Optional icon glyph or emoji.
    #[serde(default)]
    pub icon: String,
    /// Optional fixed angle in `[0, 360)` degrees; `None` lets [`PieLayout`] distribute evenly.
    #[serde(default)]
    pub angle: Option<f64>,
    /// Action type.
    #[serde(default)]
    pub kind: PieItemKind,
    /// Payload (hotkey string, command line, URI, or gesture target).
    #[serde(default)]
    pub data: String,
    /// Nested child items when `kind == PieItemKind::Submenu`.
    #[serde(default)]
    pub children: Vec<PieItem>,
}

/// A named radial menu bound to an optional global shortcut or gesture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PieMenu {
    /// Menu display name.
    pub name: String,
    /// Global activation shortcut (e.g. `Ctrl+Alt+Space`).
    #[serde(default)]
    pub shortcut: String,
    /// Optional condition expression (executable/title match).
    #[serde(default)]
    pub condition: String,
    /// Whether menu opens centered on screen or at cursor.
    #[serde(default)]
    pub centered: bool,
    /// Top-level radial items.
    #[serde(default)]
    pub items: Vec<PieItem>,
}

/// Persistent collection of configured radial menus (`RadialMenus.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadialMenuStore {
    /// Selected visual theme.
    #[serde(default)]
    pub theme: PieTheme,
    /// Outer menu ring radius in logical pixels.
    #[serde(default = "default_radius")]
    pub radius: f32,
    /// Configured menus.
    #[serde(default)]
    pub menus: Vec<PieMenu>,
}

const fn default_radius() -> f32 {
    148.0
}

impl Default for RadialMenuStore {
    fn default() -> Self {
        Self {
            theme: PieTheme::FluentLight,
            radius: default_radius(),
            menus: vec![PieMenu {
                name: "快捷轮盘".into(),
                shortcut: "Ctrl+Alt+Space".into(),
                condition: String::new(),
                centered: false,
                items: vec![
                    PieItem {
                        name: "复制".into(),
                        icon: "📋".into(),
                        angle: None,
                        kind: PieItemKind::Hotkey,
                        data: "Ctrl+C".into(),
                        children: Vec::new(),
                    },
                    PieItem {
                        name: "粘贴".into(),
                        icon: "📌".into(),
                        angle: None,
                        kind: PieItemKind::Hotkey,
                        data: "Ctrl+V".into(),
                        children: Vec::new(),
                    },
                    PieItem {
                        name: "浏览器".into(),
                        icon: "🌐".into(),
                        angle: None,
                        kind: PieItemKind::Uri,
                        data: "https://".into(),
                        children: Vec::new(),
                    },
                    PieItem {
                        name: "关闭标签页".into(),
                        icon: "✕".into(),
                        angle: None,
                        kind: PieItemKind::Hotkey,
                        data: "Ctrl+W".into(),
                        children: Vec::new(),
                    },
                    PieItem {
                        name: "截图".into(),
                        icon: "📷".into(),
                        angle: None,
                        kind: PieItemKind::Hotkey,
                        data: "Win+Shift+S".into(),
                        children: Vec::new(),
                    },
                    PieItem {
                        name: "任务视图".into(),
                        icon: "🪟".into(),
                        angle: None,
                        kind: PieItemKind::Hotkey,
                        data: "Win+Tab".into(),
                        children: Vec::new(),
                    },
                ],
            }],
        }
    }
}

impl RadialMenuStore {
    /// Loads radial menus from `path`, falling back to [`Default`] if missing.
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
    }

    /// Saves radial menus atomically via temp file + rename.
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

/// Radial item angle solver matching Kando's `computeItemAngles` (`PieLayout.cs`).
pub struct PieLayout;

impl PieLayout {
    /// Normalizes an angle in degrees to `[0.0, 360.0)`.
    #[inline]
    #[must_use]
    pub fn normalize(angle: f64) -> f64 {
        ((angle % 360.0) + 360.0) % 360.0
    }

    /// Shortest angular distance in `[0.0, 180.0]` degrees.
    #[inline]
    #[must_use]
    pub fn distance(a: f64, b: f64) -> f64 {
        (Self::normalize(a - b + 180.0) - 180.0).abs()
    }

    /// Computes final angles (in degrees) for `items`, reserving space for `parent_angle` if present.
    ///
    /// # Examples
    ///
    /// ```
    /// use gs_core::{PieItem, PieLayout};
    ///
    /// let items: Vec<PieItem> = (0..4)
    ///     .map(|i| PieItem { name: format!("Item {i}"), icon: String::new(), angle: None, kind: Default::default(), data: String::new(), children: vec![] })
    ///     .collect();
    /// let angles = PieLayout::arrange(&items, None);
    /// assert_eq!(angles, vec![0.0, 90.0, 180.0, 270.0]);
    /// ```
    #[must_use]
    pub fn arrange(items: &[PieItem], parent_angle: Option<f64>) -> Vec<f64> {
        let mut angles = vec![0.0_f64; items.len()];
        if items.is_empty() {
            return angles;
        }
        let mut anchors: Vec<(usize, f64)> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let Some(deg) = item.angle else {
                continue;
            };
            if !deg.is_finite() || deg < 0.0 {
                continue;
            }
            let mut angle = Self::normalize(deg);
            if let Some(parent) = parent_angle
                && Self::distance(angle, parent) < 0.0001
            {
                angle += 0.1;
            }
            if anchors.is_empty() || angle >= anchors[anchors.len() - 1].1 {
                anchors.push((i, angle));
            }
        }
        if anchors.is_empty() {
            let start = if let Some(parent) = parent_angle {
                (1..=items.len())
                    .map(|i| Self::normalize(parent + (i as f64) * 360.0 / ((items.len() + 1) as f64)))
                    .fold(f64::INFINITY, f64::min)
            } else {
                0.0
            };
            anchors.push((0, start));
        }

        let n = items.len();
        for anchor_idx in 0..anchors.len() {
            let (first_idx, first_angle) = anchors[anchor_idx];
            let (last_idx, mut last_angle) = anchors[(anchor_idx + 1) % anchors.len()];
            angles[first_idx] = Self::normalize(first_angle);
            if last_angle <= first_angle {
                last_angle += 360.0;
            }
            let count = (last_idx + n - first_idx - 1) % n;
            let parent = parent_angle.map(|v| first_angle + Self::normalize(v - first_angle));
            let mut reserve = parent.is_some_and(|p| p > first_angle && p < last_angle);
            let step = (last_angle - first_angle) / ((count + usize::from(reserve) + 1) as f64);
            let mut pos = 1_usize;
            let mut i = (first_idx + 1) % n;
            while i != last_idx {
                let mut angle = first_angle + step * (pos as f64);
                if reserve
                    && let Some(p) = parent
                    && angle + step / 2.0 > p
                {
                    angle += step;
                    pos += 1;
                    reserve = false;
                }
                angles[i] = Self::normalize(angle);
                pos += 1;
                i = (i + 1) % n;
            }
        }
        angles
    }
}
