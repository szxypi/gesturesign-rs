//! Application rules, actions, commands, continuous gestures, and `.gsa` persistence.

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// How a window is matched against an [`AppRule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchUsing {
    /// Match by Win32 window class name.
    WindowClass = 0,
    /// Match by window title text.
    WindowTitle = 1,
    /// Match by process executable name.
    #[default]
    Executable = 2,
    /// Match both title and executable.
    TitleAndExecutable = 3,
    /// Matches every window (Global actions).
    All = 4,
}

impl MatchUsing {
    /// Converts from legacy integer discriminant.
    #[must_use]
    pub const fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::WindowClass,
            1 => Self::WindowTitle,
            3 => Self::TitleAndExecutable,
            4 => Self::All,
            _ => Self::Executable,
        }
    }
}

/// Device class bitmask (`Mouse`, `TouchPad`, `TouchScreen`, `Pen`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeviceFlags(pub u32);

impl DeviceFlags {
    /// No device.
    pub const NONE: Self = Self(0);
    /// TouchScreen digitizer.
    pub const TOUCH_SCREEN: Self = Self(1 << 0);
    /// Precision TouchPad.
    pub const TOUCH_PAD: Self = Self(1 << 1);
    /// Pen / Stylus.
    pub const PEN: Self = Self(1 << 2);
    /// Mouse pointer.
    pub const MOUSE: Self = Self(1 << 3);

    /// True if `self` shares any flag with `other`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

/// Mouse button used for gesture drawing or mouse hotkey triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MouseButton {
    /// Any / unspecified mouse button.
    #[default]
    None = 0,
    /// Left button.
    Left = 0x0201,
    /// Right button.
    Right = 0x0204,
    /// Middle wheel button.
    Middle = 0x0207,
    /// XButton1 (Back).
    XButton1 = 0x020B,
    /// XButton2 (Forward).
    XButton2 = 0x020C,
}

/// Continuous gesture directional specification (e.g. two-finger scroll/zoom).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContinuousGesture {
    /// Contact finger count (`1..=5`).
    #[serde(rename = "ContactCount")]
    pub contact_count: usize,
    /// Direction bitmask (`1=Left, 2=Right, 4=Up, 8=Down`).
    #[serde(rename = "Gesture")]
    pub gesture_mask: u32,
}

/// A serialized plugin command inside an [`Action`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSpec {
    /// Display name of the step.
    #[serde(rename = "Name", default)]
    pub name: String,
    /// Fully qualified plugin class name (compatible with `GestureSign.CorePlugins.*`).
    #[serde(rename = "PluginClass", default)]
    pub plugin_class: String,
    /// Legacy plugin assembly filename.
    #[serde(rename = "PluginFilename", default)]
    pub plugin_filename: String,
    /// JSON settings string consumed by the plugin.
    #[serde(rename = "CommandSettings", default)]
    pub command_settings: String,
    /// Whether this step executes when the action triggers.
    #[serde(rename = "IsEnabled", default = "default_true")]
    pub is_enabled: bool,
}

const fn default_true() -> bool {
    true
}

/// An action binding a gesture/hotkey/continuous trigger to a command sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    /// Action display name.
    #[serde(rename = "Name", default)]
    pub name: String,
    /// Bound gesture template name (or `TouchPadTipTap.*`, `TouchPadEdge.*`).
    #[serde(rename = "GestureName", default)]
    pub gesture_name: String,
    /// Optional condition expression (e.g. window/modifier condition).
    #[serde(rename = "Condition", default)]
    pub condition: String,
    /// Whether the action is active.
    #[serde(rename = "IsEnabled", default = "default_true")]
    pub is_enabled: bool,
    /// Optional override to focus target window before running commands.
    #[serde(rename = "ActivateWindow", default)]
    pub activate_window: Option<bool>,
    /// Ordered sequence of commands.
    #[serde(rename = "Commands", default)]
    pub commands: Vec<CommandSpec>,
    /// Continuous gesture trigger if applicable.
    #[serde(rename = "ContinuousGesture", default)]
    pub continuous_gesture: Option<ContinuousGesture>,
    /// Devices ignored by this action (`DeviceFlags` bitmask).
    #[serde(rename = "IgnoredDevices", default)]
    pub ignored_devices: u32,
}

