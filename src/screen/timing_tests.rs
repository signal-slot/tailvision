// SPDX-License-Identifier: MIT
//! Machine-independent detection timing (`tv02_timing`).
//!
//! Detection must stay fast enough for a Pi Zero W, which is not available
//! here, so speed is checked on the host against a recorded baseline. Raw
//! milliseconds differ between machines, so every time is divided by the time
//! of a fixed reference workload measured on the same machine just before
//! (resizing scene01 to 480 px with Triangle filtering 20 times plus one Canny
//! pass; median of 5). The baseline holds these normalized values.
//!
//! Run (release only, debug is far too slow):
//!   cargo test --release tv02_timing -- --include-ignored --nocapture
//!
//! Every file in tests/fixtures is timed (found by globbing, so frames added
//! later are included): `detect_all` with min_area_ratio 0.05 and 0.02, and for
//! scenes 01-03 also `detect` with 0.05. A fixture/call without a baseline is
//! reported but not judged. An entry fails when it exceeds
//! `1.5 * baseline + 0.1` reference units.
//!
//! Re-recording: on a quiet machine, in release mode, run
//!   TV_TIMING_RECORD=1 cargo test --release tv02_timing -- --include-ignored --nocapture
//! and paste the printed `const BASELINE` over the one below. Re-record only
//! when the detector is meant to change speed (and say so in the commit).

use super::*;
use std::time::Instant;

/// (fixture file, call, normalized time in reference units).
///
/// The scene entries are from the commit that added this harness. The tv02_*
/// entries are the detector BEFORE the small-panel work (small_candidates,
/// refine, plausibility): recorded in a scratch worktree of commit
/// bd813d7ce4529d2c5a1713f1df477b68d7c62155 (which has none of that work) with
/// the tv02 jpgs copied in. Scene numbers measured in that same run were within
/// about 15% of the recorded ones (normalisation transfers).
const BASELINE: &[(&str, &str, f64)] = &[
    ("scene01_dark_ui_slint.png", "detect_all_0.05", 0.454),
    ("scene01_dark_ui_slint.png", "detect_all_0.02", 1.08),
    ("scene01_dark_ui_slint.png", "detect_0.05", 0.174),
    ("scene02_dashboard_dark.png", "detect_all_0.05", 0.386),
    ("scene02_dashboard_dark.png", "detect_all_0.02", 0.382),
    ("scene02_dashboard_dark.png", "detect_0.05", 0.175),
    ("scene03_bright_tablet_bezel.png", "detect_all_0.05", 0.359),
    ("scene03_bright_tablet_bezel.png", "detect_all_0.02", 0.386),
    ("scene03_bright_tablet_bezel.png", "detect_0.05", 0.163),
    ("scene04_three_screens_wide.jpg", "detect_all_0.05", 0.529),
    ("scene04_three_screens_wide.jpg", "detect_all_0.02", 0.59),
    ("scene05_three_screens_lit.jpg", "detect_all_0.05", 0.116),
    ("scene05_three_screens_lit.jpg", "detect_all_0.02", 0.12),
    ("tv02_01.jpg", "detect_all_0.05", 0.072),
    ("tv02_01.jpg", "detect_all_0.02", 0.072),
    ("tv02_02.jpg", "detect_all_0.05", 0.063),
    ("tv02_02.jpg", "detect_all_0.02", 0.068),
    ("tv02_03.jpg", "detect_all_0.05", 0.058),
    ("tv02_03.jpg", "detect_all_0.02", 0.068),
    ("tv02_04.jpg", "detect_all_0.05", 0.059),
    ("tv02_04.jpg", "detect_all_0.02", 0.063),
    ("tv02_baseline_debug.jpg", "detect_all_0.05", 0.048),
    ("tv02_baseline_debug.jpg", "detect_all_0.02", 0.059),
];

const RUNS: usize = 3;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn ms_of(mut f: impl FnMut()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1000.0
}

