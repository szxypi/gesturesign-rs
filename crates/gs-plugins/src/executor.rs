//! Command chain executor decoupled from Win32 side effects via [`PlatformActuator`].

use crate::catalog::{
    BrightnessSettings, DelaySettings, HotKeySettings, LaunchAppSettings, MouseActionSettings,
    PluginKind, RunCommandSettings, ScriptEngine, VolumeMethod, VolumeSettings, parse_settings,
};
use gs_core::{Action, WindowContext};
use std::thread;
use std::time::Duration;

/// Runtime context supplied when executing an [`Action`].
#[derive(Debug, Clone, Default)]
pub struct CommandContext {
    /// Target window where gesture occurred.
    pub target_window: WindowContext,
    /// Captured screen point `(x, y)` where gesture started.
    pub start_point: (i32, i32),
    /// Whether the gesture came from a browser context.
    pub is_browser: bool,
}

/// Summary of executing an action's command sequence.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExecutionReport {
    /// Number of enabled commands executed.
    pub executed_steps: usize,
    /// Errors encountered while running steps.
    pub errors: Vec<String>,
}

/// Platform abstraction implemented by `gs-win32` (and mocked in unit tests).
pub trait PlatformActuator {
    /// Sends a keyboard shortcut combination.
    fn send_hotkey(&self, settings: &HotKeySettings) -> Result<(), String>;
    /// Scrolls the region at the gesture origin to the edge specified by Home or End.
    fn scroll_page_at(&self, _point: (i32, i32), key: &HotKeySettings) -> Result<(), String> {
        self.send_hotkey(key)
    }
    /// Types a Unicode string via `SendInput`.
    fn send_text(&self, text: &str) -> Result<(), String>;
    /// Performs a mouse action at `point`.
    fn send_mouse(&self, settings: &MouseActionSettings, point: (i32, i32)) -> Result<(), String>;
    /// Launches an executable, file, or URI.
    fn launch_path(&self, path: &str, args: &str) -> Result<(), String>;
    /// Activates an existing visible window for `path` if running, otherwise launches it.
    fn activate_or_launch(&self, path: &str, args: &str) -> Result<(), String> {
        self.launch_path(path, args)
    }
    /// Runs a command or script (`PowerShell`, `Batch`, `Python`, `AutoHotkey`).
    fn run_script(&self, settings: &RunCommandSettings) -> Result<(), String>;
    /// Opens the default web browser.
    fn open_default_browser(&self) -> Result<(), String>;
    /// Adjusts system master volume (`Up`, `Down`, `Mute`, `Set`).
    fn adjust_volume(&self, method: VolumeMethod, percent: i32) -> Result<(), String>;
    /// Adjusts monitor brightness (`delta_or_target`).
    fn adjust_brightness(&self, method: i32, percent: i32) -> Result<(), String>;
    /// Sends a media transport virtual key (`Play`, `Pause`, `PlayPause`, `Next`, `Prev`, `Fwd`, `Back`).
    fn media_command(&self, kind: PluginKind) -> Result<(), String>;
    /// Controls active window (`Activate`, `Minimize`, `MaximizeRestore`, `Topmost`, `NextApp`, `PrevApp`).
    fn window_command(&self, kind: PluginKind) -> Result<(), String>;
    /// Optionally focuses the root window at `point` before executing target-window hotkeys.
    fn focus_window_at(&self, _point: (i32, i32)) -> Result<(), String> {
        Ok(())
    }
    /// Executes `SmartClose` (tab close on browsers, `Alt+F4` otherwise) or `SmartNewTab`.
    fn smart_browser_or_window(&self, kind: PluginKind, is_browser: bool) -> Result<(), String>;
    /// Shows a system notification banner.
    fn notify(&self, title: &str, message: &str) -> Result<(), String>;
    /// Toggles the Windows Touch Keyboard (`TabTip`).
    fn toggle_touch_keyboard(&self) -> Result<(), String>;
    /// Toggles or pauses gesture recognition in the daemon.
    fn toggle_recognition(&self, temporary: bool) -> Result<(), String>;
}