/// Category of an application rule (`Global`, `User`, or `Ignored`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTargetKind {
    /// Global fallback actions when no app-specific rule handles the gesture.
    Global,
    /// App-specific action group.
    User,
    /// Excluded application (gestures pass through untouched).
    Ignored,
}

/// Snapshot of the target window under the pointer or foreground focus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowContext {
    /// Process executable name (e.g. `msedge.exe` or `explorer.exe`).
    pub executable: String,
    /// Win32 window class name.
    pub class_name: String,
    /// Window title text.
    pub title: String,
    /// Whether the window occupies the full monitor bounds.
    pub is_fullscreen: bool,
}

/// Identifies the Windows desktop, including hosts whose process name is unavailable.
#[must_use]
pub fn is_desktop_surface(class_name: &str, executable: &str) -> bool {
    matches!(class_name, "Progman" | "WorkerW" | "SHELLDLL_DefView")
        && (executable.is_empty() || executable.eq_ignore_ascii_case("explorer.exe"))
}

fn contains_ascii_ci(haystack: &str, needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

/// Returns `true` when `exe` is a desktop web browser (excluding Office WebView2 host).
#[must_use]
pub fn is_browser_executable(exe: &str) -> bool {
    if contains_ascii_ci(exe, b"msedgewebview2") {
        return false;
    }
    let filename = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    filename.eq_ignore_ascii_case("arc.exe")
        || filename.eq_ignore_ascii_case("arc")
        || contains_ascii_ci(exe, b"chrome")
        || contains_ascii_ci(exe, b"chromium")
        || contains_ascii_ci(exe, b"msedge")
        || contains_ascii_ci(exe, b"firefox")
        || contains_ascii_ci(exe, b"brave")
        || contains_ascii_ci(exe, b"vivaldi")
        || contains_ascii_ci(exe, b"opera")
}

/// Application profile entry containing match criteria and associated actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppRule {
    /// Rule category (`Global`, `User`, `Ignored`).
    pub kind: AppTargetKind,
    /// Display name.
    pub name: String,
    /// Optional UI group label.
    pub group: String,
    /// Which field of [`WindowContext`] is matched.
    pub match_using: MatchUsing,
    /// Pattern string (plain or `|`-separated / regex).
    pub match_string: String,
    /// Whether `match_string` is evaluated as a regular expression.
    pub is_regex: bool,
    /// Whether this rule is active (used primarily by `Ignored` rules).
    pub is_enabled: bool,
    /// Minimum finger count required (`1..=5`).
    pub limit_number_of_fingers: usize,
    /// Touch block threshold.
    pub block_touch_input_threshold: usize,
    /// Configured actions for this application.
    pub actions: Vec<Action>,
}

impl AppRule {
    /// Returns a human-readable validation error if a `User` rule has an empty pattern or invalid regex.
    #[must_use]
    pub fn validate_match_pattern(&self) -> Option<String> {
        if self.kind != AppTargetKind::User {
            return None;
        }
        if self.match_string.trim().is_empty() {
            return Some("未填写匹配进程/窗口条件，该规则不会匹配任何应用".into());
        }
        if self.is_regex
            && let Err(err) = RegexBuilder::new(&self.match_string)
                .case_insensitive(true)
                .build()
        {
            return Some(format!("正则表达式无效：{err}"));
        }
        None
    }

    /// Evaluates whether this rule matches `win`.
    #[must_use]
    pub fn matches_window(&self, win: &WindowContext) -> bool {
        if self.kind == AppTargetKind::Global || self.match_using == MatchUsing::All {
            return true;
        }
        // Explorer also owns the desktop. Keep its folder shortcuts off the desktop,
        // while honoring exclusions and rules explicitly matching a desktop class/title.
        if self.kind == AppTargetKind::User
            && self.match_using == MatchUsing::Executable
            && is_desktop_surface(&win.class_name, &win.executable)
        {
            return false;
        }
        let target = match self.match_using {
            MatchUsing::WindowClass => win.class_name.as_str(),
            MatchUsing::WindowTitle => win.title.as_str(),
            MatchUsing::Executable => win.executable.as_str(),
            MatchUsing::TitleAndExecutable => {
                let combined = format!("{}|{}", win.title, win.executable);
                return match_pattern(&self.match_string, &combined, self.is_regex);
            }
            MatchUsing::All => return true,
        };
        match_pattern(&self.match_string, target, self.is_regex)
    }
}

