//! Measured banding on synthetic rolling-shutter frames (AM62P region size).
//!
//! A panel refreshing at 60 Hz is read out row by row. Row `y` of frame `k`
//! samples the panel at `t = k / fps + y * row_time`, so the dark band has a
//! spatial period of `1 / (panel_hz * row_time)` rows and moves by
//! `-panel_hz / fps` periods per frame (wrapped to half a period). The tests
//! compare `refresh_measure::measure` with that prediction.

#[path = "../src/refresh_measure.rs"]
mod refresh_measure;

use refresh_measure::*;

const W: usize = 520;
const H: usize = 510;
/// Row readout time of the (synthetic) sensor mode: 120 rows per 60 Hz cycle.
const ROW_TIME: f64 = 1.0 / (60.0 * 120.0);
const N_FRAMES: usize = 24;

/// Tiny deterministic noise source (uniform, roughly +-`amp`).
struct Noise(u64);
impl Noise {
    fn next(&mut self, amp: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f64 / (1u64 << 31) as f64 * 2.0 - 1.0) * amp
    }
}

/// Panel brightness over one refresh cycle: bright with one dark band.
fn panel(phase: f64) -> f64 {
    let c = (2.0 * std::f64::consts::PI * phase).cos().max(0.0);
    200.0 - 110.0 * c.powi(4)
}

/// One rolling-shutter frame of a `panel_hz` panel at `fps`.
fn rs_frame(k: usize, panel_hz: f64, fps: f64, noise: f64, rng: &mut Noise) -> Vec<u8> {
    let mut v = Vec::with_capacity(W * H);
    for y in 0..H {
        let t = k as f64 / fps + y as f64 * ROW_TIME;
        let base = panel(panel_hz * t);
        for _ in 0..W {
            v.push((base + rng.next(noise)).round().clamp(0.0, 255.0) as u8);
        }
    }
    v
}

fn profiles(frames: &[Vec<u8>]) -> Vec<Vec<f64>> {
    frames.iter().map(|f| row_profile(f, W, H)).collect()
}

fn rs_profiles(panel_hz: f64, fps: f64, noise: f64) -> Vec<Vec<f64>> {
    let mut rng = Noise(7);
    let frames: Vec<_> = (0..N_FRAMES)
        .map(|k| rs_frame(k, panel_hz, fps, noise, &mut rng))
        .collect();
    profiles(&frames)
}

/// Predicted (period rows, drift rows/frame, beat Hz).
fn predict(panel_hz: f64, fps: f64) -> (f64, f64, f64) {
    let period = 1.0 / (panel_hz * ROW_TIME);
    let cycles = panel_hz / fps; // panel cycles per frame
    let frac = cycles - cycles.round(); // in [-0.5, 0.5]
    // Band position moves opposite to the phase advance.
    (period, -frac * period, fps * frac.abs())
}

fn check(panel_hz: f64, fps: f64, noise: f64) {
    let r = measure(&rs_profiles(panel_hz, fps, noise), ROW_TIME, fps);
    let (period, drift, beat) = predict(panel_hz, fps);
    assert!(r.banding, "{panel_hz} Hz @ {fps} fps: {r:?}");
    assert!(
        (r.period_rows - period).abs() < 0.05 * period,
        "period {} vs {period}: {r:?}",
        r.period_rows
    );
    assert!(
        (r.drift_rows_per_frame - drift).abs() < 0.05 * period,
        "drift {} vs {drift}: {r:?}",
        r.drift_rows_per_frame
    );
    assert!(
        (r.beat_hz - beat).abs() < 0.05 * 60.0,
        "beat {} vs {beat}: {r:?}",
        r.beat_hz
    );
    assert!((r.band_hz - panel_hz).abs() < 0.05 * panel_hz, "{r:?}");
    assert!(r.steady(), "{r:?}");
    assert_eq!(r.pairs, N_FRAMES - 1);
}

#[test]
fn prediction_is_what_we_think() {
    let (p, d, b) = predict(60.0, 56.0);
    assert!((p - 120.0).abs() < 1e-9);
    assert!((b - 4.0).abs() < 1e-9);
    assert!((d + 120.0 * 4.0 / 56.0).abs() < 1e-9);
}

