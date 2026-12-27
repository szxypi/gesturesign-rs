//! Comprehensive unit, property-based (`proptest`), and 100-seed A/B differential parity tests.

use gs_core::{
    Action, AppConfig, AppRule, AppTargetKind, ApplicationManager, CommandSpec, GestureManager,
    IntentFeatures, IntentFrame, IntentLabel, IntentModel, IntentPoint, IntentSample, IntentTrace,
    MatchUsing, MatchWorkspace, PieItem, PieLayout, Point2, PointPatternAnalyzer, PointsPatternSet,
    TemplateBank, TemplateTurnEvidence, TipTapContact, TouchPadTipTapRecognizer, WindowContext,
    XorShift64,
};
use proptest::prelude::*;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct GoldenSeed {
    seed: u64,
    stroke: Vec<[i32; 2]>,
    #[serde(rename = "maxProb")]
    max_prob: f64,
    #[serde(rename = "sumProb")]
    sum_prob: f64,
    #[serde(rename = "bestName")]
    best_name: String,
    turn: f64,
    #[serde(rename = "tipTapStarted")]
    tip_tap_started: Option<String>,
    #[serde(rename = "tipTapRecognized")]
    tip_tap_recognized: Option<String>,
    #[serde(rename = "intentFeatures")]
    intent_features: Vec<f32>,
}

#[test]
fn differential_parity_100_seeds_against_dotnet_baseline() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let gest_path = manifest_dir.join("../../assets/defaults/Gestures.gest");
    let golden_path = manifest_dir.join("../../tests/fixtures/golden_parity.json");

    let gm = GestureManager::load_from_file(&gest_path).expect("load Gestures.gest");
    let mut pattern_sets = Vec::new();
    for g in gm.gestures() {
        for pat in &g.point_patterns {
            for (idx, stroke) in pat.points.iter().enumerate() {
                pattern_sets.push(PointsPatternSet::new(
                    format!("{}#{idx}", g.name),
                    stroke.clone(),
                ));
            }
        }
    }
    assert_eq!(pattern_sets.len(), 86);

    let bank_inputs: Vec<(String, Vec<Point2>)> = pattern_sets
        .iter()
        .map(|p| (p.name.clone(), p.points.clone()))
        .collect();
    let bank = TemplateBank::from_strokes(100, bank_inputs);
    let mut analyzer = PointPatternAnalyzer::new(pattern_sets, 100);
    let mut ws = MatchWorkspace::new(100);
    let mut soa_scores = Vec::with_capacity(86);

    let golden: Vec<GoldenSeed> =
        serde_json::from_str(&std::fs::read_to_string(&golden_path).expect("read golden"))
            .expect("parse golden JSON");
    assert_eq!(golden.len(), 100);

    let mut worst_prob_err = 0.0_f64;
    let mut worst_feat_err = 0.0_f32;

    for g in &golden {
        let stroke: Vec<Point2> = g.stroke.iter().map(|p| Point2::new(p[0], p[1])).collect();

        // 1. Idiomatic analyzer parity
        let res = analyzer.match_results(&stroke);
        let max_prob = res.iter().map(|r| r.probability).fold(f64::NEG_INFINITY, f64::max);
        let sum_prob: f64 = res.iter().map(|r| r.probability).sum();
        let best_name = res
            .iter()
            .max_by(|a, b| a.probability.total_cmp(&b.probability))
            .expect("non-empty")
            .name
            .clone();

        worst_prob_err = worst_prob_err.max((max_prob - g.max_prob).abs());
        assert!(
            (max_prob - g.max_prob).abs() < 1e-6,
            "seed {}: maxProb rust={max_prob} vs legacy={}",
            g.seed,
            g.max_prob
        );
        assert!(
            (sum_prob - g.sum_prob).abs() < 1e-5,
            "seed {}: sumProb rust={sum_prob} vs legacy={}",
            g.seed,
            g.sum_prob
        );
        assert_eq!(best_name, g.best_name, "seed {} bestName mismatch", g.seed);

        // 2. SoA TemplateBank parity against idiomatic analyzer
        let (soa_idx, soa_best) = bank.score_all_into(&stroke, &mut ws, &mut soa_scores).unwrap();
        assert!((soa_best - max_prob).abs() < 1e-9);
        assert_eq!(bank.name(soa_idx), best_name);

        // 3. TemplateTurnEvidence.Turn parity
        let turn = TemplateTurnEvidence::turn(&stroke);
        assert!(
            (turn - g.turn).abs() < 1e-5,
            "seed {}: turn rust={turn} vs legacy={}",
            g.seed,
            g.turn
        );

        // 4. TouchPadTipTapRecognizer parity
        let mut rng = XorShift64::new(g.seed);
        let len = rng.next_range(8, 36);
        let _start_x = 200.0 + rng.next_f64() * 400.0;
        let _start_y = 200.0 + rng.next_f64() * 400.0;
        let mut angle = rng.next_f64() * std::f64::consts::PI * 2.0;
        let turn_rate = (rng.next_f64() - 0.5) * 0.35;
        for _ in 0..len {
            let _ = angle;
            angle += turn_rate + (rng.next_f64() - 0.5) * 0.15;
            let _step = 15.0 + rng.next_f64() * 25.0;
        }
        let tap_x = 0.30 + if rng.next_f64() > 0.5 { 0.25 } else { -0.25 };
        let mut tiptap = TouchPadTipTapRecognizer::new();
        let _ = tiptap.update(&[TipTapContact { id: 1, x: 0.30, y: 0.50 }], 100, None);
        let t2 = tiptap.update(
            &[
                TipTapContact { id: 1, x: 0.30, y: 0.50 },
                TipTapContact { id: 2, x: tap_x, y: 0.50 },
            ],
            250,
            None,
        );
        let t3 = tiptap.update(&[TipTapContact { id: 1, x: 0.30, y: 0.50 }], 310, None);
        assert_eq!(t2.started, g.tip_tap_started, "seed {} tiptap started", g.seed);
        assert_eq!(t3.recognized, g.tip_tap_recognized, "seed {} tiptap recognized", g.seed);

        // 5. IntentFeatures 16-vector parity
        let mut frames = Vec::with_capacity(12);
        let (mut fx, mut fy) = (100.0, 100.0);
        for f in 0..12 {
            fx += 12.0 + rng.next_f64() * 18.0;
            fy += (rng.next_f64() - 0.3) * 20.0;
            frames.push(IntentFrame {
                milliseconds: (f as f64) * 16.0,
                points: vec![
                    IntentPoint { contact: 1, x: fx, y: fy },
                    IntentPoint { contact: 2, x: fx + 40.0, y: fy + 10.0 },
                ],
            });
        }
        let sample = IntentSample {
            version: 1,
            id: String::new(),
            session: String::new(),
            label: IntentLabel::Unknown,
            frames,
            previous_gap_ms: 500.0 + (g.seed as f64) * 10.0,
            candidate: None,
            prediction: None,
            blocked: false,
        };
        let feats = IntentFeatures::extract(&sample).expect("extract features");
        for (j, (&rv, &lv)) in feats.iter().zip(g.intent_features.iter()).enumerate() {
            let err = (rv - lv).abs();
            worst_feat_err = worst_feat_err.max(err);
            assert!(
                err < 1e-4,
                "seed {} feat[{j}] rust={rv} vs legacy={lv}",
                g.seed
            );
        }
    }
    eprintln!("Parity summary: worst_prob_err={worst_prob_err:.3e}, worst_feat_err={worst_feat_err:.3e}");
}