/// Median of 5 runs of the fixed reference workload, in ms.
fn reference_ms(scene01: &RgbImage) -> f64 {
    let (w, h) = scene01.dimensions();
    let nh = (h as f32 * 480.0 / w as f32).round().max(1.0) as u32;
    median(
        (0..5)
            .map(|_| {
                ms_of(|| {
                    let mut last = None;
                    for _ in 0..20 {
                        last = Some(imageops::resize(
                            scene01,
                            480,
                            nh,
                            imageops::FilterType::Triangle,
                        ));
                    }
                    let gray = imageops::grayscale(&last.unwrap());
                    std::hint::black_box(canny(&gray, 30.0, 90.0));
                })
            })
            .collect(),
    )
}

#[test]
#[ignore = "timing: run with --release"]
fn tv02_timing() {
    if cfg!(debug_assertions) {
        println!(
            "tv02_timing: not judging in a debug build (baselines are release numbers); \
             run with --release"
        );
        return;
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("png" | "jpg" | "jpeg")
            )
        })
        .collect();
    files.sort();
    let record = std::env::var_os("TV_TIMING_RECORD").is_some();

    let scene01 = image::open(format!("{dir}/scene01_dark_ui_slint.png"))
        .unwrap()
        .to_rgb8();
    let reference = reference_ms(&scene01);
    println!("reference workload: {reference:.2} ms (= 1.00 unit)");
    println!(
        "{:<34} {:<18} {:>9} {:>10} {:>10} {:>7}",
        "fixture", "call", "ms", "norm", "baseline", "ratio"
    );

    let mut measured: Vec<(String, String, f64)> = Vec::new();
    let mut failures = Vec::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let frame = image::open(&path).unwrap().to_rgb8();
        let wide =
            name.starts_with("scene04") || name.starts_with("scene05") || name.starts_with("tv02_");
        let lens = wide.then(|| crate::lens::IMX708_WIDE.at(frame.width(), frame.height(), None));
        let single = name.starts_with("scene01")
            || name.starts_with("scene02")
            || name.starts_with("scene03");

        type Call<'a> = (&'a str, Box<dyn Fn() + 'a>);
        let mut calls: Vec<Call> = Vec::new();
        for (call, ratio) in [("detect_all_0.05", 0.05f32), ("detect_all_0.02", 0.02)] {
            let (f, l) = (&frame, lens.as_ref());
            calls.push((
                call,
                Box::new(move || {
                    let _ = std::hint::black_box(detect_all(f, ratio, l));
                }),
            ));
        }
        if single {
            let (f, l) = (&frame, lens.as_ref());
            calls.push((
                "detect_0.05",
                Box::new(move || {
                    let _ = std::hint::black_box(detect(f, 0.05, l));
                }),
            ));
        }
        for (call, run) in calls {
            let ms = median((0..RUNS).map(|_| ms_of(&run)).collect());
            let norm = ms / reference;
            let base = BASELINE
                .iter()
                .find(|b| b.0 == name && b.1 == call)
                .map(|b| b.2);
            match base {
                Some(b) => {
                    let ratio = norm / b;
                    println!("{name:<34} {call:<18} {ms:>9.1} {norm:>10.3} {b:>10.3} {ratio:>7.2}");
                    if !record && norm > 1.5 * b + 0.1 {
                        failures.push(format!(
                            "{name} {call}: {norm:.3} units > 1.5 x {b:.3} + 0.1"
                        ));
                    }
                }
                None => println!(
                    "{name:<34} {call:<18} {ms:>9.1} {norm:>10.3} {:>10} {:>7}",
                    "-", "-"
                ),
            }
            measured.push((name.clone(), call.to_string(), norm));
        }
    }

    if record {
        println!("\nconst BASELINE: &[(&str, &str, f64)] = &[");
        for (n, c, v) in &measured {
            println!("    ({n:?}, {c:?}, {v:.3}),");
        }
        println!("];");
        return;
    }
    if cfg!(debug_assertions) {
        println!(
            "\nthe time budget is not judged in debug builds (run with --release); {} over budget",
            failures.len()
        );
        return;
    }
    assert!(
        failures.is_empty(),
        "detection got slower:\n{}",
        failures.join("\n")
    );
}
