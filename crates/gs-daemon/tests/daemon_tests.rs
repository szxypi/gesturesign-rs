//! Integration tests for `gs-daemon` capture, filtering, edge gate, and AI veto.

use gs_core::{
    Action, AppConfig, AppRule, AppTargetKind, CommandSpec, EdgeInteractionRecognizer, EdgeSide,
    EdgeTriggerKind, Gesture, IntentModel, IntentTrace, MatchUsing, MouseButton, Point2,
    PointPattern, WindowContext,
};
use gs_daemon::{CaptureMode, DaemonState};
use gs_plugins::catalog::{HotKeySettings, MouseActionSettings, RunCommandSettings, VolumeMethod};
use gs_plugins::{PlatformActuator, PluginKind};
use std::sync::atomic::{AtomicUsize, Ordering};

struct CountingActuator(AtomicUsize);
impl PlatformActuator for CountingActuator {
    fn send_hotkey(&self, _: &HotKeySettings) -> Result<(), String> { self.0.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn send_text(&self, _: &str) -> Result<(), String> { Ok(()) }
    fn send_mouse(&self, _: &MouseActionSettings, _: (i32, i32)) -> Result<(), String> { Ok(()) }
    fn launch_path(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn run_script(&self, _: &RunCommandSettings) -> Result<(), String> { Ok(()) }
    fn open_default_browser(&self) -> Result<(), String> { Ok(()) }
    fn adjust_volume(&self, _: VolumeMethod, _: i32) -> Result<(), String> { Ok(()) }
    fn adjust_brightness(&self, _: i32, _: i32) -> Result<(), String> { Ok(()) }
    fn media_command(&self, _: PluginKind) -> Result<(), String> { Ok(()) }
    fn window_command(&self, _: PluginKind) -> Result<(), String> { Ok(()) }
    fn smart_browser_or_window(&self, _: PluginKind, _: bool) -> Result<(), String> { self.0.fetch_add(1, Ordering::SeqCst); Ok(()) }
    fn notify(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn toggle_touch_keyboard(&self) -> Result<(), String> { Ok(()) }
    fn toggle_recognition(&self, _: bool) -> Result<(), String> { Ok(()) }
}

#[test]
fn daemon_filtering_edge_recognizer_and_ai_veto() {
    let cfg = AppConfig {
        ignore_fullscreen: true,
        intent_ai_veto: true,
        ..Default::default()
    };

    let stroke = vec![Point2::new(0, 0), Point2::new(0, 60), Point2::new(0, 120)];
    let gm = gs_core::GestureManager::new(vec![Gesture {
        name: "Down".into(),
        point_patterns: vec![PointPattern::new(vec![stroke.clone()], false)],
    }]);
    let mut apps = gs_core::ApplicationManager::default();
    apps.rules.push(AppRule {
        kind: AppTargetKind::Ignored,
        name: "Game".into(),
        group: String::new(),
        match_using: MatchUsing::Executable,
        match_string: "game.exe".into(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![],
    });
    apps.rules.push(AppRule {
        kind: AppTargetKind::Global,
        name: "Global".into(),
        group: String::new(),
        match_using: MatchUsing::All,
        match_string: String::new(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![Action {
            name: "SmartClose".into(),
            gesture_name: "Down".into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![CommandSpec {
                name: "Close".into(),
                plugin_class: PluginKind::SmartClose.legacy_class_name().into(),
                plugin_filename: String::new(),
                command_settings: String::new(),
                is_enabled: true,
            }],
            continuous_gesture: None,
            ignored_devices: 0,
        }],
    });

    let mut daemon = DaemonState::new(cfg, gm, apps);
    let act = CountingActuator(AtomicUsize::new(0));

    let fs_win = WindowContext { executable: "msedge.exe".into(), is_fullscreen: true, ..Default::default() };
    assert_eq!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &fs_win, None, 100, &act).suppressed_reason.as_deref(), Some("FullscreenIgnored"));

    let ign_win = WindowContext { executable: "game.exe".into(), is_fullscreen: false, ..Default::default() };
    assert!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &ign_win, None, 200, &act).suppressed_reason.as_deref().unwrap().starts_with("IgnoredApp:"));

    let ok_win = WindowContext { executable: "msedge.exe".into(), is_fullscreen: false, ..Default::default() };
    assert_eq!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &ok_win, None, 300, &act).action_name.as_deref(), Some("SmartClose"));

    // AI Veto blocks when model yields low score
    daemon.intent_model = Some(IntentModel {
        feature_version: 1,
        supported_contacts: vec![2],
        weights: vec![0.0; 16],
        bias: -5.0, // sigmoid(-5) ~= 0.0067 < 0.85
        mean: vec![0.0; 16],
        scale: vec![1.0; 16],
        training_sessions: vec![],
        validation_sessions: vec![],
        validation_scrolls: 10,
        validation_gestures: 10,
        false_activations: 0,
        missed_gestures: 0,
    });
    let mut trace = IntentTrace::default();
    for i in 0..8 {
        trace.add(f64::from(i) * 16.0, vec![gs_core::IntentPoint { contact: 1, x: 10.0, y: f64::from(i) * 20.0 }]);
    }
    let vetoed = daemon.process_completed_strokes(std::slice::from_ref(&stroke), &ok_win, Some(&trace), 400, &act);
    assert!(vetoed.suppressed_reason.as_deref().unwrap().starts_with("AiVeto:"));

    // Edge recognition & disabled mode
    let edge = EdgeInteractionRecognizer::default();
    assert_eq!(edge.classify_edge(0.02, 0.5), Some(EdgeSide::Left));
    assert_eq!(
        EdgeInteractionRecognizer::gesture_name(true, EdgeSide::Left, EdgeTriggerKind::Swipe),
        "TouchPadEdge.Left.Swipe"
    );

    daemon.capture.mode = CaptureMode::UserDisabled;
    assert!(!daemon.capture.begin_mouse(MouseButton::Right, Point2::new(0, 0), 500));
    daemon.capture.mode = CaptureMode::Normal;
    assert!(daemon.capture.begin_mouse(MouseButton::Right, Point2::new(10, 10), 1000));
    assert!(!daemon.capture.push_mouse_point(Point2::new(10, 50), 9000)); // watchdog expired
}

