//! Benchmark runner comparing idiomatic Safe Rust vs SoA Zero-Alloc + PGO/LTO
//! on the exact 2000-iteration x 86-template workload used for the legacy .NET 9 baseline.

use gs_core::{
    GestureManager, MatchWorkspace, Point2, PointPatternAnalyzer, PointsPatternSet, TemplateBank,
    TemplateTurnEvidence, XorShift64,
};
use std::path::Path;
use std::time::Instant;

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

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "soa".into());
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let gest_path = manifest_dir.join("../../assets/defaults/Gestures.gest");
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

    let bank = TemplateBank::from_strokes(
        100,
        pattern_sets
            .iter()
            .map(|p| (p.name.clone(), p.points.clone()))
            .collect(),
    );
    let mut analyzer = PointPatternAnalyzer::new(pattern_sets, 100);
    let mut ws = MatchWorkspace::new(100);
    let mut scores = Vec::with_capacity(bank.len());

    // Warmup
    for w in 0..50_u64 {
        let mut r = XorShift64::new(w + 1);
        let s = gen_stroke(&mut r, 24);
        let _ = bank.score_all_into(&s, &mut ws, &mut scores);
    }

    let mut acc = 0.0_f64;
    let start = Instant::now();
    for iter in 0..2000_u64 {
        let mut rng = XorShift64::new((iter % 100) + 1);
        let stroke = gen_stroke(&mut rng, 24);
        if mode == "idiomatic" {
            let res = analyzer.match_results(&stroke);
            acc += res[0].probability;
        } else {
            let _ = bank.score_all_into(&stroke, &mut ws, &mut scores);
            acc += scores[0];
        }
        acc += TemplateTurnEvidence::turn(&stroke) * 0.0;
    }
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    println!("RUST_BENCH mode={mode} wall_ms={elapsed_ms:.3} acc={acc:.4} templates={}", bank.len());
}
