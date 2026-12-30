//! Comprehensive per-feature micro & end-to-end benchmark suite.

use gs_core::{
    AppConfig, AppRule, AppTargetKind, ApplicationManager, GestureManager, IntentFeatures,
    IntentFrame, IntentLabel, IntentModel, IntentPoint, IntentSample, IntentTrace, MatchUsing,
    MatchWorkspace, PieItem, PieItemKind, PieLayout, Point2, TemplateBank, TipTapContact,
    TouchPadTipTapRecognizer, WindowContext, XorShift64,
};
use gs_daemon::DaemonState;
use gs_daemon::service::MousePreview;
use gs_i18n::Translator;
use gs_plugins::{
    CommandContext, HotKeySettings, MouseActionSettings, PlatformActuator, PluginKind,
    RunCommandSettings, VolumeMethod,
};
use std::hint::black_box;
use std::time::Instant;

struct NoopActuator;
impl PlatformActuator for NoopActuator {
    fn send_hotkey(&self, _: &HotKeySettings) -> Result<(), String> { Ok(()) }
    fn send_text(&self, _: &str) -> Result<(), String> { Ok(()) }
    fn send_mouse(&self, _: &MouseActionSettings, _: (i32, i32)) -> Result<(), String> { Ok(()) }
    fn launch_path(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn run_script(&self, _: &RunCommandSettings) -> Result<(), String> { Ok(()) }
    fn open_default_browser(&self) -> Result<(), String> { Ok(()) }
    fn adjust_volume(&self, _: VolumeMethod, _: i32) -> Result<(), String> { Ok(()) }
    fn adjust_brightness(&self, _: i32, _: i32) -> Result<(), String> { Ok(()) }
    fn media_command(&self, _: PluginKind) -> Result<(), String> { Ok(()) }
    fn window_command(&self, _: PluginKind) -> Result<(), String> { Ok(()) }
    fn smart_browser_or_window(&self, _: PluginKind, _: bool) -> Result<(), String> { Ok(()) }
    fn notify(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn toggle_touch_keyboard(&self) -> Result<(), String> { Ok(()) }
    fn toggle_recognition(&self, _: bool) -> Result<(), String> { Ok(()) }
}

fn gen_stroke(rng: &mut XorShift64, len: usize) -> Vec<Point2> {
    let mut pts = Vec::with_capacity(len);
    let mut x = 200.0 + rng.next_f64() * 400.0;
    let mut y = 200.0 + rng.next_f64() * 400.0;
    let mut angle = rng.next_f64() * std::f64::consts::PI * 2.0;
    let turn_rate = (rng.next_f64() - 0.5) * 0.35;
    for _ in 0..len {
        pts.push(Point2::new(x.round() as i32, y.round() as i32));
        angle += turn_rate + (rng.next_f64() - 0.5) * 0.15;
        let step = 15.0 + rng.next_f64() * 25.0;
        x += angle.cos() * step;
        y += angle.sin() * step;
    }
    pts
}

fn make_intent_samples() -> Vec<IntentSample> {
    let mut out = Vec::with_capacity(120);
    for i in 0..120_usize {
        let is_gesture = i >= 60;
        let sess = format!("s-{}", i % 12);
        let mut frames = Vec::with_capacity(16);
        for t in 0..16_usize {
            let ms = (t as f64) * 14.0;
            let (x, y) = if is_gesture {
                let a = (t as f64) * 0.35;
                (100.0 + a.cos() * 40.0 + (t as f64) * 4.0, 100.0 + a.sin() * 40.0)
            } else {
                (100.0 + (t as f64) * 0.5, 100.0 + (t as f64) * 12.0)
            };
            frames.push(IntentFrame {
                milliseconds: ms,
                points: vec![
                    IntentPoint { contact: 1, x, y },
                    IntentPoint { contact: 2, x: x + 22.0, y },
                ],
            });
        }
        out.push(IntentSample {
            version: 1,
            id: format!("id-{i}"),
            session: sess,
            label: if is_gesture { IntentLabel::Gesture } else { IntentLabel::Scroll },
            frames,
            previous_gap_ms: 420.0,
            candidate: None,
            prediction: None,
            blocked: false,
        });
    }
    out
}

fn time_calls(n: usize, mut run: impl FnMut(usize) -> bool) -> (f64, usize) {
    let started = Instant::now();
    let hits = (0..n).filter(|&i| run(i)).count();
    (started.elapsed().as_secs_f64() * 1e6 / n as f64, hits)
}

// Preview growing mouse strokes against the combined mouse/touch library.
// Keep setup and sample generation outside the measured loops.
fn bench_mouse(touch: &GestureManager, jitter: bool) {
    let mut gestures =
        GestureManager::from_json_str(include_str!("../../../assets/defaults/MouseGestures.gest"))
            .expect("load mouse gestures");
    let apps = ApplicationManager::from_json_str(include_str!(
        "../../../assets/defaults/MouseActions.gsa"
    ))
    .expect("load mouse actions");
    let mut strokes: Vec<_> = gestures
        .gestures()
        .iter()
        .map(|g| g.point_patterns[0].points.clone())
        .collect();
    if jitter {
        let mut rng = XorShift64::new(19_488_790);
        for point in strokes.iter_mut().flatten().flatten() {
            point.x += 1200 + rng.next_range(-3, 4);
            point.y += 600 + rng.next_range(-3, 4);
        }
    }
    let frames: Vec<_> = strokes
        .iter()
        .flat_map(|s| (2..=s[0].len()).map(|n| [s[0][..n].to_vec()]))
        .collect();
    for g in touch.gestures() {
        gestures.upsert_gesture(g.clone());
    }
    let win = WindowContext {
        executable: "chrome.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "GestureSign - Chrome".into(),
        is_fullscreen: false,
    };
    let preview = MousePreview::new(&apps, &win);
    let mut daemon = DaemonState::new(AppConfig::default(), gestures, apps);
    for ordered in [false, true] {
        daemon.config.is_order_by_location = ordered;
        let mut preview_frame = |i: usize| {
            let hint = preview.recognize(
                &mut daemon.gestures,
                black_box(&frames[i % frames.len()]),
                &daemon.config,
                daemon.capture.mode,
            );
            black_box(hint).is_some()
        };
        time_calls(frames.len(), &mut preview_frame);
        let (preview_us, hints) = time_calls(25 * frames.len(), preview_frame);
        let mut release = |i: usize| {
            let result = daemon.process_completed_strokes(
                black_box(&strokes[i % strokes.len()]),
                &win,
                None,
                i as u64 * 1000,
                &NoopActuator,
            );
            black_box(result).execution.is_some()
        };
        time_calls(strokes.len(), &mut release);
        let (release_us, executed) = time_calls(5_000, release);
        println!(
            "9_mouse ordered={ordered} jitter={jitter} preview_us={preview_us:.3} release_us={release_us:.3} hints={hints}/{} executed={executed}/5000",
            25 * frames.len()
        );
    }
}

fn main() {
    let gm_base =
        GestureManager::from_json_str(include_str!("../../../assets/defaults/Gestures.gest"))
            .expect("load gestures");
    let mut am =
        ApplicationManager::from_json_str(include_str!("../../../assets/defaults/Actions.gsa"))
            .expect("load actions");
    am.rules.push(AppRule {
        kind: AppTargetKind::User,
        name: "RegexBrowser".into(),
        group: String::new(),
        match_using: MatchUsing::TitleAndExecutable,
        match_string: r".*(chrome|msedge|firefox).*".into(),
        is_regex: true,
        is_enabled: true,
        limit_number_of_fingers: 1,
        block_touch_input_threshold: 0,
        actions: Vec::new(),
    });

    // 1. TemplateBank
    let mut flat_tpls = Vec::new();
    for g in gm_base.gestures() {
        for pat in &g.point_patterns {
            for (idx, s) in pat.points.iter().enumerate() {
                flat_tpls.push((format!("{}#{idx}", g.name), s.clone()));
            }
        }
    }
    let bank = TemplateBank::from_strokes(100, flat_tpls);
    let strokes: Vec<Vec<Point2>> = (0..100).map(|i| gen_stroke(&mut XorShift64::new(i + 1), 24)).collect();
    let mut ws = MatchWorkspace::new(100);
    let mut scores = Vec::with_capacity(bank.len());
    let t0 = Instant::now();
    let mut acc1 = 0.0_f64;
    for i in 0..2000_usize {
        if let Some((_, p)) = bank.score_all_into(&strokes[i % 100], &mut ws, &mut scores) {
            acc1 += p;
        }
    }
    let ms1 = t0.elapsed().as_secs_f64() * 1000.0;

    let t0 = Instant::now();
    let mut acc1_best = 0.0_f64;
    for i in 0..2000_usize {
        if let Some((_, p)) = bank.best_match(&strokes[i % 100], &mut ws) {
            acc1_best += p;
        }
    }
    let ms1_best = t0.elapsed().as_secs_f64() * 1000.0;

    // 2. GestureManager::match_capture (full multi-stage pipeline on library with real perturbed capture)
    let mut gm = gm_base.clone();
    let cap_2f: Vec<Vec<Point2>> = gm_base
        .gestures()
        .iter()
        .find(|g| g.name == "双指左滑")
        .map(|g| {
            g.point_patterns[0]
                .points
                .iter()
                .map(|s| s.iter().enumerate().map(|(k, p)| Point2::new(p.x + (k as i32 % 3) - 1, p.y)).collect())
                .collect()
        })
        .unwrap_or_else(|| vec![strokes[0].clone(), strokes[1].clone()]);
    let t0 = Instant::now();
    let mut acc2 = 0.0_f64;
    for i in 0..1000_usize {
        let m = gm.match_capture(black_box(&cap_2f), None, true, false, (i as u64) * 1000);
        acc2 += m.total_score;
    }
    let ms2 = t0.elapsed().as_secs_f64() * 1000.0;

    // 3. ApplicationManager::find_action & matches_window (Regex + Executable + Title)
    let win = WindowContext {
        executable: "msedge.exe".into(),
        class_name: "Chrome_WidgetWin_1".into(),
        title: "GitHub - Microsoft Edge".into(),
        is_fullscreen: false,
    };
    let t0 = Instant::now();
    let mut acc3 = 0_usize;
    for _ in 0..10_000_usize {
        if am.find_action(black_box(&win), "双指左滑").is_some() {
            acc3 += 1;
        }
    }
    let ms3 = t0.elapsed().as_secs_f64() * 1000.0;

    // 4. TouchPadTipTapRecognizer::update (100k HID frames with real hold->tap->release->reset cycle)
    let mut tt = TouchPadTipTapRecognizer::new();
    let t0 = Instant::now();
    let mut acc4 = 0_usize;
    for i in 0..100_000_usize {
        let cycle = i % 11;
        let t = (i as i64) * 20;
        let res = match cycle {
            0..=6 | 9 => tt.update(&[TipTapContact { id: 1, x: 0.3, y: 0.5 }], t, None),
            7..=8 => tt.update(
                &[
                    TipTapContact { id: 1, x: 0.3, y: 0.5 },
                    TipTapContact { id: 2, x: 0.6, y: 0.5 },
                ],
                t,
                None,
            ),
            _ => tt.update(&[], t, None),
        };
        if res.recognized.is_some() {
            acc4 += 1;
        }
    }
    let ms4 = t0.elapsed().as_secs_f64() * 1000.0;

    // 5. IntentFeatures::extract + IntentModel::train + score
    let samples = make_intent_samples();
    let t0 = Instant::now();
    let mut acc5 = 0.0_f64;
    for i in 0..5000_usize {
        let f = IntentFeatures::extract(black_box(&samples[i % samples.len()])).expect("feats");
        acc5 += f64::from(f[0]);
    }
    let ms5_extract = t0.elapsed().as_secs_f64() * 1000.0;

    let t0 = Instant::now();
    let model = IntentModel::train(black_box(&samples)).expect("train");
    let ms5_train = t0.elapsed().as_secs_f64() * 1000.0;

    // 6. PieLayout::arrange (10k solves)
    let pie_items: Vec<PieItem> = (0..8)
        .map(|i| PieItem {
            name: format!("I{i}"),
            icon: String::new(),
            angle: if i % 3 == 0 { Some((i as f64) * 45.0) } else { None },
            kind: PieItemKind::Hotkey,
            data: "Ctrl+C".into(),
            children: Vec::new(),
        })
        .collect();
    let t0 = Instant::now();
    let mut acc6 = 0.0_f64;
    for _ in 0..10_000_usize {
        let out = PieLayout::arrange(black_box(&pie_items), Some(180.0));
        acc6 += out[0];
    }
    let ms6 = t0.elapsed().as_secs_f64() * 1000.0;

    // 7. gs-i18n Translator init + lookup
    let t0 = Instant::now();
    let mut acc7 = 0_usize;
    for i in 0..500_usize {
        let tr = Translator::for_locale(if i % 2 == 0 { "zh-CN" } else { "en-US" }, None);
        acc7 += tr.t("Actions").len();
    }
    let ms7_init = t0.elapsed().as_secs_f64() * 1000.0;
    let tr = Translator::for_locale("zh-CN", None);
    let t0 = Instant::now();
    for _ in 0..200_000_usize {
        acc7 += tr.t(black_box("Actions")).len();
    }
    let ms7_lookup = t0.elapsed().as_secs_f64() * 1000.0;

    // 8. End-to-end DaemonState::process_completed_strokes (1k runs)
    let mut daemon = DaemonState::new(AppConfig::default(), gm_base, am);
    daemon.intent_model = Some(model);
    let mut trace = IntentTrace::default();
    for (ti, fr) in samples[80].frames.iter().enumerate() {
        trace.add((ti as f64) * 14.0, fr.points.clone());
    }
    let no_act = NoopActuator;
    let _ = CommandContext::default();
    let t0 = Instant::now();
    let mut acc8 = 0_usize;
    for i in 0..1000_usize {
        let o = daemon.process_completed_strokes(black_box(&cap_2f), black_box(&win), Some(&trace), (i as u64) * 1000, &no_act);
        if o.execution.is_some() || o.suppressed_reason.is_some() {
            acc8 += 1;
        }
    }
    let ms8 = t0.elapsed().as_secs_f64() * 1000.0;

    println!("1_template_bank_ms={ms1:.3} 1b_best_match_ms={ms1_best:.3} acc={acc1:.1} acc_best={acc1_best:.1}");
    println!("2_gesture_manager_ms={ms2:.3} acc={acc2:.1}");
    println!("3_app_rule_match_ms={ms3:.3} acc={acc3}");
    println!("4_tiptap_100k_ms={ms4:.3} acc={acc4}");
    println!("5a_intent_extract_5k_ms={ms5_extract:.3} acc={acc5:.1}");
    println!("5b_intent_train_ms={ms5_train:.3}");
    println!("6_pie_layout_10k_ms={ms6:.3} acc={acc6:.1}");
    println!("7a_i18n_init_500_ms={ms7_init:.3} 7b_lookup_200k_ms={ms7_lookup:.3} acc={acc7}");
    println!("8_daemon_e2e_1k_ms={ms8:.3} acc={acc8}");
    bench_mouse(&daemon.gestures, false);
    bench_mouse(&daemon.gestures, true);
}