/// Executes every enabled command in `action` sequentially using `actuator`.
///
/// # Examples
///
/// ```
/// use gs_core::{Action, CommandSpec};
/// use gs_plugins::catalog::{HotKeySettings, MouseActionSettings, RunCommandSettings, VolumeMethod};
/// use gs_plugins::{CommandContext, PlatformActuator, execute_command_chain};
/// use gs_plugins::PluginKind;
/// use std::sync::atomic::{AtomicUsize, Ordering};
///
/// struct MockActuator(AtomicUsize);
/// impl PlatformActuator for MockActuator {
///     fn send_hotkey(&self, _: &HotKeySettings) -> Result<(), String> { self.0.fetch_add(1, Ordering::SeqCst); Ok(()) }
///     fn send_text(&self, _: &str) -> Result<(), String> { Ok(()) }
///     fn send_mouse(&self, _: &MouseActionSettings, _: (i32, i32)) -> Result<(), String> { Ok(()) }
///     fn launch_path(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
///     fn run_script(&self, _: &RunCommandSettings) -> Result<(), String> { Ok(()) }
///     fn open_default_browser(&self) -> Result<(), String> { Ok(()) }
///     fn adjust_volume(&self, _: VolumeMethod, _: i32) -> Result<(), String> { Ok(()) }
///     fn adjust_brightness(&self, _: i32, _: i32) -> Result<(), String> { Ok(()) }
///     fn media_command(&self, _: PluginKind) -> Result<(), String> { Ok(()) }
///     fn window_command(&self, _: PluginKind) -> Result<(), String> { Ok(()) }
///     fn smart_browser_or_window(&self, _: PluginKind, _: bool) -> Result<(), String> { Ok(()) }
///     fn notify(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
///     fn toggle_touch_keyboard(&self) -> Result<(), String> { Ok(()) }
///     fn toggle_recognition(&self, _: bool) -> Result<(), String> { Ok(()) }
/// }
///
/// let act = MockActuator(AtomicUsize::new(0));
/// let action = Action {
///     name: "Copy".into(),
///     gesture_name: "L".into(),
///     condition: String::new(),
///     is_enabled: true,
///     activate_window: None,
///     commands: vec![CommandSpec {
///         name: "Ctrl+C".into(),
///         plugin_class: "GestureSign.CorePlugins.HotKey.HotKeyPlugin".into(),
///         plugin_filename: String::new(),
///         command_settings: r#"{"Control":true,"KeyCode":[67]}"#.into(),
///         is_enabled: true,
///     }],
///     continuous_gesture: None,
///     ignored_devices: 0,
/// };
/// let report = execute_command_chain(&action, &CommandContext::default(), &act);
/// assert_eq!(report.executed_steps, 1);
/// assert_eq!(act.0.load(Ordering::SeqCst), 1);
/// ```
pub fn execute_command_chain(
    action: &Action,
    ctx: &CommandContext,
    actuator: &dyn PlatformActuator,
) -> ExecutionReport {
    let mut report = ExecutionReport::default();
    if !action.is_enabled {
        return report;
    }

    if action.activate_window != Some(false)
        && (!ctx.target_window.executable.is_empty()
            || gs_core::app::is_desktop_surface(&ctx.target_window.class_name, ""))
        && action.commands.iter().any(|c| {
            c.is_enabled
                && matches!(
                    PluginKind::from_class_name(&c.plugin_class),
                    PluginKind::HotKey
                        | PluginKind::KeyDownKeyUp
                        | PluginKind::SendKeystrokes
                        | PluginKind::SmartClose
                        | PluginKind::SmartNewTab
                        | PluginKind::Minimize
                        | PluginKind::MaximizeRestore
                        | PluginKind::ToggleWindowTopmost
                        | PluginKind::ActivateWindow
                )
        })
        && let Err(err) = actuator.focus_window_at(ctx.start_point)
    {
        report.errors.push(err);
        return report;
    }

    for cmd in &action.commands {
        if !cmd.is_enabled {
            continue;
        }
        let kind = PluginKind::from_class_name(&cmd.plugin_class);
        let res = match kind {
            PluginKind::HotKey | PluginKind::KeyDownKeyUp => {
                let s: HotKeySettings = parse_settings(cmd);
                if kind == PluginKind::HotKey && is_chrome_scroll_preset(action, ctx, &s) {
                    actuator.scroll_page_at(ctx.start_point, &s)
                } else {
                    actuator.send_hotkey(&s)
                }
            }
            PluginKind::SendKeystrokes => actuator.send_text(&cmd.command_settings),
            PluginKind::MouseActions => {
                let s: MouseActionSettings = parse_settings(cmd);
                actuator.send_mouse(&s, ctx.start_point)
            }
            PluginKind::LaunchApp | PluginKind::OpenFile => {
                let s: LaunchAppSettings = parse_settings(cmd);
                let raw = cmd.command_settings.trim();
                let target = if s.path.is_empty() && !raw.starts_with('{') {
                    raw.to_string()
                } else {
                    s.path
                };
                if target.trim().is_empty() {
                    Err("未设置启动路径或网址".into())
                } else if s.activate_if_running {
                    actuator.activate_or_launch(&target, &s.arguments)
                } else {
                    actuator.launch_path(&target, &s.arguments)
                }
            }
            PluginKind::DefaultBrowser => actuator.open_default_browser(),
            PluginKind::RunCommand => {
                let mut s: RunCommandSettings = parse_settings(cmd);
                let raw = cmd.command_settings.trim();
                if s.command.is_empty() && !raw.starts_with('{') {
                    s.command = raw.to_string();
                }
                if s.command.trim().is_empty() {
                    Err("未设置要执行的命令或脚本路径".into())
                } else {
                    if s.engine == ScriptEngine::CommandLine {
                        s.engine = infer_script_engine(&s.command);
                    }
                    actuator.run_script(&s)
                }
            }
            PluginKind::Volume => {
                let s: VolumeSettings = parse_settings(cmd);
                let method = match s.method {
                    1 => VolumeMethod::VolumeDown,
                    2 => VolumeMethod::Mute,
                    3 => VolumeMethod::Set,
                    _ => VolumeMethod::VolumeUp,
                };
                actuator.adjust_volume(method, s.percent)
            }
            PluginKind::ScreenBrightness => {
                let s: BrightnessSettings = parse_settings(cmd);
                actuator.adjust_brightness(s.method, s.percent)
            }
            PluginKind::MediaPlay
            | PluginKind::MediaPause
            | PluginKind::MediaPlayPause
            | PluginKind::MediaNext
            | PluginKind::MediaPrevious
            | PluginKind::MediaForward
            | PluginKind::MediaBackward => actuator.media_command(kind),
            PluginKind::ActivateWindow
            | PluginKind::Minimize
            | PluginKind::MaximizeRestore
            | PluginKind::ToggleWindowTopmost
            | PluginKind::NextApplication
            | PluginKind::PreviousApplication => actuator.window_command(kind),
            PluginKind::SmartClose | PluginKind::SmartNewTab => {
                actuator.smart_browser_or_window(kind, ctx.is_browser)
            }
            PluginKind::Delay => {
                let s: DelaySettings = parse_settings(cmd);
                thread::sleep(Duration::from_millis(s.milliseconds.min(10_000)));
                Ok(())
            }
            PluginKind::Notifier => actuator.notify(&action.name, &cmd.command_settings),
            PluginKind::TouchKeyboard => actuator.toggle_touch_keyboard(),
            PluginKind::TemporarilyDisable => actuator.toggle_recognition(true),
            PluginKind::ToggleDisableGestures => actuator.toggle_recognition(false),
            PluginKind::ClipboardMatch
            | PluginKind::TextCopyer
            | PluginKind::SendMessage
            | PluginKind::Steps
            | PluginKind::LibraryAction
            | PluginKind::Unknown => Ok(()),
        };

        report.executed_steps += 1;
        if let Err(err) = res {
            report.errors.push(format!("{}: {err}", cmd.name));
        }
    }
    report
}

