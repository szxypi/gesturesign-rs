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
    focus_points: std::sync::Mutex<Vec<(i32, i32)>>,
}

impl Default for RecordingActuator {
    fn default() -> Self {
        Self {
            smart_close_browser_flags: std::sync::Mutex::new(Vec::new()),
            hotkey_count: AtomicUsize::new(0),
            hotkeys: std::sync::Mutex::new(Vec::new()),
            focus_points: std::sync::Mutex::new(Vec::new()),
        }
    }
}

impl PlatformActuator for RecordingActuator {
    fn send_hotkey(&self, hk: &HotKeySettings) -> Result<(), String> {
        self.hotkey_count.fetch_add(1, Ordering::SeqCst);
        self.hotkeys.lock().unwrap().push(hk.clone());
        Ok(())
    }
    fn send_text(&self, _: &str) -> Result<(), String> { Ok(()) }
    fn send_mouse(&self, _: &MouseActionSettings, _: (i32, i32)) -> Result<(), String> { Ok(()) }
    fn launch_path(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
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

    assert_eq!(gm.gestures().len(), 18);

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
    // Show Desktop (Win+D) resolves globally inside Chrome and non-browser windows
    assert_eq!(am.find_action(&chrome, "左右滑").map(|a| a.name.as_str()), Some("返回桌面 (Win+D)"));

    let swipe_lr = gm
        .gestures()
        .iter()
        .find(|g| g.name == "左右滑")
        .unwrap()
        .point_patterns[0]
        .points
        .clone();

    let mut daemon = DaemonState::new(AppConfig::default(), gm, am);
    let act = RecordingActuator::default();
    let pt = Point2::new(640, 420);

    // Chrome wheel up -> Ctrl+Shift+Tab; wheel down -> Ctrl+Tab; 左右滑 -> Win+D
    assert!(daemon.execute_mouse_wheel_step(true, &chrome, pt, 100, &act).is_some());
    assert!(daemon.execute_mouse_wheel_step(false, &chrome, pt, 200, &act).is_some());
    assert!(daemon.execute_mouse_rocker_back(&chrome, pt, 300, &act).is_some());
    let desk = daemon.process_completed_strokes(&swipe_lr, &chrome, None, 400, &act);
    assert_eq!(desk.action_name.as_deref(), Some("返回桌面 (Win+D)"));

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