#[test]
fn panel_60hz_at_56fps_drifts_four_hz_beat() {
    check(60.0, 56.0, 3.0);
    let r = measure(&rs_profiles(60.0, 56.0, 3.0), ROW_TIME, 56.0);
    // Bands move up (negative) by 4/56 of a period per frame.
    assert!(r.drift_rows_per_frame < 0.0, "{r:?}");
}

#[test]
fn panel_60hz_at_30fps_is_locked() {
    // 2 refreshes per frame: bands stand still, beat 0.
    check(60.0, 30.0, 3.0);
    let r = measure(&rs_profiles(60.0, 30.0, 3.0), ROW_TIME, 30.0);
    assert!(
        r.drift_rows_per_frame.abs() < 0.5 && r.beat_hz < 0.2,
        "{r:?}"
    );
}

#[test]
fn panel_60hz_at_120fps_is_half_period_ambiguous() {
    // 0.5 refresh per frame: the band jumps half a period, up or down. The
    // drift sign is unknowable (and may flip per pair); the period and the
    // spatial band frequency are still right, and the beat is 60 Hz at most.
    let r = measure(&rs_profiles(60.0, 120.0, 3.0), ROW_TIME, 120.0);
    let (period, _, _) = predict(60.0, 120.0);
    assert!(r.banding, "{r:?}");
    assert!((r.period_rows - period).abs() < 0.05 * period, "{r:?}");
    assert!((r.band_hz - 60.0).abs() < 3.0, "{r:?}");
    assert!(r.beat_hz <= 60.0 + 1.0, "{r:?}");
}

#[test]
fn detuned_panel_at_30fps_beats_slowly() {
    // 59.94 Hz at 30 fps: 0.03 Hz beat, below one row per frame.
    check(59.94, 30.0, 3.0);
}

#[test]
fn detuned_panel_at_120fps_beats_slowly() {
    check(60.5, 120.0, 3.0);
}

#[test]
fn panel_at_56fps_is_found_with_heavy_noise() {
    // sigma ~ 17 per pixel; the row mean over 520 columns averages most out.
    check(60.0, 56.0, 30.0);
}

#[test]
fn fits_pattern_for_next_frame_and_breaks_on_corruption() {
    let (panel_hz, fps) = (60.0, 56.0);
    let mut rng = Noise(11);
    let frames: Vec<_> = (0..N_FRAMES + 1)
        .map(|k| rs_frame(k, panel_hz, fps, 3.0, &mut rng))
        .collect();
    let ps = profiles(&frames[..N_FRAMES]);
    let r = measure(&ps, ROW_TIME, fps);
    let next = row_profile(&frames[N_FRAMES], W, H);
    let fit = fits_band_pattern(&r, &ps[N_FRAMES - 1], &next);
    assert!(matches!(fit, PatternFit::Fits { .. }), "{fit:?}");

    // Tearing: the lower half is shown a frame late (band at another place).
    let mut torn = frames[N_FRAMES].clone();
    let stale = &frames[N_FRAMES - 3];
    torn[H / 2 * W..].copy_from_slice(&stale[H / 2 * W..]);
    let fit = fits_band_pattern(&r, &ps[N_FRAMES - 1], &row_profile(&torn, W, H));
    assert!(matches!(fit, PatternFit::Breaks { .. }), "{fit:?}");
}

#[test]
fn steady_screen_has_no_banding() {
    let mut rng = Noise(3);
    let frames: Vec<Vec<u8>> = (0..N_FRAMES)
        .map(|_| {
            (0..W * H)
                .map(|_| (120.0 + rng.next(3.0)).round() as u8)
                .collect()
        })
        .collect();
    let r = measure(&profiles(&frames), ROW_TIME, 56.0);
    assert!(!r.banding, "{r:?}");
}

#[test]
fn steady_ui_with_layout_has_no_banding() {
    // Static UI: header, list rows, footer. No change over time.
    let mut f = vec![230u8; W * H];
    f[..40 * W].fill(40);
    for row in (60..H - 40).step_by(70) {
        f[row * W..(row + 30) * W].fill(180);
    }
    f[(H - 40) * W..].fill(60);
    let p = row_profile(&f, W, H);
    let r = measure(&vec![p; N_FRAMES], ROW_TIME, 56.0);
    // A static layout is not a *drifting* pattern; even if the period is
    // picked up the drift must be zero.
    assert!(!r.banding || r.drift_rows_per_frame.abs() < 0.25, "{r:?}");
}

