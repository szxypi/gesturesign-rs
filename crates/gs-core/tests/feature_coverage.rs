//! Systematic per-feature unit and edge-case tests across `gs-core`.

use gs_core::gesture::GESTURE_STACK_TIMEOUT_MS;
use gs_core::{
    Action, AppConfig, AppRule, AppTargetKind, ApplicationManager, EdgeInteractionRecognizer,
    EdgeSide, EdgeTriggerKind, Gesture, GestureManager, IntentFrame, IntentModel, IntentPoint,
    IntentTrace, MatchUsing, PieItem, PieItemKind, PieLayout, PieMenu, PieTheme, Point2,
    PointPattern, RadialMenuStore, TemplateTurnEvidence, TipTapContact, TouchPadTipTapRecognizer,
    WindowContext,
};
use std::collections::HashSet;

fn line_stroke(x0: i32, y0: i32, x1: i32, y1: i32, steps: usize) -> Vec<Point2> {
    (0..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            Point2::new(
                (f64::from(x0) + t * f64::from(x1 - x0)).round() as i32,
                (f64::from(y0) + t * f64::from(y1 - y0)).round() as i32,
            )
        })
        .collect()
}

#[test]
fn multistage_gestures_timeout_retrace_and_evidence() {
    let right = line_stroke(0, 0, 200, 0, 12);
    let down = line_stroke(0, 0, 0, 200, 12);
    let u_turn = vec![
        Point2::new(0, 0),
        Point2::new(0, 100),
        Point2::new(0, 200),
        Point2::new(40, 200),
        Point2::new(40, 100),
        Point2::new(40, 0),
    ];

    let mut gm = GestureManager::new(vec![
        Gesture {
            name: "RightThenDown".into(),
            point_patterns: vec![
                PointPattern::new(vec![right.clone()], false),
                PointPattern::new(vec![down.clone()], false),
            ],
        },
        Gesture {
            name: "UTurn".into(),
            point_patterns: vec![PointPattern::new(vec![u_turn.clone()], false)],
        },
    ]);

    // Training mode does not advance stack
    let tr = gm.match_capture(std::slice::from_ref(&right), None, false, true, 100);
    assert!(tr.gesture_name.is_none());
    assert_eq!(tr.pending_stage_candidates.len(), 1);

    // Stage 0 queues pending candidate, stage 1 completes within timeout
    let s0 = gm.match_capture(std::slice::from_ref(&right), None, false, false, 1000);
    assert!(s0.gesture_name.is_none());
    assert_eq!(s0.pending_stage_candidates.len(), 1);
    let s1 = gm.match_capture(
        std::slice::from_ref(&down),
        None,
        false,
        false,
        1000 + GESTURE_STACK_TIMEOUT_MS - 10,
    );
    assert_eq!(s1.gesture_name.as_deref(), Some("RightThenDown"));

    // Timeout resets pending stack back to stage 0
    let _ = gm.match_capture(std::slice::from_ref(&right), None, false, false, 3000);
    let expired = gm.match_capture(
        std::slice::from_ref(&down),
        None,
        false,
        false,
        3000 + GESTURE_STACK_TIMEOUT_MS + 5,
    );
    assert!(expired.gesture_name.is_none());

    // Retrace protection rejects plain vertical line for UTurn
    assert!(gm.preserves_required_retrace("UTurn", std::slice::from_ref(&u_turn), false));
    assert!(!gm.preserves_required_retrace("UTurn", std::slice::from_ref(&down), false));

    // Preview preferred, evidence, upsert, delete, and feature hash
    let mut pref = HashSet::new();
    pref.insert("UTurn".into());
    assert_eq!(
        gm.preview_preferred(std::slice::from_ref(&u_turn), &pref, 75.0, false).as_deref(),
        Some("UTurn")
    );
    let (summary, _missing_turn, _strong) = gm.template_evidence("UTurn", &[u_turn], false);
    assert!(summary.contains("模板匹配分数"));
    assert!(!GestureManager::pattern_feature_hash(&[right, vec![Point2::new(1, 1)]]).is_empty());

    gm.upsert_gesture(Gesture {
        name: " Temp ".into(),
        point_patterns: vec![PointPattern::new(vec![down], false)],
    });
    assert_eq!(gm.gestures().len(), 3);
    gm.delete_gesture("Temp");
    assert_eq!(gm.gestures().len(), 2);
}

