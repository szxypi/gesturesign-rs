//! Run on Windows with cargo run -p gs-win32 --release --example mouse_trail_bench.
//! This displays a click-through trail. It does not send any mouse input.
//! Timings include layout, rasterization and Windows submission, excluding display scanout.

#[cfg(not(windows))]
fn main() {
    eprintln!("This benchmark requires Windows layered windows.");
}

#[cfg(windows)]
fn main() {
    use gs_core::Point2;
    use gs_win32::{ensure_process_dpi_aware, monitor_metrics_at};

    ensure_process_dpi_aware();
    let mon = monitor_metrics_at(100, 100);
    println!("{mon:?}");
    let (ox, oy, right, bottom) = mon.monitor_rect;
    let scale = f64::from(mon.dpi_scale);
    let point = |x: f64, y: f64| {
        Point2::new(
            ox + (x * scale).round() as i32,
            oy + (y * scale).round() as i32,
        )
    };
    let swipe: Vec<_> = (0..=24)
        .map(|i| point(140. + f64::from(i) * 12., 150.))
        .collect();
    let corner: Vec<_> = (0..=100)
        .map(|i| {
            let i = f64::from(i);
            point(180. + (i - 48.).max(0.) * 12., 120. + i.min(48.) * 12.)
        })
        .collect();
    let reverse: Vec<_> = (0..=100)
        .map(|i| {
            let i = f64::from(i);
            point(1300. - i * 11., 730. - i * 6.)
        })
        .collect();
    let ellipse: Vec<_> = (0..=480)
        .map(|i| {
            let angle = f64::from(i) * 0.044;
            point(750. + 610. * angle.cos(), 430. + 335. * angle.sin())
        })
        .collect();
    let dense: Vec<_> = (0..=2000)
        .map(|i| {
            let angle = f64::from(i) * 0.04;
            point(700. + 320. * angle.cos(), 430. + 320. * angle.sin())
        })
        .collect();
    let jump = [Point2::new(40, 40), Point2::new(right - 50, bottom - 80)];

    measure("swipe", &swipe, 1, true, 8);
    measure("L", &corner, 1, true, 1);
    measure("reverse", &reverse, 1, false, 1);
    measure("loop", &ellipse, 1, false, 1);
    measure("loop_hint", &ellipse, 1, true, 1);
    measure("dense", &dense[..=1000], 1, true, 1);
    measure("dense_batch", &dense, 2, true, 1);
    measure("jump", &jump, 1, false, 10);
}

#[cfg(windows)]
fn measure(name: &str, points: &[gs_core::Point2], step: usize, hint: bool, repeats: usize) {
    use gs_win32::{hide_trail_overlay, update_trail_overlay};
    use std::time::Instant;

    let frames = (points.len() - 1) / step;
    let mut means = Vec::with_capacity(5);
    let mut samples = Vec::with_capacity(frames * repeats * 5);
    // Warm up once. Include all resize frames in each of the five measured runs.
    for run in 0..=5 {
        let mut total = 0.0;
        for _ in 0..repeats {
            for end in (step..points.len()).step_by(step) {
                let label = (hint && end > 2).then_some("左滑 · 返回");
                let start = Instant::now();
                update_trail_overlay(&points[..=end], 0xdd00bfff, 9., label);
                let us = start.elapsed().as_secs_f64() * 1e6;
                total += us;
                if run > 0 {
                    samples.push(us);
                }
            }
            hide_trail_overlay();
        }
        if run > 0 {
            means.push(total / (frames * repeats) as f64);
        }
    }
    means.sort_by(f64::total_cmp);
    samples.sort_by(f64::total_cmp);
    println!(
        "{name:12} frames={frames} us/frame={:.3} p50={:.3} p95={:.3}",
        means[2],
        samples[samples.len() / 2],
        samples[samples.len() * 95 / 100]
    );
}