#[test]
fn smooth_fade_animation_has_no_banding() {
    // Whole-screen fade: brightness changes, no row structure.
    let frames: Vec<Vec<u8>> = (0..N_FRAMES)
        .map(|k| vec![(60 + 6 * k) as u8; W * H])
        .collect();
    let r = measure(&profiles(&frames), ROW_TIME, 56.0);
    assert!(!r.banding, "{r:?}");
}

#[test]
fn smooth_vertical_gradient_scroll_has_no_banding() {
    // A slow vertical gradient that scrolls by 2 rows per frame.
    let frames: Vec<Vec<u8>> = (0..N_FRAMES)
        .map(|k| {
            let mut v = Vec::with_capacity(W * H);
            for y in 0..H {
                let l = 40.0 + 170.0 * (((y + 2 * k) % H) as f64 / H as f64);
                v.extend(std::iter::repeat_n(l as u8, W));
            }
            v
        })
        .collect();
    let r = measure(&profiles(&frames), ROW_TIME, 56.0);
    assert!(!r.banding, "{r:?}");
}

#[test]
fn smooth_moving_block_has_no_banding() {
    // A bright 60-row window sliding down 5 rows per frame.
    let frames: Vec<Vec<u8>> = (0..N_FRAMES)
        .map(|k| {
            let mut v = vec![50u8; W * H];
            let top = 20 + 5 * k;
            v[top * W..(top + 60) * W].fill(200);
            v
        })
        .collect();
    let r = measure(&profiles(&frames), ROW_TIME, 56.0);
    assert!(!r.banding, "{r:?}");
}

/// AM62P flicker: the whole screen drops to ~55% for ~2.5 display frames
/// (camera frames here are 1:1 with display frames at 60 fps for simplicity).
fn dip_sequence(textured: bool) -> Vec<Vec<f64>> {
    let mut rng = Noise(5);
    (0..N_FRAMES)
        .map(|k| {
            let scale = match k {
                10 | 11 => 0.55,
                12 => 0.8, // half-lit transition frame
                _ => 1.0,
            };
            let f: Vec<u8> = (0..H)
                .flat_map(|y| {
                    let base = if textured && y % 100 < 10 {
                        90.0
                    } else {
                        160.0
                    };
                    let row_scale = if k == 12 && y >= H / 2 { 0.55 } else { scale };
                    let v = (base * row_scale + rng.next(2.0)).round() as u8;
                    std::iter::repeat_n(v, W)
                })
                .collect();
            row_profile(&f, W, H)
        })
        .collect()
}

#[test]
fn whole_screen_dip_on_flat_screen_is_not_banding() {
    let r = measure(&dip_sequence(false), ROW_TIME, 60.0);
    assert!(!r.banding, "{r:?}");
}

#[test]
fn whole_screen_dip_on_static_layout_has_no_drift() {
    let r = measure(&dip_sequence(true), ROW_TIME, 60.0);
    assert!(!r.banding || r.drift_rows_per_frame.abs() < 0.25, "{r:?}");
}

#[test]
fn dip_inside_a_banded_recording_keeps_the_measurement() {
    // Bands at 56 fps with a 2.5-frame whole-screen dip in the middle: the
    // measured drift must stay near the prediction (dip frames may be
    // dropped from the drift pairs but not poison the mean).
    let (panel_hz, fps) = (60.0, 56.0);
    let mut rng = Noise(9);
    let frames: Vec<Vec<u8>> = (0..N_FRAMES)
        .map(|k| {
            let mut f = rs_frame(k, panel_hz, fps, 3.0, &mut rng);
            if k == 10 || k == 11 {
                f.iter_mut().for_each(|v| *v = (*v as f64 * 0.55) as u8);
            }
            f
        })
        .collect();
    let r = measure(&profiles(&frames), ROW_TIME, fps);
    let (period, drift, _) = predict(panel_hz, fps);
    assert!(r.banding, "{r:?}");
    assert!((r.period_rows - period).abs() < 0.05 * period, "{r:?}");
    assert!(
        (r.drift_rows_per_frame - drift).abs() < 0.05 * period,
        "{r:?}"
    );
}

#[test]
fn describe_texts_are_distinct() {
    let a = describe(PatternFit::NoBanding);
    let b = describe(PatternFit::Fits { correlation: 1.0 });
    let c = describe(PatternFit::Breaks { correlation: 0.0 });
    assert!(a != b && b != c && a != c);
}