#[test]
fn daemon_touch_tracker_edge_gate_capture_and_log_ring() {
    use gs_daemon::{EdgeClickGate, TouchScreenReleaseTracker};

    // TouchScreen staggered release preserves all finger strokes
    let mut ts = TouchScreenReleaseTracker::default();
    ts.update(&[(1, Point2::new(10, 10), true)], 2);
    assert!(ts.waiting_for_contact());
    ts.update(&[(1, Point2::new(20, 40), true), (2, Point2::new(50, 10), true)], 2);
    assert!(!ts.waiting_for_contact());
    ts.update(&[(1, Point2::new(20, 80), false), (2, Point2::new(50, 80), true)], 2);
    assert!(ts.take_completed().is_none());
    ts.update(&[(2, Point2::new(50, 100), false)], 2);
    let completed = ts.take_completed().expect("all lifted");
    assert_eq!(completed.len(), 2);
    assert_eq!(completed[0][0], Point2::new(10, 10));

    // EdgeClickGate monotonic arm/expire/reset
    let mut gate = EdgeClickGate::default();
    gate.arm(100, 50);
    gate.arm(110, 20); // must not shrink 150 -> 130
    assert!(gate.should_suppress(140));
    assert!(!gate.should_suppress(150));
    gate.arm(200, 50);
    gate.reset();
    assert!(!gate.should_suppress(210));

    // CaptureSession distance filter & concurrent button isolation
    let mut daemon = DaemonState::new(
        AppConfig::default(),
        gs_core::GestureManager::default(),
        gs_core::ApplicationManager::default(),
    );
    assert!(daemon.capture.begin_mouse(MouseButton::Right, Point2::new(0, 0), 10));
    assert!(!daemon.capture.begin_mouse(MouseButton::Middle, Point2::new(0, 0), 12));
    assert!(!daemon.capture.push_mouse_point(Point2::new(5, 5), 20)); // below 20px threshold
    assert!(daemon.capture.push_mouse_point(Point2::new(30, 0), 30));
    assert!(daemon.capture.finish_mouse(MouseButton::Left).is_none());
    let done = daemon.capture.finish_mouse(MouseButton::Right).unwrap();
    assert_eq!(done[0], vec![Point2::new(0, 0), Point2::new(30, 0)]);

    // Diagnostic log ring buffer strictly bounded at 256
    for i in 0..300 {
        daemon.log_event(i, format!("ev-{i}"));
    }
    assert_eq!(daemon.logs.len(), 256);
    assert_eq!(daemon.logs.front().unwrap().message, "ev-44");
    assert_eq!(daemon.health().executed_actions, 0);
}

