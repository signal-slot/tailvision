//! High-gain dark scene (tailvision-01 watches the AM62P at ~304 gain): a dim
//! screen region with heavy per-pixel noise. Noise alone must not be reported
//! as a glitch; a one-frame 30 % brightness dip every 2 s must still be.
//! 20 s at 30 fps, slow UI animation, fixed seed.

#[path = "../src/glitch.rs"]
mod glitch;

use glitch::{Config, Finder, Report};

const W: u32 = 200;
const H: u32 = 150;
const FPS: f64 = 30.0;
const SECONDS: f64 = 20.0;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn unit(&mut self) -> f32 {
        (self.next() as f32 + 1.0) / (1u64 << 31) as f32
    }
    fn gauss(&mut self) -> f32 {
        let (a, b) = (self.unit(), self.unit());
        (-2.0 * a.ln()).sqrt() * (std::f32::consts::TAU * b).cos()
    }
}

/// Dim static content, mean luma about 30.
fn background() -> Vec<f32> {
    let mut v = vec![0f32; (W * H) as usize];
    for y in 0..H {
        for x in 0..W {
            let mut l = 22.0 + 14.0 * (x as f32 / W as f32);
            if (15..70).contains(&y) && (10..90).contains(&x) {
                l = 40.0;
            }
            if (85..135).contains(&y) && (100..180).contains(&x) {
                l = 18.0 + ((x / 10 + y / 10) % 2) as f32 * 10.0;
            }
            v[(y * W + x) as usize] = l;
        }
    }
    v
}

/// `sigma_at_30`: noise standard deviation at luma 30 (shot noise scales with
/// sqrt of the signal, plus a read-noise floor of 30 %).
fn synth(sigma_at_30: f32, dip: bool, seed: u64) -> Vec<Vec<u8>> {
    let mut rng = Rng(seed);
    let bg = background();
    let table: Vec<f32> = (0..65_521).map(|_| rng.gauss()).collect();
    let n = (FPS * SECONDS) as u32;
    (0..n)
        .map(|i| {
            // A dip of one frame every 2 s (60 frames), starting at 1 s.
            let hit = dip && i >= 30 && (i - 30) % 60 == 0;
            let gain = if hit { 0.7 } else { 1.0 };
            // Slow UI animation: a 24x16 block drifting about 1 px/frame.
            let bx = 20 + (i as i32 * 5 / 4) % 150;
            let noff = rng.next() as usize % table.len();
            let mut out = Vec::with_capacity(bg.len());
            for y in 0..H as i32 {
                for x in 0..W as i32 {
                    let moving = (60..76).contains(&y) && (bx..bx + 24).contains(&x);
                    let l = if moving {
                        55.0
                    } else {
                        bg[(y as u32 * W + x as u32) as usize]
                    };
                    let sig = sigma_at_30 * (0.3 + 0.7 * (l * gain / 30.0).sqrt());
                    let nz =
                        table[(noff + (y as usize * W as usize + x as usize) * 7) % table.len()];
                    out.push((l * gain + sig * nz).round().clamp(0.0, 255.0) as u8);
                }
            }
            out
        })
        .collect()
}

fn analyse(frames: &[Vec<u8>]) -> Report {
    let mut f = Finder::new(Config { max_events: 64 });
    for (i, fr) in frames.iter().enumerate() {
        f.push(i as u32, (i as f64 * 1e6 / FPS) as u64, W, H, fr);
    }
    f.finish()
}

fn glitches(r: &Report) -> Vec<&glitch::Event> {
    r.events
        .iter()
        .filter(|e| e.score >= glitch::GLITCH_THRESHOLD)
        .collect()
}

/// (label, sigma at luma 30): gain 1x, 8x, 32x.
const LEVELS: [(&str, f32); 3] = [("1x", 1.5), ("8x", 4.2), ("32x", 8.5)];

#[test]
fn noise_alone_is_not_a_glitch() {
    for (label, sigma) in LEVELS {
        let r = analyse(&synth(sigma, false, 11));
        let max = r.events.iter().map(|e| e.score).fold(0.0f32, f32::max);
        println!(
            "noise only {label}: sigma {sigma}, baseline median {:.2} p95 {:.2} max {:.2}, max event score {max:.2} (threshold {})",
            r.baseline.median,
            r.baseline.p95,
            r.baseline.max,
            glitch::GLITCH_THRESHOLD
        );
        assert_eq!(glitches(&r).len(), 0, "{label}: {}", r.summary());
    }
}

fn dip_run(label: &str, sigma: f32) -> (usize, usize) {
    let r = analyse(&synth(sigma, true, 12));
    let injected: Vec<u32> = (0..10).map(|k| 30 + 60 * k).collect();
    let g = glitches(&r);
    let found = injected
        .iter()
        .filter(|&&f| g.iter().any(|e| (e.seq as i64 - f as i64).abs() <= 1))
        .count();
    let spurious = g
        .iter()
        .filter(|e| {
            !injected
                .iter()
                .any(|&f| (e.seq as i64 - f as i64).abs() <= 1)
        })
        .count();
    let min_ratio = g.iter().map(|e| e.score).fold(f32::MAX, f32::min) / r.baseline.p95.max(1e-3);
    println!(
        "dip {label}: sigma {sigma}, found {found}/10, spurious {spurious}, baseline p95 {:.2}, weakest score / p95 {min_ratio:.1}",
        r.baseline.p95
    );
    (found, spurious)
}

#[test]
fn dip_is_found_at_realistic_noise() {
    for (label, sigma) in LEVELS {
        let (found, spurious) = dip_run(label, sigma);
        assert_eq!(found, 10, "{label}: missed dips");
        assert_eq!(spurious, 0, "{label}: extra events");
    }
}

/// Where detection stops: sweep far beyond the realistic levels and print the
/// first sigma at which a dip is missed. Informational (ignored by default).
#[test]
#[ignore = "sweep to find the noise level where a 30 % dip is lost; run with --ignored --nocapture"]
fn dip_detection_limit_sweep() {
    for sigma in [12.0, 16.0, 24.0, 32.0, 48.0, 64.0] {
        let (found, spurious) = dip_run("sweep", sigma);
        if found < 10 || spurious > 0 {
            println!("detection degrades at sigma {sigma} (found {found}/10, spurious {spurious})");
            return;
        }
    }
    println!("no degradation up to sigma 64");
}
