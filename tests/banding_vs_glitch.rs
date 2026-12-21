//! Steady rolling-shutter banding is not reported as a glitch, while a black
//! frame, a one-frame tear and a brightness flash on top of it are found at
//! the right frame. The binary crate has no library target, so the modules
//! are included by path.

#[allow(dead_code, clippy::all)]
#[path = "../src/banding.rs"]
mod banding;
#[allow(dead_code, clippy::all)]
#[path = "../src/glitch.rs"]
mod glitch;

use glitch::{Config, Finder, GLITCH_THRESHOLD, Report};

const W: u32 = 320;
const H: u32 = 240;
const FRAMES: u32 = 60;
/// Band spacing in region rows (the model's line time is derived from it).
const SPACING: f32 = 48.0;
/// Peak gain modulation of the bands before the model's contrast factor.
const STRENGTH: f32 = 0.30;

/// (name, camera fps, display Hz)
const CASES: [(&str, f32, f32); 4] = [
    ("56fps-60Hz", 56.0, 60.0),
    ("30fps-60Hz", 30.0, 60.0),
    ("48fps-60Hz", 48.0, 60.0),
    ("60fps-59.94Hz", 60.0, 59.94),
];

fn hash(x: u32, y: u32) -> u32 {
    let mut h = x
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(y.wrapping_mul(0x85EB_CA6B));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 13)
}

/// Static UI-like picture with text-ish bars, in 40..200.
fn picture(x: u32, y: u32) -> f32 {
    if y < H / 10 {
        return 200.0;
    }
    let line = 12;
    let row = y / line;
    let len = 30 + hash(row, 7) % (W - 60);
    if y % line < 8 && x > 10 && x < 10 + len {
        160.0 - (hash(x / 3, row) % 50) as f32
    } else {
        40.0
    }
}

struct Sim {
    model: banding::BandPrediction,
    tl: f32,
    fi: f32,
    hz: f32,
}

impl Sim {
    fn new(fps: f32, hz: f32) -> Sim {
        // Line time chosen so the spacing at the display rate is SPACING rows.
        let tl = 1.0 / (hz * SPACING);
        let fi = 1.0 / fps;
        // Half a refresh of exposure leaves a visible band (contrast 0.64).
        let model = banding::predict(tl, fi, 0.5 / hz, hz);
        Sim { model, tl, fi, hz }
    }

    /// Frame `n`, rows exposed at `n * Tf + y * tl`, plus +-1 level noise.
    fn frame(&self, n: u32) -> Vec<u8> {
        let mut v = vec![0u8; (W * H) as usize];
        for y in 0..H {
            let t = n as f64 * self.fi as f64 + y as f64 * self.tl as f64;
            let ph = 2.0 * std::f64::consts::PI * self.hz as f64 * t;
            let gain = 1.0 + (STRENGTH * self.model.contrast) as f64 * ph.cos();
            for x in 0..W {
                let noise = (hash(x + n * 977, y) % 3) as f64 - 1.0;
                let p = picture(x, y) as f64 * gain + noise;
                v[(y * W + x) as usize] = p.clamp(0.0, 255.0) as u8;
            }
        }
        v
    }