struct RecordingActuator {
    smart_close_browser_flags: std::sync::Mutex<Vec<bool>>,
    hotkey_count: AtomicUsize,
    hotkeys: std::sync::Mutex<Vec<HotKeySettings>>,
    page_scrolls: std::sync::Mutex<Vec<((i32, i32), u16)>>,
    focus_points: std::sync::Mutex<Vec<(i32, i32)>>,
    activated_apps: std::sync::Mutex<Vec<(String, String)>>,
}

impl Default for RecordingActuator {
    fn default() -> Self {
        Self {
            smart_close_browser_flags: std::sync::Mutex::new(Vec::new()),
            hotkey_count: AtomicUsize::new(0),
            hotkeys: std::sync::Mutex::new(Vec::new()),
            page_scrolls: std::sync::Mutex::new(Vec::new()),
            focus_points: std::sync::Mutex::new(Vec::new()),
            activated_apps: std::sync::Mutex::new(Vec::new()),
        }
    }
}

impl PlatformActuator for RecordingActuator {
    fn send_hotkey(&self, hk: &HotKeySettings) -> Result<(), String> {
        self.hotkey_count.fetch_add(1, Ordering::SeqCst);
        self.hotkeys.lock().unwrap().push(hk.clone());
        Ok(())
    }
    fn scroll_page_at(&self, point: (i32, i32), key: &HotKeySettings) -> Result<(), String> {
        self.page_scrolls.lock().unwrap().push((point, key.key_codes[0]));
        Ok(())
    }
    fn send_text(&self, _: &str) -> Result<(), String> { Ok(()) }
    fn send_mouse(&self, _: &MouseActionSettings, _: (i32, i32)) -> Result<(), String> { Ok(()) }
    fn launch_path(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn activate_or_launch(&self, path: &str, args: &str) -> Result<(), String> {
        self.activated_apps
            .lock()
            .unwrap()
            .push((path.to_owned(), args.to_owned()));
        Ok(())
    }
    fn run_script(&self, _: &RunCommandSettings) -> Result<(), String> { Ok(()) }
    fn open_default_browser(&self) -> Result<(), String> { Ok(()) }
    fn adjust_volume(&self, _: VolumeMethod, _: i32) -> Result<(), String> { Ok(()) }
    fn adjust_brightness(&self, _: i32, _: i32) -> Result<(), String> { Ok(()) }
    fn media_command(&self, _: PluginKind) -> Result<(), String> { Ok(()) }
    fn window_command(&self, _: PluginKind) -> Result<(), String> { Ok(()) }
    fn smart_browser_or_window(&self, _: PluginKind, is_browser: bool) -> Result<(), String> {
        self.smart_close_browser_flags.lock().unwrap().push(is_browser);
        Ok(())
    }
    fn notify(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn toggle_touch_keyboard(&self) -> Result<(), String> { Ok(()) }
    fn toggle_recognition(&self, _: bool) -> Result<(), String> { Ok(()) }
    fn focus_window_at(&self, pt: (i32, i32)) -> Result<(), String> {
        self.focus_points.lock().unwrap().push(pt);
        Ok(())
    }
}

#[test]
fn microsoft_office_daemon_execution_webview2_and_batch_ignore() {
    let stroke = vec![Point2::new(0, 0), Point2::new(0, 60), Point2::new(0, 120)];
    let gm = gs_core::GestureManager::new(vec![Gesture {
        name: "Down".into(),
        point_patterns: vec![PointPattern::new(vec![stroke.clone()], false)],
    }]);
    let mut apps = gs_core::ApplicationManager::default();
    apps.rules.push(AppRule {
        kind: AppTargetKind::Global,
        name: "Global".into(),
        group: String::new(),
        match_using: MatchUsing::All,
        match_string: String::new(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![Action {
            name: "SmartClose".into(),
            gesture_name: "Down".into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![CommandSpec {
                name: "Close".into(),
                plugin_class: PluginKind::SmartClose.legacy_class_name().into(),
                plugin_filename: String::new(),
                command_settings: String::new(),
                is_enabled: true,
            }],
            continuous_gesture: None,
            ignored_devices: 0,
        }],
    });

    let mut daemon = DaemonState::new(AppConfig::default(), gm, apps);
    let act = RecordingActuator::default();

    let word = WindowContext {
        executable: "WINWORD.EXE".into(),
        class_name: "OpusApp".into(),
        title: "Report.docx - Word".into(),
        is_fullscreen: false,
    };
    let excel = WindowContext {
        executable: "EXCEL.EXE".into(),
        class_name: "XLMAIN".into(),
        title: "Budget.xlsx - Excel".into(),
        is_fullscreen: false,
    };
    let office_webview = WindowContext {
        executable: "msedgewebview2.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "Outlook (New) Task Pane".into(),
        is_fullscreen: false,
    };
    let edge_browser = WindowContext {
        executable: "msedge.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "Edge".into(),
        is_fullscreen: false,
    };

    // Word, Excel, and Office WebView2 panes execute Global actions and must NOT set `is_browser=true`
    assert_eq!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &word, None, 100, &act).action_name.as_deref(), Some("SmartClose"));
    assert_eq!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &excel, None, 200, &act).action_name.as_deref(), Some("SmartClose"));
    assert_eq!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &office_webview, None, 300, &act).action_name.as_deref(), Some("SmartClose"));
    assert_eq!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &edge_browser, None, 400, &act).action_name.as_deref(), Some("SmartClose"));

    assert_eq!(
        *act.smart_close_browser_flags.lock().unwrap(),
        vec![false, false, false, true]
    );

    // Adding Microsoft Office to Ignored blocks Word & Excel while keeping Edge active
    daemon.apps.rules.push(AppRule {
        kind: AppTargetKind::Ignored,
        name: "Microsoft Office".into(),
        group: "Microsoft Office".into(),
        match_using: MatchUsing::Executable,
        match_string: "winword.exe; excel.exe".into(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![],
    });
    assert!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &word, None, 500, &act).suppressed_reason.as_deref().unwrap().starts_with("IgnoredApp:"));
    assert!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &excel, None, 600, &act).suppressed_reason.as_deref().unwrap().starts_with("IgnoredApp:"));
    assert_eq!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &edge_browser, None, 700, &act).action_name.as_deref(), Some("SmartClose"));

    // Disabling the Ignored rule restores Office gestures immediately
    daemon.apps.rules.last_mut().unwrap().is_enabled = false;
    assert_eq!(daemon.process_completed_strokes(std::slice::from_ref(&stroke), &word, None, 800, &act).action_name.as_deref(), Some("SmartClose"));
}