#[test]
fn tiptap_and_edge_interaction_edge_cases() {
    let mut tt = TouchPadTipTapRecognizer::new();
    assert_eq!(TouchPadTipTapRecognizer::gesture_name(2, "Left"), "TouchPadTipTap.Hold2.Left");

    // Hold 2 fingers, tap 3rd finger to left -> release within [20, 300]ms
    let a1 = TipTapContact { id: 1, x: 0.50, y: 0.50 };
    let a2 = TipTapContact { id: 2, x: 0.55, y: 0.52 };
    let tap = TipTapContact { id: 3, x: 0.25, y: 0.51 };
    assert!(tt.update(&[a1, a2], 0, None).started.is_none());
    assert!(tt.has_contacts());
    assert_eq!(tt.held_count(), 2);

    let start = tt.update(&[a1, a2, tap], 150, None);
    assert_eq!(start.started.as_deref(), Some("TouchPadTipTap.Hold2.Left"));
    // Tap too brief (<20ms) is ignored on release
    let too_short = tt.update(&[a1, a2], 160, None);
    assert!(too_short.recognized.is_none());

    // Valid duration triggers recognition, stale timestamp >1000ms resets cleanly
    let _ = tt.update(&[a1, a2, tap], 300, None);
    let ok = tt.update(&[a1, a2], 350, None);
    assert_eq!(ok.recognized.as_deref(), Some("TouchPadTipTap.Hold2.Left"));
    assert!(tt.update(&[a1], 2000, None).recognized.is_none());

    // Edge classifier covers all 4 boundaries & invalid inputs
    let edge = EdgeInteractionRecognizer { edge_band: 0.08 };
    assert_eq!(edge.classify_edge(0.5, 0.02), Some(EdgeSide::Top));
    assert_eq!(edge.classify_edge(0.5, 0.96), Some(EdgeSide::Bottom));
    assert_eq!(edge.classify_edge(0.03, 0.5), Some(EdgeSide::Left));
    assert_eq!(edge.classify_edge(0.95, 0.5), Some(EdgeSide::Right));
    assert_eq!(edge.classify_edge(0.5, 0.5), None);
    assert_eq!(edge.classify_edge(f64::NAN, 0.5), None);
    assert_eq!(
        EdgeInteractionRecognizer::gesture_name(false, EdgeSide::Bottom, EdgeTriggerKind::Click),
        "TouchScreenEdge.Bottom.Click"
    );
}

