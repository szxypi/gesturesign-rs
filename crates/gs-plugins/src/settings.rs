//! Typed plugin settings structs, parsers, and virtual-key helpers.

use crate::catalog::PluginKind;
use gs_core::CommandSpec;
use serde::{Deserialize, Serialize};

/// Settings for [`PluginKind::HotKey`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotKeySettings {
    /// Win key modifier.
    #[serde(rename = "Windows", default)]
    pub windows: bool,
    /// Ctrl modifier.
    #[serde(rename = "Control", default)]
    pub control: bool,
    /// Shift modifier.
    #[serde(rename = "Shift", default)]
    pub shift: bool,
    /// Alt modifier.
    #[serde(rename = "Alt", default)]
    pub alt: bool,
    /// Win32 Virtual-Key codes.
    #[serde(rename = "KeyCode", default)]
    pub key_codes: Vec<u16>,
    /// Use legacy `keybd_event` instead of `SendInput`.
    #[serde(rename = "SendByKeybdEvent", default)]
    pub send_by_keybd_event: bool,
}

impl HotKeySettings {
    /// Formats a human-readable shortcut summary (e.g. `Ctrl+Alt+S`).
    #[must_use]
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.windows {
            parts.push("Win".to_string());
        }
        if self.control {
            parts.push("Ctrl".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        for &vk in &self.key_codes {
            parts.push(vk_name(vk));
        }
        if parts.is_empty() {
            "None".into()
        } else {
            parts.join("+")
        }
    }

    /// Parses a `+`-separated shortcut expression such as `"Ctrl+Shift+T"` or `"Win+D"`.
    #[must_use]
    pub fn parse_shortcut(spec: &str) -> Self {
        let mut out = Self::default();
        for token in spec.split('+').map(str::trim).filter(|s| !s.is_empty()) {
            match token.to_ascii_lowercase().as_str() {
                "win" | "windows" | "super" => out.windows = true,
                "ctrl" | "control" => out.control = true,
                "shift" => out.shift = true,
                "alt" => out.alt = true,
                other => {
                    if let Some(vk) = parse_vk_token(other) {
                        out.key_codes.push(vk);
                    }
                }
            }
        }
        out
    }
}

/// Volume adjustment operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VolumeMethod {
    /// Increase volume by `percent`.
    #[default]
    VolumeUp = 0,
    /// Decrease volume by `percent`.
    VolumeDown = 1,
    /// Toggle mute state.
    Mute = 2,
    /// Set absolute volume percentage.
    Set = 3,
}

/// Settings for [`PluginKind::Volume`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VolumeSettings {
    /// Operation code (`0=Up, 1=Down, 2=Mute, 3=Set`).
    #[serde(rename = "Method", default)]
    pub method: i32,
    /// Percentage step or target (`0..=100`).
    #[serde(rename = "Percent", default = "default_step")]
    pub percent: i32,
}

/// Settings for [`PluginKind::ScreenBrightness`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BrightnessSettings {
    /// Operation code (`0=Up, 1=Down, 2=Set`).
    #[serde(rename = "Method", default)]
    pub method: i32,
    /// Percentage delta or target (`0..=100`).
    #[serde(rename = "Percent", default = "default_step")]
    pub percent: i32,
}

const fn default_step() -> i32 {
    10
}

/// Supported script runners for [`PluginKind::RunCommand`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScriptEngine {
    /// Direct shell command (`cmd /C`).
    #[default]
    CommandLine,
    /// Windows PowerShell / `pwsh`.
    PowerShell,
    /// Batch script (`.bat` / `.cmd`).
    Batch,
    /// Python script (`.py`).
    Python,
    /// AutoHotkey script (`.ahk`).
    AutoHotkey,
}

/// Settings for [`PluginKind::RunCommand`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCommandSettings {
    /// Executable, command line, or script path.
    #[serde(rename = "Command", default)]
    pub command: String,
    /// Optional command arguments.
    #[serde(rename = "Arguments", default)]
    pub arguments: String,
    /// Hide console window when executing.
    #[serde(rename = "RunHidden", default = "default_hidden")]
    pub run_hidden: bool,
    /// Script engine inferred or chosen.
    #[serde(default)]
    pub engine: ScriptEngine,
}

const fn default_hidden() -> bool {
    true
}

/// Settings for [`PluginKind::LaunchApp`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchAppSettings {
    /// Path or URI to launch.
    #[serde(rename = "Path", default)]
    pub path: String,
    /// Optional arguments.
    #[serde(rename = "Arguments", default)]
    pub arguments: String,
    /// Activate an already-running visible top-level window of this executable instead of spawning a duplicate.
    #[serde(rename = "ActivateIfRunning", default)]
    pub activate_if_running: bool,
}