#[test]
fn chrome_mouse_gestures_wheel_tab_switch_rocker_and_template_accuracy() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let gm = gs_core::GestureManager::load_from_file(&root.join("assets/defaults/MouseGestures.gest"))
        .expect("load MouseGestures.gest");
    let am = gs_core::ApplicationManager::load_from_file(&root.join("assets/defaults/MouseActions.gsa"))
        .expect("load MouseActions.gsa");

    assert_eq!(gm.gestures().len(), 19);

    // Every single mouse gesture template must self-match without ambiguity
    let mut verifier = gm.clone();
    for g in gm.gestures() {
        let m = verifier.match_capture(&g.point_patterns[0].points, None, false, true, 0);
        assert_eq!(
            m.gesture_name.as_deref(),
            Some(g.name.as_str()),
            "mouse template {} misclassified as {:?}",
            g.name,
            m.gesture_name
        );
    }

    let chrome = WindowContext {
        executable: "chrome.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "Google - Chrome".into(),
        is_fullscreen: false,
    };
    let office_webview = WindowContext {
        executable: "msedgewebview2.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "Office".into(),
        is_fullscreen: false,
    };

    assert_eq!(am.find_action(&chrome, "L形").map(|a| a.name.as_str()), Some("关闭当前标签页"));
    assert_eq!(am.find_action(&chrome, "反L形").map(|a| a.name.as_str()), Some("恢复关闭的标签页"));
    assert_eq!(am.find_action(&chrome, "上右滑").map(|a| a.name.as_str()), Some("切换到下一个标签页"));
    assert_eq!(am.find_action(&chrome, "下上滑").map(|a| a.name.as_str()), Some("强制刷新 (忽略缓存)"));
    assert!(!gs_daemon::is_browser_executable(&office_webview.executable));
    // Office WebView2 falls back to Global rule instead of browser close-tab
    assert_eq!(am.find_action(&office_webview, "L形").map(|a| a.name.as_str()), Some("复制 (Ctrl+C)"));
    // Show Desktop (Win+D) & Open/Activate Chrome (G形) resolve globally
    assert_eq!(am.find_action(&chrome, "左右滑").map(|a| a.name.as_str()), Some("返回桌面 (Win+D)"));
    assert_eq!(
        am.find_action(&office_webview, "G形").map(|a| a.name.as_str()),
        Some("打开或切换 Chrome 浏览器")
    );

    // Other browsers with built-in mouse gestures are excluded while Chrome & WebView2 stay active
    for other_exe in ["msedge.exe", "firefox.exe", "360se.exe", "qqbrowser.exe", "opera.exe"] {
        let other = WindowContext {
            executable: other_exe.into(),
            class_name: "Chrome_WidgetWin_1".into(),
            title: "Other Browser".into(),
            is_fullscreen: false,
        };
        assert!(
            am.is_window_ignored(&other),
            "{other_exe} must be excluded by default in MouseActions.gsa"
        );
    }

    let swipe_lr = gm
        .gestures()
        .iter()
        .find(|g| g.name == "左右滑")
        .unwrap()
        .point_patterns[0]
        .points
        .clone();
    let g_shape = gm
        .gestures()
        .iter()
        .find(|g| g.name == "G形")
        .unwrap()
        .point_patterns[0]
        .points
        .clone();

    let mut daemon = DaemonState::new(AppConfig::default(), gm, am);
    let act = RecordingActuator::default();
    let pt = Point2::new(640, 420);

    let scroll = RecordingActuator::default();
    for (dy, gesture) in [(-30, "上滑"), (30, "下滑")] {
        let strokes = [vec![pt, Point2::new(641, 420 + dy), Point2::new(641, 420 + 2 * dy)]];
        let outcome = daemon.process_completed_strokes(&strokes, &chrome, None, 10, &scroll);
        assert_eq!(outcome.gesture_name.as_deref(), Some(gesture));
        assert!(outcome.execution.unwrap().errors.is_empty());
    }
    assert!(scroll.hotkeys.lock().unwrap().is_empty());
    let mut custom = daemon.apps.find_action(&chrome, "上滑").unwrap().clone();
    custom.commands[0].command_settings = r#"{"Control":true,"KeyCode":[36]}"#.into();
    let ctx = gs_plugins::CommandContext {
        target_window: chrome.clone(),
        start_point: (640, 420),
        is_browser: true,
    };
    gs_plugins::execute_command_chain(&custom, &ctx, &scroll);
    assert!(scroll.hotkeys.lock().unwrap()[0].control);
    assert_eq!(
        *scroll.page_scrolls.lock().unwrap(),
        [((640, 420), 0x24), ((640, 420), 0x23)]
    );

    // Non-Chrome browsers are ignored for strokes, wheel-tab, and rocker-back so native gestures run
    let edge = WindowContext {
        executable: "msedge.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "Microsoft Edge".into(),
        is_fullscreen: false,
    };
    let edge_outcome = daemon.process_completed_strokes(&swipe_lr, &edge, None, 50, &act);
    assert!(edge_outcome.suppressed_reason.as_deref().unwrap().starts_with("IgnoredApp:"));
    assert!(daemon.execute_mouse_wheel_step(true, &edge, pt, 60, &act).is_none());
    assert!(daemon.execute_mouse_rocker_back(&edge, pt, 70, &act).is_none());

    // Windows Desktop (`Progman` / `WorkerW`) allows Global gestures (e.g. G形 opens/focuses Chrome)
    let win_desktop = WindowContext {
        executable: "explorer.exe".into(),
        class_name: "Progman".into(),
        title: "Program Manager".into(),
        is_fullscreen: false,
    };
    let desktop_chrome = daemon.process_completed_strokes(&g_shape, &win_desktop, None, 80, &act);
    assert_eq!(
        desktop_chrome.action_name.as_deref(),
        Some("打开或切换 Chrome 浏览器")
    );
    let copy = daemon.gestures.gestures().iter().find(|g| g.name == "L形").unwrap()
        .point_patterns[0].points.clone();
    let desktop_act = RecordingActuator::default();
    for class in ["Progman", "WorkerW", "SHELLDLL_DefView"] {
        let desktop = WindowContext { class_name: class.into(), ..win_desktop.clone() };
        let preview = daemon.preview_mouse_gesture(&copy, &desktop).unwrap();
        assert_eq!(preview.1.as_deref(), Some("复制 (Ctrl+C)"));
        let result = daemon.process_completed_strokes(&copy, &desktop, None, 90, &desktop_act);
        assert_eq!(result.action_name, preview.1);
    }
    let shortcuts = desktop_act.hotkeys.lock().unwrap();
    assert_eq!(shortcuts.len(), 3);
    assert!(shortcuts.iter().all(|k| k.control && k.key_codes == [0x43]));
    let folder = WindowContext { class_name: "CabinetWClass".into(), ..win_desktop };
    assert_eq!(daemon.apps.find_action(&folder, "L形").unwrap().name, "关闭窗口");

    // Chrome wheel up -> Ctrl+Shift+Tab; wheel down -> Ctrl+Tab; 左右滑 -> Win+D; G形 -> Chrome
    assert!(daemon.execute_mouse_wheel_step(true, &chrome, pt, 100, &act).is_some());
    assert!(daemon.execute_mouse_wheel_step(false, &chrome, pt, 200, &act).is_some());
    assert!(daemon.execute_mouse_rocker_back(&chrome, pt, 300, &act).is_some());
    let desk = daemon.process_completed_strokes(&swipe_lr, &chrome, None, 400, &act);
    assert_eq!(desk.action_name.as_deref(), Some("返回桌面 (Win+D)"));
    let chrome_open = daemon.process_completed_strokes(&g_shape, &office_webview, None, 500, &act);
    assert_eq!(chrome_open.action_name.as_deref(), Some("打开或切换 Chrome 浏览器"));

    assert_eq!(
        act.activated_apps.lock().unwrap().as_slice(),
        &[
            ("chrome.exe".to_owned(), String::new()),
            ("chrome.exe".to_owned(), String::new()),
        ]
    );

    let hks = act.hotkeys.lock().unwrap();
    assert_eq!(hks.len(), 4);
    assert!(hks[0].control && hks[0].shift && hks[0].key_codes == [0x09]);
    assert!(hks[1].control && !hks[1].shift && hks[1].key_codes == [0x09]);
    assert!(hks[2].alt && hks[2].key_codes == [0x25]);
    assert!(hks[3].windows && hks[3].key_codes == [68]);
    assert_eq!(
        act.focus_points.lock().unwrap().as_slice(),
        &[(640, 420), (640, 420), (640, 420), (200, 100)]
    );
}