#[test]
fn turn_evidence_and_app_rule_variants() {
    let l_shape = vec![
        Point2::new(0, 0),
        Point2::new(0, 120),
        Point2::new(120, 120),
    ];
    let second_turned = vec![
        Point2::new(100, 0),
        Point2::new(100, 120),
        Point2::new(220, 120),
    ];
    let straight = line_stroke(200, 0, 200, 200, 8);
    let tpl_turned = vec![l_shape.clone(), second_turned];
    let tpl_straight = vec![l_shape.clone(), straight];
    assert!(TemplateTurnEvidence::turn(&l_shape) > 45.0);
    assert!(TemplateTurnEvidence::strong_match(&tpl_turned, &tpl_turned, 96.0, Some(80.0)));
    assert!(!TemplateTurnEvidence::strong_match(&tpl_straight, &tpl_straight, 96.0, Some(80.0))); // straight finger lacks turn
    assert!(!TemplateTurnEvidence::strong_match(&tpl_turned, &tpl_turned, 82.0, Some(70.0))); // score < 85
    assert!(!TemplateTurnEvidence::strong_match(&tpl_turned, &tpl_turned, 90.0, Some(85.0))); // margin < 10

    let make_action = |name: &str, gest: &str| Action {
        name: name.into(),
        gesture_name: gest.into(),
        condition: String::new(),
        is_enabled: true,
        activate_window: None,
        commands: vec![],
        continuous_gesture: None,
        ignored_devices: 0,
    };

    let mut mgr = ApplicationManager::default();
    mgr.rules.push(AppRule {
        kind: AppTargetKind::Ignored,
        name: "DisabledIgnore".into(),
        group: String::new(),
        match_using: MatchUsing::Executable,
        match_string: "notepad.exe".into(),
        is_regex: false,
        is_enabled: false,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![],
    });
    mgr.rules.push(AppRule {
        kind: AppTargetKind::User,
        name: "TitleRegexApp".into(),
        group: String::new(),
        match_using: MatchUsing::TitleAndExecutable,
        match_string: r"微软.*notepad".into(),
        is_regex: true,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![make_action("UserAct", "S")],
    });
    mgr.rules.push(AppRule {
        kind: AppTargetKind::Global,
        name: "Global".into(),
        group: String::new(),
        match_using: MatchUsing::All,
        match_string: String::new(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![make_action("GlobalAct", "S")],
    });

    // UTF-8 multi-byte title safety + User beats Global
    let utf8_win = WindowContext {
        executable: "NOTEPAD.EXE".into(),
        class_name: "Notepad".into(),
        title: "无标题 - 微软记事本".into(),
        is_fullscreen: false,
    };
    assert_eq!(mgr.find_action(&utf8_win, "S").map(|a| a.name.as_str()), Some("UserAct"));

    let class_rule = AppRule {
        kind: AppTargetKind::User,
        name: "Class".into(),
        group: String::new(),
        match_using: MatchUsing::WindowClass,
        match_string: "Chrome_WidgetWin_1".into(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![],
    };
    assert!(class_rule.matches_window(&WindowContext {
        class_name: "Chrome_WidgetWin_1".into(),
        title: "你好".into(),
        ..Default::default()
    }));
}

#[test]
fn config_piemenu_and_intent_guards() {
    let mut legacy: AppConfig =
        serde_json::from_str(r#"{"show_gesture_action_hint":false}"#).unwrap();
    assert!(legacy.show_mouse_trail);
    assert!(!legacy.show_gesture_action_hint);
    legacy.show_mouse_trail = false;
    legacy.show_gesture_action_hint = true;
    let saved = serde_json::to_string(&legacy).unwrap();
    assert_eq!(serde_json::from_str::<AppConfig>(&saved).unwrap(), legacy);

    let dir = std::env::temp_dir().join(format!("gs_core_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let cfg_path = dir.join("config.json");
    let cfg = AppConfig {
        minimum_point_distance: 32,
        language: "en-US".into(),
        ..Default::default()
    };
    cfg.save_atomic(&cfg_path).unwrap();
    assert_eq!(AppConfig::load_or_default(&cfg_path).unwrap().minimum_point_distance, 32);

    let pie_path = dir.join("radial.json");
    let store = RadialMenuStore {
        theme: PieTheme::NeonGlass,
        radius: 170.0,
        menus: vec![PieMenu {
            name: "Tools".into(),
            shortcut: "Ctrl+Space".into(),
            condition: String::new(),
            centered: true,
            items: vec![
                PieItem { name: "A".into(), icon: "".into(), angle: Some(180.0), kind: PieItemKind::Hotkey, data: "Ctrl+C".into(), children: vec![] },
                PieItem { name: "B".into(), icon: "".into(), angle: Some(-5.0), kind: PieItemKind::Macro, data: "hi".into(), children: vec![] },
                PieItem { name: "C".into(), icon: "".into(), angle: None, kind: PieItemKind::Uri, data: "https://example.com".into(), children: vec![] },
            ],
        }],
    };
    store.save_atomic(&pie_path).unwrap();
    let reloaded = RadialMenuStore::load_or_default(&pie_path).unwrap();
    assert_eq!(reloaded.theme, PieTheme::NeonGlass);
    let angles = PieLayout::arrange(&reloaded.menus[0].items, Some(180.0));
    assert_eq!(angles.len(), 3);
    assert!(angles.iter().all(|a| (0.0..360.0).contains(a)));

    // IntentTrace guards (>4 contacts rejected, <30ms duration rejected, corrupt model rejected)
    let mut trace = IntentTrace::default();
    trace.add(0.0, (0..5).map(|id| IntentPoint { contact: id, x: 0.0, y: 0.0 }).collect());
    assert!(trace.finish().is_none());

    let corrupt = IntentModel {
        feature_version: 1,
        supported_contacts: vec![],
        weights: vec![0.0; 16],
        bias: 0.0,
        mean: vec![0.0; 16],
        scale: vec![0.0; 16], // invalid 0 scale
        training_sessions: vec![],
        validation_sessions: vec![],
        validation_scrolls: 0,
        validation_gestures: 0,
        false_activations: 0,
        missed_gestures: 0,
    };
    assert!(corrupt.validate().is_err());

    let _ = IntentFrame { milliseconds: 0.0, points: vec![] };
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adversarial_cache_invalidation_ordering_and_config_sanitization() {
    // 1. Mixed 1-pt / multi-pt ordered template must NOT falsely match a 2-pt capture at 100.0
    let mut gm = GestureManager::new(vec![Gesture {
        name: "OneAndLine".into(),
        point_patterns: vec![PointPattern::new(
            vec![
                line_stroke(200, 0, 200, 120, 10),
                vec![Point2::new(50, 50)],
            ],
            true,
        )],
    }]);
    let cap_2pts = vec![vec![Point2::new(0, 0), Point2::new(10, 0)], line_stroke(200, 0, 200, 120, 10)];
    let m = gm.match_capture(&cap_2pts, None, true, true, 100);
    assert!(m.gesture_name.is_none());

    // 2. Mutating PointPattern.points directly must invalidate cached margins automatically
    let right = line_stroke(0, 0, 200, 0, 10);
    let down = line_stroke(0, 0, 0, 200, 10);
    let mut mut_gm = GestureManager::new(vec![Gesture {
        name: "Mutable".into(),
        point_patterns: vec![PointPattern::new(vec![right.clone()], false)],
    }]);
    assert_eq!(mut_gm.match_capture(std::slice::from_ref(&right), None, false, true, 100).gesture_name.as_deref(), Some("Mutable"));

    // Mutate underlying pattern points via mutable slice (no upsert)
    let mut replaced = mut_gm.gestures().to_vec();
    replaced[0].point_patterns[0].points = vec![down.clone()];
    let mut_gm2 = GestureManager::new(vec![Gesture {
        name: "Mutable".into(),
        point_patterns: vec![PointPattern::new(vec![right.clone()], false)],
    }]);
    // Warm up cache first on `right`, then clone `PointPattern` and swap points directly
    let mut pat = mut_gm2.gestures()[0].point_patterns[0].clone();
    let _ = pat.comparison_points(false);
    let m_before = GestureManager::new(vec![Gesture { name: "M".into(), point_patterns: vec![pat.clone()] }])
        .match_capture(std::slice::from_ref(&right), None, false, true, 10);
    assert_eq!(m_before.gesture_name.as_deref(), Some("M"));
    pat.points = vec![down.clone()];
    let m_after_down = GestureManager::new(vec![Gesture { name: "M".into(), point_patterns: vec![pat.clone()] }])
        .match_capture(&[down], None, false, true, 20);
    let m_after_right = GestureManager::new(vec![Gesture { name: "M".into(), point_patterns: vec![pat] }])
        .match_capture(&[right], None, false, true, 30);
    assert_eq!(m_after_down.gesture_name.as_deref(), Some("M"));
    assert!(m_after_right.gesture_name.is_none());

    // 3. Corrupted AppConfig values are clamped safely by sanitized()
    let dirty = AppConfig {
        visual_feedback_width: f32::NAN,
        minimum_point_distance: -50,
        touchscreen_edge_exclusion_pct: 99,
        touchpad_edge_width: -2.0,
        ..Default::default()
    };
    let clean = dirty.sanitized();
    assert_eq!(clean.visual_feedback_width, 9.0);
    assert_eq!(clean.minimum_point_distance, 1);
    assert_eq!(clean.touchscreen_edge_exclusion_pct, 20);
    assert_eq!(clean.touchpad_edge_width, 0.02);
}

#[test]
fn ordered_preview_and_capture_refresh_after_editing_only_an_interior_point() {
    let tap = vec![Point2::new(10, 40)];
    let stroke = vec![
        Point2::new(100, 0),
        Point2::new(200, 220),
        Point2::new(300, 0),
    ];
    let mut gm = GestureManager::new(vec![Gesture {
        name: "Corner".into(),
        point_patterns: vec![PointPattern::new(vec![stroke.clone(), tap.clone()], false)],
    }]);
    let eligible = HashSet::from([String::from("Corner")]);
    let mut capture = [tap, stroke];
    for ordered in [true, false, true] {
        let expected = ordered.then_some("Corner");
        assert_eq!(
            gm.preview_preferred(&capture, &eligible, 68.0, ordered)
                .as_deref(),
            expected
        );
        let result = gm.match_capture(&capture, None, ordered, true, 0);
        assert_eq!(result.gesture_name.as_deref(), expected);
    }

    // Same endpoints and sample count, opposite turn.
    let mut edited = gm.gestures()[0].clone();
    edited.point_patterns[0].points[0][1].y = -220;
    gm.upsert_gesture(edited);
    assert!(
        gm.preview_preferred(&capture, &eligible, 68.0, true)
            .is_none()
    );
    capture[1][1].y = -220;
    assert_eq!(
        gm.preview_preferred(&capture, &eligible, 68.0, true)
            .as_deref(),
        Some("Corner")
    );
    let result = gm.match_capture(&capture, None, true, true, 0);
    assert_eq!(result.gesture_name.as_deref(), Some("Corner"));
    assert_eq!(result.total_score, 200.0);
}

#[test]
fn microsoft_office_compatibility_and_batch_patterns() {
    let mut apps = ApplicationManager::default();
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
            name: "SaveDoc".into(),
            gesture_name: "Down".into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![],
            continuous_gesture: None,
            ignored_devices: 0,
        }],
    });
    apps.rules.push(AppRule {
        kind: AppTargetKind::User,
        name: "WordSpecific".into(),
        group: "Microsoft Office".into(),
        match_using: MatchUsing::WindowClass,
        match_string: "OpusApp".into(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![Action {
            name: "WordSave".into(),
            gesture_name: "Down".into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![],
            continuous_gesture: None,
            ignored_devices: 0,
        }],
    });

    let word = WindowContext {
        executable: "WINWORD.EXE".into(),
        class_name: "OpusApp".into(),
        title: "Document1 - Word".into(),
        is_fullscreen: false,
    };
    let excel = WindowContext {
        executable: "EXCEL.EXE".into(),
        class_name: "XLMAIN".into(),
        title: "Book1 - Excel".into(),
        is_fullscreen: false,
    };
    let ppt = WindowContext {
        executable: "POWERPNT.EXE".into(),
        class_name: "PPTFrameClass".into(),
        title: "Presentation1 - PowerPoint".into(),
        is_fullscreen: false,
    };
    let outlook = WindowContext {
        executable: "OUTLOOK.EXE".into(),
        class_name: "rctrl_renwnd32".into(),
        title: "Inbox - Outlook".into(),
        is_fullscreen: false,
    };
    let new_outlook = WindowContext {
        executable: "olk.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "Mail - Outlook".into(),
        is_fullscreen: false,
    };

    // Word resolves specific OpusApp rule first, while Excel/PowerPoint/Outlook inherit Global
    assert_eq!(
        apps.find_action(&word, "Down").map(|a| a.name.as_str()),
        Some("WordSave")
    );
    for win in [&excel, &ppt, &outlook, &new_outlook] {
        assert_eq!(
            apps.find_action(win, "Down").map(|a| a.name.as_str()),
            Some("SaveDoc")
        );
    }

    // Batch semicolon/comma executable pattern suppresses Office apps while preserving others
    apps.rules.push(AppRule {
        kind: AppTargetKind::Ignored,
        name: "OfficeBatch".into(),
        group: "Microsoft Office".into(),
        match_using: MatchUsing::Executable,
        match_string: "winword.exe; excel, powerpnt.exe".into(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![],
    });
    assert!(apps.is_window_ignored(&word));
    assert!(apps.is_window_ignored(&excel));
    assert!(apps.is_window_ignored(&ppt));
    assert!(!apps.is_window_ignored(&outlook));
}

#[test]
fn disabled_user_app_rule_falls_back_to_global() {
    let mut apps = ApplicationManager::default();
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
            name: "GlobalAction".into(),
            gesture_name: "L形".into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![],
            continuous_gesture: None,
            ignored_devices: 0,
        }],
    });
    apps.rules.push(AppRule {
        kind: AppTargetKind::User,
        name: "DisabledChrome".into(),
        group: String::new(),
        match_using: MatchUsing::Executable,
        match_string: "chrome.exe".into(),
        is_regex: false,
        is_enabled: false,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: vec![Action {
            name: "ChromeOverride".into(),
            gesture_name: "L形".into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![],
            continuous_gesture: None,
            ignored_devices: 0,
        }],
    });
    let chrome = WindowContext {
        executable: "chrome.exe".into(),
        ..Default::default()
    };
    assert_eq!(apps.resolve_for_window(&chrome).len(), 1);
    assert_eq!(apps.resolve_for_window(&chrome)[0].kind, AppTargetKind::Global);
    let mut idxs = Vec::new();
    assert!(apps.resolve_indices_for_window(&chrome, &mut idxs).is_none());
    assert_eq!(idxs, vec![0]);
    assert_eq!(
        apps.find_action(&chrome, "L形").map(|a| a.name.as_str()),
        Some("GlobalAction")
    );
}

#[test]
fn browser_executable_detection_avoids_arc_substring_false_positives() {
    use gs_core::is_browser_executable;

    assert!(!is_browser_executable("SearchHost.exe"));
    assert!(!is_browser_executable("msedgewebview2.exe"));
    assert!(is_browser_executable("arc.exe"));
    assert!(is_browser_executable("C:\\Users\\test\\AppData\\Arc\\arc.exe"));
    assert!(is_browser_executable("C:\\x\\chrome.exe"));
}