#[test]
fn legacy_nan_and_empty_bugs_are_eliminated() {
    // Coincident points used to produce NaN in C# PointPatternMath
    let coincident = vec![Point2::new(42, 42), Point2::new(42, 42), Point2::new(42, 42)];
    let bank = TemplateBank::from_strokes(100, vec![("dot".into(), coincident.clone())]);
    let mut ws = MatchWorkspace::new(100);
    let (_, prob) = bank.best_match(&coincident, &mut ws).unwrap();
    assert!(prob.is_finite());

    // Empty stroke must not panic
    let empty: Vec<Point2> = Vec::new();
    let (_, prob_empty) = bank.best_match(&empty, &mut ws).unwrap();
    assert_eq!(prob_empty, 0.0);
}

#[test]
fn default_actions_and_gestures_roundtrip() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let g_path = manifest_dir.join("../../assets/defaults/Gestures.gest");
    let a_path = manifest_dir.join("../../assets/defaults/Actions.gsa");
    let gm = GestureManager::load_from_file(&g_path).unwrap();
    assert!(gm.gestures().len() >= 20);
    let gm2 = GestureManager::from_json_str(&gm.to_json_string().unwrap()).unwrap();
    assert_eq!(gm.gestures().len(), gm2.gestures().len());

    let am = ApplicationManager::load_from_file(&a_path).unwrap();
    assert!(am.rules.len() >= 4);
    let edge_win = WindowContext {
        executable: "msedge.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "Bing".into(),
        is_fullscreen: false,
    };
    let act = am.find_action(&edge_win, "双指左滑").expect("edge action");
    assert_eq!(act.name, "前进");

    let am2 = ApplicationManager::from_json_str(&am.to_json_string().unwrap()).unwrap();
    assert_eq!(am.rules.len(), am2.rules.len());
}