#[test]
fn bidirectional_retrace_templates_remain_distinct_from_single_swipes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let gm = gs_core::GestureManager::load_from_file(&root.join("assets/defaults/MouseGestures.gest"))
        .expect("load MouseGestures.gest");
    let am = gs_core::ApplicationManager::load_from_file(&root.join("assets/defaults/MouseActions.gsa"))
        .expect("load MouseActions.gsa");

    // Visual thumbnail separation: 左右滑 / 右左滑 / 上下滑 / 下上滑 must NOT collapse to 0-width lines
    for name in ["左右滑", "右左滑", "上下滑", "下上滑"] {
        let g = gm.gestures().iter().find(|g| g.name == name).unwrap();
        let pts = &g.point_patterns[0].points[0];
        let (min_x, max_x) = pts.iter().fold((i32::MAX, i32::MIN), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)));
        let (min_y, max_y) = pts.iter().fold((i32::MAX, i32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
        assert!(max_x - min_x > 0 && max_y - min_y > 0, "{name} must have non-zero 2D extent for distinct preview");
    }

    // Recognition accuracy inside Global window (notepad.exe):
    // - Straight left swipe -> 上一个窗口 (左滑)
    // - Straight flat left-then-right swipe -> 返回桌面 (Win+D) (左右滑), NEVER 上一个窗口
    let notepad = WindowContext {
        executable: "notepad.exe".into(),
        class_name: "Notepad".into(),
        title: "Untitled".into(),
        is_fullscreen: false,
    };
    let mut daemon = DaemonState::new(AppConfig::default(), gm, am);
    let act = CountingActuator(AtomicUsize::new(0));

    let flat_left: Vec<Vec<Point2>> = vec![(0..=10).map(|i| Point2::new(300 - i * 24, 100)).collect()];
    let prev = daemon.process_completed_strokes(&flat_left, &notepad, None, 100, &act);
    assert_eq!(prev.gesture_name.as_deref(), Some("左滑"));
    assert_eq!(prev.action_name.as_deref(), Some("上一个窗口"));

    let mut flat_left_right: Vec<Point2> = (0..=10).map(|i| Point2::new(300 - i * 24, 100)).collect();
    flat_left_right.extend((1..=10).map(|i| Point2::new(60 + i * 24, 100)));
    let desktop = daemon.process_completed_strokes(&[flat_left_right], &notepad, None, 200, &act);
    assert_eq!(desktop.gesture_name.as_deref(), Some("左右滑"));
    assert_eq!(desktop.action_name.as_deref(), Some("返回桌面 (Win+D)"));
}