thread_local! {
    static REGEX_CACHE: RefCell<HashMap<String, Option<Regex>>> = RefCell::new(HashMap::new());
}

fn match_pattern(pattern: &str, value: &str, is_regex: bool) -> bool {
    if pattern.is_empty() {
        return false;
    }
    if is_regex {
        return REGEX_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            if let Some(compiled) = cache.get(pattern) {
                return compiled.as_ref().is_some_and(|re| re.is_match(value));
            }
            let compiled = RegexBuilder::new(pattern).case_insensitive(true).build().ok();
            let matched = compiled.as_ref().is_some_and(|re| re.is_match(value));
            if cache.len() >= 512 {
                cache.clear();
            }
            cache.insert(pattern.to_string(), compiled);
            matched
        });
    }
    if pattern.bytes().any(|b| matches!(b, b';' | b',' | b'|')) {
        return pattern
            .split([';', ',', '|'])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .any(|part| match_single_plain_pattern(part, value));
    }
    match_single_plain_pattern(pattern.trim(), value)
}

fn match_single_plain_pattern(pattern: &str, value: &str) -> bool {
    if pattern.is_empty() {
        return false;
    }
    if value.eq_ignore_ascii_case(pattern) {
        return true;
    }
    let pb = pattern.as_bytes();
    let vb = value.as_bytes();
    if vb.len() == pb.len() + 4
        && vb[pb.len()..].eq_ignore_ascii_case(b".exe")
        && vb[..pb.len()].eq_ignore_ascii_case(pb)
    {
        return true;
    }
    pb.len() == vb.len() + 4
        && pb[vb.len()..].eq_ignore_ascii_case(b".exe")
        && pb[..vb.len()].eq_ignore_ascii_case(vb)
}

#[derive(Debug, Serialize, Deserialize)]
struct RawAppJson {
    #[serde(rename = "$type")]
    type_tag: String,
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Group", default)]
    group: String,
    #[serde(rename = "MatchUsing", default)]
    match_using: i32,
    #[serde(rename = "MatchString", default)]
    match_string: String,
    #[serde(rename = "IsRegEx", default)]
    is_regex: bool,
    #[serde(rename = "IsEnabled", default = "default_true")]
    is_enabled: bool,
    #[serde(rename = "LimitNumberOfFingers", default = "default_one")]
    limit_number_of_fingers: usize,
    #[serde(rename = "BlockTouchInputThreshold", default)]
    block_touch_input_threshold: usize,
    #[serde(rename = "Actions", default)]
    actions: Vec<Action>,
}

const fn default_one() -> usize {
    1
}

/// Manages application rules, ignored apps, and gesture-to-action resolution.
#[derive(Debug, Clone, Default)]
pub struct ApplicationManager {
    /// Ordered list of application profiles (`Global`, `User`, `Ignored`).
    pub rules: Vec<AppRule>,
}