#[test]
fn intent_trace_training_and_config_atomic_roundtrip() {
    let mut trace = IntentTrace::default();
    for i in 0..10 {
        trace.add(
            f64::from(i) * 16.0,
            vec![
                IntentPoint { contact: 1, x: f64::from(i) * 20.0, y: 50.0 },
                IntentPoint { contact: 2, x: f64::from(i) * 20.0 + 30.0, y: 60.0 },
            ],
        );
    }
    assert!(trace.finish().is_some());

    // Train model on synthetic Scroll vs Gesture sessions
    let mut samples = Vec::new();
    for i in 0..90 {
        let is_g = i >= 45;
        let frames: Vec<IntentFrame> = (0..12)
            .map(|f| IntentFrame {
                milliseconds: f64::from(f) * 16.0,
                points: vec![
                    IntentPoint {
                        contact: 1,
                        x: if is_g { (f64::from(f) * 0.25).cos() * 80.0 + 100.0 } else { 100.0 },
                        y: if is_g { (f64::from(f) * 0.25).sin() * 80.0 + 100.0 } else { 100.0 + f64::from(f) * 22.0 },
                    },
                    IntentPoint {
                        contact: 2,
                        x: if is_g { (f64::from(f) * 0.25).cos() * 80.0 + 140.0 } else { 140.0 },
                        y: if is_g { (f64::from(f) * 0.25).sin() * 80.0 + 100.0 } else { 100.0 + f64::from(f) * 22.0 },
                    },
                ],
            })
            .collect();
        samples.push(IntentSample {
            version: 1,
            id: format!("{i:032x}"),
            session: format!("s{}", i % 10),
            label: if is_g { IntentLabel::Gesture } else { IntentLabel::Scroll },
            frames,
            previous_gap_ms: if is_g { 1500.0 } else { 100.0 },
            candidate: None,
            prediction: None,
            blocked: false,
        });
    }
    let model = IntentModel::train(&samples).expect("train model");
    assert!(model.eligible_for_protection());

    // AppRule + Action smoke test
    let mut app_mgr = ApplicationManager::default();
    app_mgr.rules.push(AppRule {
        kind: AppTargetKind::User,
        name: "Test".into(),
        group: String::new(),
        match_using: MatchUsing::Executable,
        match_string: "code.exe".into(),
        is_regex: false,
        is_enabled: true,
        limit_number_of_fingers: 2,
        block_touch_input_threshold: 1,
        actions: vec![Action {
            name: "Save".into(),
            gesture_name: "S".into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: vec![CommandSpec {
                name: "Ctrl+S".into(),
                plugin_class: "HotKeyPlugin".into(),
                plugin_filename: String::new(),
                command_settings: r#"{"Control":true,"KeyCode":[83]}"#.into(),
                is_enabled: true,
            }],
            continuous_gesture: None,
            ignored_devices: 0,
        }],
    });
    assert!(app_mgr
        .find_action(&WindowContext { executable: "code".into(), ..Default::default() }, "S")
        .is_some());

    let cfg = AppConfig::default();
    assert!(cfg.recognition_enabled);
}

proptest! {
    #[test]
    fn point_pattern_scores_remain_finite_and_bounded(
        xs in prop::collection::vec(-2000_i32..2000, 1..40),
        ys in prop::collection::vec(-2000_i32..2000, 1..40),
    ) {
        let len = xs.len().min(ys.len());
        let stroke: Vec<Point2> = (0..len).map(|i| Point2::new(xs[i], ys[i])).collect();
        let bank = TemplateBank::from_strokes(100, vec![("prop".into(), stroke.clone())]);
        let mut ws = MatchWorkspace::new(100);
        let (_, prob) = bank.best_match(&stroke, &mut ws).unwrap();
        prop_assert!(prob.is_finite());
        prop_assert!((0.0..=100.0001).contains(&prob));
    }

    #[test]
    fn pie_layout_angles_always_normalized(count in 1_usize..16) {
        let items: Vec<PieItem> = (0..count)
            .map(|i| PieItem {
                name: format!("I{i}"),
                icon: String::new(),
                angle: None,
                kind: Default::default(),
                data: String::new(),
                children: vec![],
            })
            .collect();
        let angles = PieLayout::arrange(&items, Some(45.0));
        prop_assert_eq!(angles.len(), count);
        for a in angles {
            prop_assert!((0.0..360.0).contains(&a));
        }
    }
}