// Existing .gsa files store the two scroll presets as plain navigation keys.
fn is_chrome_scroll_preset(action: &Action, ctx: &CommandContext, key: &HotKeySettings) -> bool {
    let exe = &ctx.target_window.executable;
    (exe.eq_ignore_ascii_case("chrome.exe") || exe.eq_ignore_ascii_case("chromium.exe"))
        && action.activate_window != Some(false)
        && action.commands.len() == 1
        && !key.control && !key.shift && !key.windows && !key.alt && !key.send_by_keybd_event
        && matches!(
            (action.name.as_str(), action.gesture_name.as_str(), key.key_codes.as_slice()),
            ("滚动到页面顶部", "上滑", [0x24]) | ("滚动到页面底部", "下滑", [0x23])
        )
}

fn infer_script_engine(path: &str) -> ScriptEngine {
    let lower = path.trim().to_ascii_lowercase();
    if lower.ends_with(".ps1") {
        ScriptEngine::PowerShell
    } else if lower.ends_with(".py") {
        ScriptEngine::Python
    } else if lower.ends_with(".ahk") {
        ScriptEngine::AutoHotkey
    } else if lower.ends_with(".bat") || lower.ends_with(".cmd") {
        ScriptEngine::Batch
    } else {
        ScriptEngine::CommandLine
    }
}