    fn profile(&self, n: u32) -> Vec<f32> {
        let f = self.frame(n);
        (0..H as usize)
            .map(|y| {
                f[y * W as usize..(y + 1) * W as usize]
                    .iter()
                    .map(|&b| b as f32)
                    .sum::<f32>()
                    / W as f32
            })
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Glitch {
    None,
    Black,
    Tear,
    Flash,
}

const AT: u32 = 31;

fn run(sim: &Sim, g: Glitch) -> Report {
    let mut finder = Finder::new(Config::default());
    let us = (sim.fi as f64 * 1e6) as u64;
    for n in 0..FRAMES {
        let mut f = sim.frame(n);
        if n == AT {
            match g {
                Glitch::None => {}
                Glitch::Black => f.fill(0),
                Glitch::Tear => {
                    // Rows 100..140 come from a horizontally shifted copy.
                    for y in 100..140usize {
                        let row = f[y * W as usize..(y + 1) * W as usize].to_vec();
                        for x in 0..W as usize {
                            f[y * W as usize + x] = row[(x + 37) % W as usize];
                        }
                    }
                }
                Glitch::Flash => {
                    for p in f.iter_mut() {
                        *p = (*p as f32 * 2.0 + 30.0).min(255.0) as u8;
                    }
                }
            }
        }
        finder.push(n, n as u64 * us, W, H, &f);
    }
    finder.finish()
}

fn worst(r: &Report) -> f32 {
    r.events.iter().map(|e| e.score).fold(0.0, f32::max)
}

#[test]
fn glitch_banding_only_reports_no_events() {
    for (name, fps, hz) in CASES {
        let sim = Sim::new(fps, hz);
        let r = run(&sim, Glitch::None);
        let glitches: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.score >= GLITCH_THRESHOLD)
            .collect();
        println!(
            "{name}: model drift {:+.2} rows/frame contrast {:.2}; baseline median {:.3} p95 {:.3} max {:.3}; events {:?}; banding {:?}",
            sim.model.drift_rows_per_frame,
            sim.model.contrast,
            r.baseline.median,
            r.baseline.p95,
            r.baseline.max,
            r.events
                .iter()
                .map(|e| (e.seq, e.score, e.classification.class.as_str()))
                .collect::<Vec<_>>(),
            r.banding
        );
        assert!(
            glitches.is_empty(),
            "{name}: banding reported as glitch: {:?}",
            glitches
                .iter()
                .map(|e| (e.seq, e.score))
                .collect::<Vec<_>>()
        );
        assert!(
            r.events.iter().all(|e| !e.classification.class.is_glitch()),
            "{name}: an event classified as glitch"
        );
    }
}

#[test]
fn glitch_injected_on_banding_is_found_at_the_right_frame() {
    for (name, fps, hz) in CASES {
        let sim = Sim::new(fps, hz);
        let p95 = run(&sim, Glitch::None).baseline.p95;
        for g in [Glitch::Black, Glitch::Tear, Glitch::Flash] {
            let r = run(&sim, g);
            println!(
                "{name} {g:?}: events {:?}",
                r.events
                    .iter()
                    .map(|e| (
                        e.seq,
                        e.score,
                        e.kind.as_str(),
                        e.classification.class.as_str()
                    ))
                    .collect::<Vec<_>>()
            );
            let top = r
                .events
                .first()
                .unwrap_or_else(|| panic!("{name} {g:?}: no event"));
            assert_eq!(top.seq, AT, "{name} {g:?}: wrong frame");
            assert!(
                top.score >= GLITCH_THRESHOLD,
                "{name} {g:?}: score {} below threshold",
                top.score
            );
            assert!(
                top.score > 4.0 * p95.max(0.1),
                "{name} {g:?}: score {} not well above banding p95 {p95}",
                top.score
            );
            assert!(
                top.classification.class.is_glitch(),
                "{name} {g:?}: classified {}",
                top.classification.class.as_str()
            );
            let others = r
                .events
                .iter()
                .filter(|e| e.seq != AT && e.score >= GLITCH_THRESHOLD)
                .count();
            assert_eq!(others, 0, "{name} {g:?}: extra glitch events");
        }
    }
}

#[test]
fn glitch_band_position_matches_the_model() {
    // Moving cases: the finder's drift is the model's, modulo the period.
    for (name, fps, hz) in CASES {
        let sim = Sim::new(fps, hz);
        let r = run(&sim, Glitch::None);
        let m = sim.model;
        // The model-side estimator on the row profiles.
        // The static picture has its own row structure (text lines); remove
        // each row's temporal mean so only what moves between frames is left.
        let mut profiles: Vec<Vec<f32>> = (0..24).map(|n| sim.profile(n)).collect();
        for y in 0..H as usize {
            let mean = profiles.iter().map(|p| p[y]).sum::<f32>() / profiles.len() as f32;
            profiles.iter_mut().for_each(|p| p[y] -= mean);
        }
        let est = banding::estimate(&profiles);
        println!("{name}: estimate {est:?}");
        // Static or nearly static bands leave nothing after the mean removal.
        if m.drift_rows_per_frame.abs() > 1.0 {
            assert!(
                (est.spacing_rows - m.spacing_rows).abs() < 0.1 * m.spacing_rows,
                "{name}: spacing {} vs {}",
                est.spacing_rows,
                m.spacing_rows
            );
            assert!(
                (est.drift_rows_per_frame - m.drift_rows_per_frame).abs() < 0.15 * m.spacing_rows,
                "{name}: estimate drift {} vs model {}",
                est.drift_rows_per_frame,
                m.drift_rows_per_frame
            );
            assert!(r.banding.is_some(), "{name}: finder saw no banding");
        }
        match r.banding {
            Some(b) => {
                assert!(
                    (b.period_rows - m.spacing_rows).abs() < 0.15 * m.spacing_rows,
                    "{name}: finder period {} vs {}",
                    b.period_rows,
                    m.spacing_rows
                );
                let d =
                    (b.drift_rows_per_frame - m.drift_rows_per_frame).rem_euclid(m.spacing_rows);
                let d = d.min(m.spacing_rows - d);
                println!(
                    "{name}: finder drift {:+.2}, model {:+.2}, diff mod period {d:.2}",
                    b.drift_rows_per_frame, m.drift_rows_per_frame
                );
                assert!(d < 0.15 * m.spacing_rows, "{name}: drift mismatch");
            }
            None => println!(
                "{name}: finder reports no banding (drift {:+.2})",
                m.drift_rows_per_frame
            ),
        }
    }
}

#[test]
fn glitch_static_band_is_identical_in_every_frame() {
    let sim = Sim::new(30.0, 60.0);
    assert_eq!(sim.model.drift_rows_per_frame, 0.0);
    let a = sim.profile(3);
    let b = sim.profile(40);
    let worst = a
        .iter()
        .zip(&b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max);
    assert!(worst < 2.0, "static band changed between frames: {worst}");
    let _ = worst_of(&run(&sim, Glitch::None));
}

fn worst_of(r: &Report) -> f32 {
    worst(r)
}
