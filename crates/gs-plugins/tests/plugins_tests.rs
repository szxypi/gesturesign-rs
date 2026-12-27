//! Tests for `gs-plugins` command catalog and sequential execution.

use gs_core::{Action, CommandSpec};
use gs_plugins::catalog::{
    HotKeySettings, MouseActionSettings, RunCommandSettings, VolumeMethod, parse_settings,
};
use gs_plugins::{CommandContext, PlatformActuator, PluginKind, execute_command_chain};
use std::sync::atomic::{AtomicUsize, Ordering};

struct MockActuator {
    calls: AtomicUsize,
}

impl PlatformActuator for MockActuator {
    fn send_hotkey(&self, _: &HotKeySettings) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn send_text(&self, _: &str) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn send_mouse(&self, _: &MouseActionSettings, _: (i32, i32)) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn launch_path(&self, _: &str, _: &str) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn run_script(&self, s: &RunCommandSettings) -> Result<(), String> {
        if s.command.contains("fail") {
            Err("boom".into())
        } else {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }
    fn open_default_browser(&self) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn adjust_volume(&self, _: VolumeMethod, _: i32) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn adjust_brightness(&self, _: i32, _: i32) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn media_command(&self, _: PluginKind) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn window_command(&self, _: PluginKind) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn smart_browser_or_window(&self, _: PluginKind, _: bool) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn notify(&self, _: &str, _: &str) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn toggle_touch_keyboard(&self) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn toggle_recognition(&self, _: bool) -> Result<(), String> { self.calls.fetch_add(1, Ordering::SeqCst); Ok(()) }
}

#[test]
fn plugin_kind_roundtrip_and_executor_all_variants() {
    for &(kind, _) in PluginKind::all_standard() {
        let cls = kind.legacy_class_name();
        assert_eq!(PluginKind::from_class_name(cls), kind);
    }
    assert_eq!(PluginKind::from_class_name("Custom.Unknown"), PluginKind::Unknown);
    assert_eq!(PluginKind::Unknown.legacy_class_name(), "Unknown");

    let spec = CommandSpec {
        name: "Save".into(),
        plugin_class: PluginKind::HotKey.legacy_class_name().into(),
        plugin_filename: String::new(),
        command_settings: r#"{"Windows":true,"Control":true,"Shift":true,"Alt":true,"KeyCode":[8,9,13,27,32,37,38,39,40,83,112,166,167,179,255]}"#.into(),
        is_enabled: true,
    };
    let hk: HotKeySettings = parse_settings(&spec);
    assert!(hk.display().contains("Win+Ctrl+Shift+Alt"));

    let cmds = [
        (PluginKind::HotKey, r#"{"Control":true,"KeyCode":[67]}"#),
        (PluginKind::SendKeystrokes, "hello"),
        (PluginKind::MouseActions, r#"{"kind":"LeftClick"}"#),
        (PluginKind::LaunchApp, r#"{"Path":"notepad.exe"}"#),
        (PluginKind::DefaultBrowser, ""),
        (PluginKind::RunCommand, "script.ps1"),
        (PluginKind::RunCommand, "script.py"),
        (PluginKind::RunCommand, "script.ahk"),
        (PluginKind::RunCommand, "script.bat"),
        (PluginKind::Volume, r#"{"Method":1,"Percent":5}"#),
        (PluginKind::ScreenBrightness, r#"{"Method":0,"Percent":10}"#),
        (PluginKind::MediaPlayPause, ""),
        (PluginKind::Minimize, ""),
        (PluginKind::SmartClose, ""),
        (PluginKind::Notifier, "Done"),
        (PluginKind::TouchKeyboard, ""),
        (PluginKind::TemporarilyDisable, ""),
        (PluginKind::ToggleDisableGestures, ""),
        (PluginKind::Delay, r#"{"Milliseconds":1}"#),
    ];

    let action = Action {
        name: "Combo".into(),
        gesture_name: "L".into(),
        condition: String::new(),
        is_enabled: true,
        activate_window: None,
        commands: cmds
            .into_iter()
            .map(|(k, s)| CommandSpec {
                name: format!("{k:?}"),
                plugin_class: k.legacy_class_name().into(),
                plugin_filename: String::new(),
                command_settings: s.into(),
                is_enabled: true,
            })
            .collect(),
        continuous_gesture: None,
        ignored_devices: 0,
    };

    let act = MockActuator { calls: AtomicUsize::new(0) };
    let report = execute_command_chain(&action, &CommandContext::default(), &act);
    assert_eq!(report.executed_steps, 19);
    assert!(report.errors.is_empty());
    assert_eq!(act.calls.load(Ordering::SeqCst), 18); // Delay does not call actuator

    let parsed = HotKeySettings::parse_shortcut("Ctrl+Shift+Space");
    assert_eq!(parsed.display(), "Ctrl+Shift+Space");
    assert_eq!(HotKeySettings::parse_shortcut("Win+F4").display(), "Win+F4");
    assert_eq!(
        HotKeySettings::parse_shortcut("Alt+Backspace+Tab+Enter+Esc+Left+Up+Right+Down+Del").key_codes.len(),
        9
    );

    // Verify all remaining plugin variants, disabled command skipping, and non-fatal error collection
    let mut action_more = Action {
        name: "More".into(),
        gesture_name: "R".into(),
        condition: String::new(),
        is_enabled: true,
        activate_window: None,
        commands: vec![
            (PluginKind::MediaPlay, "", true),
            (PluginKind::MediaPause, "", true),
            (PluginKind::MediaNext, "", true),
            (PluginKind::MediaPrevious, "", true),
            (PluginKind::MediaForward, "", true),
            (PluginKind::MediaBackward, "", true),
            (PluginKind::ActivateWindow, "", true),
            (PluginKind::MaximizeRestore, "", true),
            (PluginKind::ToggleWindowTopmost, "", true),
            (PluginKind::NextApplication, "", true),
            (PluginKind::PreviousApplication, "", true),
            (PluginKind::SmartNewTab, "", true),
            (PluginKind::KeyDownKeyUp, "", true),
            (PluginKind::OpenFile, r#"{"Path":"README.md"}"#, true),
            (PluginKind::ClipboardMatch, "", false), // disabled: skipped
            (PluginKind::TextCopyer, "", true),
            (PluginKind::SendMessage, "", true),
            (PluginKind::Steps, "", true),
            (PluginKind::LibraryAction, "", true),
            (PluginKind::Unknown, "", true),
            (PluginKind::RunCommand, "should_fail.cmd", true),
        ]
        .into_iter()
        .map(|(k, s, enabled)| CommandSpec {
            name: format!("{k:?}"),
            plugin_class: k.legacy_class_name().into(),
            plugin_filename: String::new(),
            command_settings: s.into(),
            is_enabled: enabled,
        })
        .collect(),
        continuous_gesture: None,
        ignored_devices: 0,
    };
    let act2 = MockActuator { calls: AtomicUsize::new(0) };
    let rep2 = execute_command_chain(&action_more, &CommandContext::default(), &act2);
    assert_eq!(rep2.executed_steps, 20);
    assert_eq!(rep2.errors.len(), 1);
    assert!(rep2.errors[0].contains("boom"));
    action_more.commands.clear();
}

#[test]
fn hotkey_extended_keys_and_empty_json_guards() {
    for (spec, expected) in [
        ("Home", "Home"),
        ("End", "End"),
        ("PageUp", "PageUp"),
        ("PageDown", "PageDown"),
        ("Insert", "Insert"),
        ("Delete", "Delete"),
        ("Ctrl+Shift+F13", "Ctrl+Shift+F13"),
        ("Ctrl+/", "Ctrl+/"),
    ] {
        assert_eq!(HotKeySettings::parse_shortcut(spec).display(), expected);
    }

    let action = Action {
        name: "EmptyJson".into(),
        gesture_name: "L形".into(),
        condition: String::new(),
        is_enabled: true,
        activate_window: None,
        commands: vec![
            CommandSpec {
                name: "LaunchEmpty".into(),
                plugin_class: PluginKind::LaunchApp.legacy_class_name().into(),
                plugin_filename: String::new(),
                command_settings: r#"{"Path":"","Arguments":"","ActivateIfRunning":true}"#.into(),
                is_enabled: true,
            },
            CommandSpec {
                name: "ScriptEmpty".into(),
                plugin_class: PluginKind::RunCommand.legacy_class_name().into(),
                plugin_filename: String::new(),
                command_settings: r#"{"Command":"","engine":"PowerShell"}"#.into(),
                is_enabled: true,
            },
        ],
        continuous_gesture: None,
        ignored_devices: 0,
    };
    let act = MockActuator { calls: AtomicUsize::new(0) };
    let rep = execute_command_chain(&action, &CommandContext::default(), &act);
    assert_eq!(rep.executed_steps, 2);
    assert_eq!(rep.errors.len(), 2);
    assert_eq!(act.calls.load(Ordering::SeqCst), 0);
}