/// Mouse action operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MouseActionKind {
    /// Left click.
    #[default]
    LeftClick,
    /// Right click.
    RightClick,
    /// Middle click.
    MiddleClick,
    /// Double left click.
    DoubleClick,
    /// Scroll wheel up.
    WheelUp,
    /// Scroll wheel down.
    WheelDown,
}

/// Settings for [`PluginKind::MouseActions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MouseActionSettings {
    /// Operation to synthesize.
    #[serde(default)]
    pub kind: MouseActionKind,
    /// Scroll wheel delta notches.
    #[serde(default = "default_wheel")]
    pub wheel_delta: i32,
}

const fn default_wheel() -> i32 {
    120
}

/// Settings for [`PluginKind::Delay`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DelaySettings {
    /// Delay duration in milliseconds.
    #[serde(rename = "Milliseconds", default = "default_delay_ms")]
    pub milliseconds: u64,
}

const fn default_delay_ms() -> u64 {
    200
}

/// Parses `CommandSpec.command_settings` into JSON `T` or returns `T::default()`.
#[must_use]
pub fn parse_settings<T: for<'de> Deserialize<'de> + Default>(spec: &CommandSpec) -> T {
    if spec.command_settings.trim().is_empty() {
        return T::default();
    }
    serde_json::from_str(&spec.command_settings).unwrap_or_default()
}

/// Suppresses `PluginKind` unused import warning when only referenced in docs.
const _: Option<PluginKind> = None;

fn vk_name(vk: u16) -> String {
    match vk {
        8 => "Backspace".into(),
        9 => "Tab".into(),
        13 => "Enter".into(),
        19 => "Pause".into(),
        27 => "Esc".into(),
        32 => "Space".into(),
        33 => "PageUp".into(),
        34 => "PageDown".into(),
        35 => "End".into(),
        36 => "Home".into(),
        37 => "Left".into(),
        38 => "Up".into(),
        39 => "Right".into(),
        40 => "Down".into(),
        44 => "PrintScreen".into(),
        45 => "Insert".into(),
        46 => "Delete".into(),
        48..=57 | 65..=90 => ((vk as u8) as char).to_string(),
        112..=135 => format!("F{}", vk - 111),
        166 => "BrowserBack".into(),
        167 => "BrowserForward".into(),
        173 => "VolumeMute".into(),
        174 => "VolumeDown".into(),
        175 => "VolumeUp".into(),
        179 => "MediaPlayPause".into(),
        186 => ";".into(),
        187 => "=".into(),
        188 => ",".into(),
        189 => "-".into(),
        190 => ".".into(),
        191 => "/".into(),
        192 => "`".into(),
        219 => "[".into(),
        220 => "\\".into(),
        221 => "]".into(),
        222 => "'".into(),
        _ => format!("VK_{vk}"),
    }
}

fn parse_vk_token(lower: &str) -> Option<u16> {
    if lower.len() == 1 {
        let ch = lower.as_bytes()[0];
        let upper = ch.to_ascii_uppercase();
        if upper.is_ascii_alphanumeric() {
            return Some(u16::from(upper));
        }
        return match ch {
            b';' => Some(186),
            b'=' => Some(187),
            b',' => Some(188),
            b'-' => Some(189),
            b'.' => Some(190),
            b'/' => Some(191),
            b'`' => Some(192),
            b'[' => Some(219),
            b'\\' => Some(220),
            b']' => Some(221),
            b'\'' => Some(222),
            _ => None,
        };
    }
    if let Some(num) = lower.strip_prefix('f').and_then(|s| s.parse::<u16>().ok())
        && (1..=24).contains(&num)
    {
        return Some(111 + num);
    }
    match lower {
        "backspace" | "back" => Some(8),
        "tab" => Some(9),
        "enter" | "return" => Some(13),
        "pause" => Some(19),
        "esc" | "escape" => Some(27),
        "space" => Some(32),
        "pageup" | "pgup" => Some(33),
        "pagedown" | "pgdn" => Some(34),
        "end" => Some(35),
        "home" => Some(36),
        "left" => Some(37),
        "up" => Some(38),
        "right" => Some(39),
        "down" => Some(40),
        "printscreen" | "prtsc" => Some(44),
        "insert" | "ins" => Some(45),
        "del" | "delete" => Some(46),
        "browserback" => Some(166),
        "browserforward" => Some(167),
        "volumemute" => Some(173),
        "volumedown" => Some(174),
        "volumeup" => Some(175),
        "mediaplaypause" => Some(179),
        "plus" => Some(187),
        "minus" => Some(189),
        _ => None,
    }
}