impl ApplicationManager {
    /// Loads application rules from a GestureSign V2 `.gsa` JSON file.
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        Self::from_json_str(&text)
    }

    /// Parses `.gsa` JSON text (Newtonsoft `$type`-compatible).
    pub fn from_json_str(json: &str) -> Result<Self, String> {
        let raw: Vec<RawAppJson> =
            serde_json::from_str(json.trim_start_matches('\u{feff}'))
                .map_err(|e| format!("invalid .gsa JSON: {e}"))?;
        let rules = raw
            .into_iter()
            .map(|r| {
                let kind = if r.type_tag.contains("GlobalApp") {
                    AppTargetKind::Global
                } else if r.type_tag.contains("IgnoredApp") {
                    AppTargetKind::Ignored
                } else {
                    AppTargetKind::User
                };
                AppRule {
                    kind,
                    name: r.name,
                    group: r.group,
                    match_using: MatchUsing::from_i32(r.match_using),
                    match_string: r.match_string,
                    is_regex: r.is_regex,
                    is_enabled: r.is_enabled,
                    limit_number_of_fingers: r.limit_number_of_fingers.max(1),
                    block_touch_input_threshold: r.block_touch_input_threshold,
                    actions: r.actions,
                }
            })
            .collect();
        Ok(Self { rules })
    }

    /// Serializes rules back to `.gsa` JSON format compatible with GestureSign V2.
    pub fn to_json_string(&self) -> Result<String, String> {
        let raw: Vec<RawAppJson> = self
            .rules
            .iter()
            .map(|r| RawAppJson {
                type_tag: match r.kind {
                    AppTargetKind::Global => "GestureSign.Common.Applications.GlobalApp, GestureSign.Common".into(),
                    AppTargetKind::User => "GestureSign.Common.Applications.UserApp, GestureSign.Common".into(),
                    AppTargetKind::Ignored => "GestureSign.Common.Applications.IgnoredApp, GestureSign.Common".into(),
                },
                name: r.name.clone(),
                group: r.group.clone(),
                match_using: r.match_using as i32,
                match_string: r.match_string.clone(),
                is_regex: r.is_regex,
                is_enabled: r.is_enabled,
                limit_number_of_fingers: r.limit_number_of_fingers,
                block_touch_input_threshold: r.block_touch_input_threshold,
                actions: r.actions.clone(),
            })
            .collect();
        serde_json::to_string_pretty(&raw).map_err(|e| format!("failed to serialize .gsa JSON: {e}"))
    }

    /// Allocation-free window resolution writing rule indices into `out_indices`.
    /// Returns `Some(ignored_idx)` if an enabled `Ignored` rule matches `win`.
    pub fn resolve_indices_for_window(
        &self,
        win: &WindowContext,
        out_indices: &mut Vec<usize>,
    ) -> Option<usize> {
        out_indices.clear();
        let mut global_start = 0_usize;
        for (idx, rule) in self.rules.iter().enumerate() {
            if !rule.matches_window(win) {
                continue;
            }
            match rule.kind {
                AppTargetKind::Ignored if rule.is_enabled => return Some(idx),
                AppTargetKind::Ignored => {}
                AppTargetKind::User if !rule.is_enabled => {}
                AppTargetKind::User => {
                    out_indices.insert(global_start, idx);
                    global_start += 1;
                }
                AppTargetKind::Global => out_indices.push(idx),
            }
        }
        None
    }

    /// Returns matching rules for `win` (`User` rules before `Global` fallback, or `Ignored` if blocked).
    #[must_use]
    pub fn resolve_for_window(&self, win: &WindowContext) -> Vec<&AppRule> {
        let mut user = Vec::new();
        let mut global = Vec::new();
        for rule in &self.rules {
            if !rule.matches_window(win) {
                continue;
            }
            match rule.kind {
                AppTargetKind::Ignored if rule.is_enabled => return vec![rule],
                AppTargetKind::Ignored => {}
                AppTargetKind::User if !rule.is_enabled => {}
                AppTargetKind::User => user.push(rule),
                AppTargetKind::Global => global.push(rule),
            }
        }
        user.extend(global);
        user
    }

    /// Returns `true` if any enabled `Ignored` rule matches `win`.
    #[must_use]
    pub fn is_window_ignored(&self, win: &WindowContext) -> bool {
        self.rules
            .iter()
            .any(|rule| rule.kind == AppTargetKind::Ignored && rule.is_enabled && rule.matches_window(win))
    }

    /// Finds the highest-priority enabled [`Action`] bound to `gesture_name` for `win`.
    #[must_use]
    pub fn find_action(&self, win: &WindowContext, gesture_name: &str) -> Option<&Action> {
        let mut user_action: Option<&Action> = None;
        let mut global_action: Option<&Action> = None;
        for rule in &self.rules {
            if !rule.matches_window(win) {
                continue;
            }
            match rule.kind {
                AppTargetKind::Ignored if rule.is_enabled => return None,
                AppTargetKind::Ignored => {}
                AppTargetKind::User if !rule.is_enabled => {}
                AppTargetKind::User => {
                    if user_action.is_none() {
                        user_action = rule
                            .actions
                            .iter()
                            .find(|a| a.is_enabled && a.gesture_name.eq_ignore_ascii_case(gesture_name));
                    }
                }
                AppTargetKind::Global => {
                    if global_action.is_none() {
                        global_action = rule
                            .actions
                            .iter()
                            .find(|a| a.is_enabled && a.gesture_name.eq_ignore_ascii_case(gesture_name));
                    }
                }
            }
        }
        user_action.or(global_action)
    }
}
