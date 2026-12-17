//! Rolling-shutter / refresh-beat banding model.
//!
//! A rolling-shutter sensor (IMX708) exposes row `y` of frame `n` at
//! `n * frame_interval + y * line_time`. If the scene brightness flickers at
//! `f` Hz (LCD refresh, backlight PWM), row `y` of frame `n` sees flicker phase
//! `f * (n * Tf + y * tl)` cycles, so the frame shows horizontal bands that
//! move steadily from frame to frame. A real glitch breaks that steadiness.
//!
//! Part 1 ([`predict`]) computes what to expect; part 2 ([`estimate`]) looks
//! at measured per-row mean-luma profiles and reports whether a steady drifting
//! periodic pattern is present, so a caller can label a difference "banding"
//! (matches a steady pattern) or "glitch" (one frame breaks it, see
//! [`SteadyBands::break_frames`]).
//!
//! # Formulas
//! * band spacing (rows)  = `1 / (f * tl)`
//! * contrast factor      = `|sin(pi f E) / (pi f E)|` (fundamental of the flicker
//!   seen through a box exposure `E`; exactly 0 when `f * E` is an integer, i.e.
//!   the exposure covers a whole number of flicker periods). Harmonic `k` of a
//!   non-sinusoidal flicker is attenuated by `sinc(k f E)`.
//! * drift (rows/frame)   = `-wrap(f * Tf) * spacing`, `wrap` into (-0.5, 0.5].
//!   Negative = bands move towards row 0 (up) per frame. If `f * Tf` is an
//!   integer the bands stand still; at exactly 0.5 the direction is ambiguous.
//!
//! # Examples
//! 60 Hz panel, illustrative line time 25 us (spacing = 666.7 rows, so about
//! two bands in a 1296-row frame). `E` = exposure, contrast = factor above.
//!
//! | fps | E = 1 frame interval        | E = 1/60 s            | E = 1/120 s            | drift rows/frame |
//! |----:|-----------------------------|-----------------------|------------------------|-----------------:|
//! |  30 | f*E = 2.00, contrast 0      | f*E = 1, contrast 0   | f*E = .5, contrast .64 | 0 (static)       |
//! |  56 | f*E = 1.07, contrast 0.066  | f*E = 1, contrast 0   | f*E = .5, contrast .64 | -47.6            |
//! |  60 | f*E = 1.00, contrast 0      | f*E = 1, contrast 0   | f*E = .5, contrast .64 | 0 (static)       |
//! | 120 | f*E = 0.50, contrast 0.64   | f*E = 1, contrast 0   | f*E = .5, contrast .64 | +-333 (ambiguous)|
//!
//! So an exposure of 1/60 s (or any whole multiple) cancels 60 Hz banding at
//! any frame rate; "exposure = one frame interval" cancels it only when
//! `fps` divides 60 Hz (30, 60) and leaves faint drifting bands at 56 fps.
//! Static bands (drift 0) are still banding, not a glitch: they are identical
//! in every frame.

#![allow(dead_code)]

use std::f32::consts::PI;

/// Expected banding for a given sensor timing and flicker frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandPrediction {
    /// Distance between bright bands, in sensor rows.
    pub spacing_rows: f32,
    /// Remaining band contrast, 0 (cancelled) .. 1 (full), relative to a
    /// zero-length exposure.
    pub contrast: f32,
    /// Band movement in rows per frame (see module docs for sign).
    pub drift_rows_per_frame: f32,
}

/// Row time from the frame readout time and the number of rows read out.
pub fn line_time_s(readout_s: f32, lines: u32) -> f32 {
    readout_s / lines.max(1) as f32
}

/// Fraction `|sin(pi x)/(pi x)|` for `x = flicker_hz * exposure_s`.
pub fn contrast_factor(exposure_s: f32, flicker_hz: f32) -> f32 {
    let x = flicker_hz * exposure_s;
    if x.abs() < 1e-6 {
        return 1.0;
    }
    let c = ((PI * x).sin() / (PI * x)).abs();
    // sin(pi * integer) is not exactly 0 in f32; snap the cancellation.
    if (x - x.round()).abs() < 1e-4 && x.round() != 0.0 {
        0.0
    } else {
        c
    }
}

/// Predict banding. `line_time_s` is the time between exposures of
/// consecutive rows (see [`line_time_s`]).
pub fn predict(
    line_time_s: f32,
    frame_interval_s: f32,
    exposure_s: f32,
    flicker_hz: f32,
) -> BandPrediction {
    let spacing = 1.0 / (flicker_hz * line_time_s);
    let phi = flicker_hz as f64 * frame_interval_s as f64;
    let mut frac = phi - phi.round(); // [-0.5, 0.5]
    if frac <= -0.5 + 1e-9 {
        frac = 0.5;
    }
    if frac.abs() < 1e-6 {
        frac = 0.0;
    }
    BandPrediction {
        spacing_rows: spacing,
        contrast: contrast_factor(exposure_s, flicker_hz),
        drift_rows_per_frame: -(frac as f32) * spacing,
    }
}

/// Result of [`estimate`].
#[derive(Debug, Clone, PartialEq)]
pub struct SteadyBands {
    /// Dominant band spacing in rows (0 if no pattern found).
    pub spacing_rows: f32,
    /// Estimated drift in rows per frame (same sign convention as [`predict`]).
    pub drift_rows_per_frame: f32,
    /// 0..1: how steadily the pattern keeps its amplitude and phase step across
    /// all frames. About 1 = steady banding; low = noise or a frame broke it.
    pub steadiness: f32,
    /// Mean peak amplitude (luma units, per-row cosine amplitude).
    pub amplitude: f32,
    /// Frame indices `n` whose step `n-1 -> n` deviates from the typical phase
    /// step or amplitude (candidate glitch frames; includes the frame after).
    pub break_frames: Vec<usize>,
}

/// Steadiness at or above this is treated as banding.
pub const STEADY_THRESHOLD: f32 = 0.8;

impl SteadyBands {
    pub fn is_steady(&self) -> bool {
        self.steadiness >= STEADY_THRESHOLD && self.spacing_rows > 0.0
    }
}

/// Windowed single-frequency DFT of the mean-removed profile; `f` in cycles/row.
fn dft_at(p: &[f32], mean: f32, win: &[f32], f: f32) -> (f32, f32) {
    let w = 2.0 * std::f64::consts::PI * f as f64;
    let (sr, si) = (w.sin(), w.cos());
    // rotate by recurrence: z_k = e^{-i w k}
    let (mut cr, mut ci) = (1.0f64, 0.0f64);
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (k, &v) in p.iter().enumerate() {
        let x = ((v - mean) * win[k]) as f64;
        re += x * cr;
        im += x * ci;
        // multiply by e^{-iw}: (cr + i ci)(cos w - i sin w)
        let ncr = cr * si - ci * (-sr);
        let nci = ci * si + cr * (-sr);
        cr = ncr;
        ci = nci;
        if k % 256 == 255 {
            let n = (cr * cr + ci * ci).sqrt();
            cr /= n;
            ci /= n;
        }
    }
    (re as f32, im as f32)
}

/// Estimate a steady drifting periodic pattern from per-row mean-luma
/// profiles, one `Vec<f32>` per frame (all the same length, >= 16 rows, >= 3
/// frames). Searches spacings from 4 rows up to two thirds of the profile.
pub fn estimate(profiles: &[Vec<f32>]) -> SteadyBands {
    let none = SteadyBands {
        spacing_rows: 0.0,
        drift_rows_per_frame: 0.0,
        steadiness: 0.0,
        amplitude: 0.0,
        break_frames: vec![],
    };
    let n = match profiles.first() {
        Some(p) => p.len(),
        None => return none,
    };
    if n < 16 || profiles.len() < 3 || profiles.iter().any(|p| p.len() != n) {
        return none;
    }
    let win: Vec<f32> = (0..n)
        .map(|k| 0.5 - 0.5 * (2.0 * PI * (k as f32 + 0.5) / n as f32).cos())
        .collect();
    let wsum: f32 = win.iter().sum();
    let means: Vec<f32> = profiles
        .iter()
        .map(|p| p.iter().sum::<f32>() / n as f32)
        .collect();

    // Peak search on the summed power of up to 32 evenly picked frames.
    let step = (profiles.len() / 32).max(1);
    let picks: Vec<usize> = (0..profiles.len()).step_by(step).collect();
    let power = |f: f32| -> f32 {
        picks
            .iter()
            .map(|&i| {
                let (r, im) = dft_at(&profiles[i], means[i], &win, f);
                r * r + im * im
            })
            .sum()
    };
    let (fmin, fmax) = (1.5 / n as f32, 0.25f32);
    let df = 0.5 / n as f32;
    let (mut best_f, mut best_p) = (fmin, -1.0f32);
    let mut f = fmin;
    while f <= fmax {
        let p = power(f);
        if p > best_p {
            best_p = p;
            best_f = f;
        }
        f += df;
    }
    // refine
    let (lo, hi, fine) = ((best_f - df).max(fmin), (best_f + df).min(fmax), df / 8.0);
    let mut f = lo;
    while f <= hi {
        let p = power(f);
        if p > best_p {
            best_p = p;
            best_f = f;
        }
        f += fine;
    }

    // Per-frame complex amplitude at the peak.
    let z: Vec<(f32, f32)> = profiles
        .iter()
        .enumerate()
        .map(|(i, p)| dft_at(p, means[i], &win, best_f))
        .collect();
    let amp: Vec<f32> = z
        .iter()
        .map(|&(r, i)| (r * r + i * i).sqrt() * 2.0 / wsum)
        .collect();
    let mean_amp = amp.iter().sum::<f32>() / amp.len() as f32;
    if mean_amp < 1e-6 {
        return none;
    }
    let mut sorted = amp.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med_amp = sorted[sorted.len() / 2];

    // Phase steps between consecutive frames.
    let steps: Vec<(f32, f32)> = z
        .windows(2)
        .map(|w| {
            (
                w[1].0 * w[0].0 + w[1].1 * w[0].1,
                w[1].1 * w[0].0 - w[1].0 * w[0].1,
            )
        })
        .collect();
    let (sx, sy) = steps.iter().fold((0.0f32, 0.0f32), |a, &(r, i)| {
        let m = (r * r + i * i).sqrt().max(1e-12);
        (a.0 + r / m, a.1 + i / m)
    });
    // Circular median-ish reference step: the mean direction of the unit steps.
    let ref_step = sy.atan2(sx);
    let ang_dev = |s: (f32, f32)| -> f32 {
        let d = s.1.atan2(s.0) - ref_step;
        (d.sin()).atan2(d.cos()).abs()
    };
    // Robust reference: recompute from steps close to the mean direction.
    let good: Vec<&(f32, f32)> = steps.iter().filter(|s| ang_dev(**s) < 0.5).collect();
    let (gx, gy) = good.iter().fold((0.0f32, 0.0f32), |a, &&(r, i)| {
        let m = (r * r + i * i).sqrt().max(1e-12);
        (a.0 + r / m, a.1 + i / m)
    });
    let ref_step = if good.is_empty() {
        ref_step
    } else {
        gy.atan2(gx)
    };
    let ang_dev = |s: (f32, f32)| -> f32 {
        let d = s.1.atan2(s.0) - ref_step;
        (d.sin()).atan2(d.cos()).abs()
    };

    // Phase-coherence: how far each step is from the reference, and amplitude
    // dips below the median. Steadiness = 1 - worst-case penalty averaged.
    let mut break_frames = Vec::new();
    let mut penalty = 0.0f32;
    for (k, s) in steps.iter().enumerate() {
        let a_ratio = if med_amp > 0.0 {
            (amp[k].min(amp[k + 1]) / med_amp).min(1.0)
        } else {
            0.0
        };
        let dev = ang_dev(*s) / PI; // 0..1
        let bad = dev.max(1.0 - a_ratio);
        penalty += bad;
        if ang_dev(*s) > 0.5 || a_ratio < 0.5 {
            break_frames.push(k + 1);
        }
    }
    // One broken frame hurts two steps; weigh by the worst single deviation too.
    let mean_pen = penalty / steps.len() as f32;
    let min_ratio = amp.iter().cloned().fold(f32::MAX, f32::min) / med_amp.max(1e-12);
    let steadiness = ((1.0 - 4.0 * mean_pen).clamp(0.0, 1.0) * min_ratio.min(1.0)).clamp(0.0, 1.0);
    // Zero-amplitude frames also kill the step comparison; steadiness already 0 there.

    let s = 1.0 / best_f;
    let drift = -ref_step / (2.0 * PI) * s;
    SteadyBands {
        spacing_rows: s,
        drift_rows_per_frame: drift,
        steadiness,
        amplitude: mean_amp,
        break_frames,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth(rows: usize, frames: usize, spacing: f32, drift: f32, amp: f32) -> Vec<Vec<f32>> {
        (0..frames)
            .map(|n| {
                (0..rows)
                    .map(|y| {
                        100.0 + amp * (2.0 * PI * (y as f32 - drift * n as f32) / spacing).cos()
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn predicts_60hz_table_rows() {
        let tl = 25e-6;
        let p = predict(tl, 1.0 / 56.0, 1.0 / 56.0, 60.0);
        assert!((p.spacing_rows - 666.67).abs() < 0.1);
        assert!((p.drift_rows_per_frame + 47.6).abs() < 0.2, "{p:?}");
        assert!((p.contrast - 0.066).abs() < 0.002, "{p:?}");
        for fps in [30.0, 60.0] {
            let p = predict(tl, 1.0 / fps, 1.0 / fps, 60.0);
            assert_eq!(p.drift_rows_per_frame, 0.0);
            assert!(p.contrast < 1e-3);
        }
        let p = predict(tl, 1.0 / 120.0, 1.0 / 120.0, 60.0);
        assert!((p.contrast - 0.637).abs() < 0.002);
        assert!((p.drift_rows_per_frame.abs() - 333.3).abs() < 0.5);
    }

    #[test]
    fn exposure_multiple_cancels() {
        for k in 1..5 {
            assert!(contrast_factor(k as f32 / 60.0, 60.0) < 1e-3, "k={k}");
        }
        assert!((contrast_factor(0.0, 60.0) - 1.0).abs() < 1e-6);
        assert!(contrast_factor(1.5 / 60.0, 60.0) > 0.1);
    }

    #[test]
    fn line_time() {
        assert!((line_time_s(0.02, 800) - 25e-6).abs() < 1e-9);
    }

    #[test]
    fn recognises_drifting_bands() {
        for (sp, dr) in [(37.5f32, 5.0f32), (80.0, -9.0), (24.0, 0.0)] {
            let est = estimate(&synth(480, 24, sp, dr, 8.0));
            assert!((est.spacing_rows - sp).abs() / sp < 0.02, "{sp}: {est:?}");
            assert!((est.drift_rows_per_frame - dr).abs() < 0.4, "{dr}: {est:?}");
            assert!(est.steadiness > 0.9 && est.is_steady(), "{est:?}");
            assert!(est.break_frames.is_empty(), "{est:?}");
        }
    }

    #[test]
    fn matches_prediction() {
        let p = predict(25e-6, 1.0 / 56.0, 1.0 / 56.0, 60.0);
        let frames = synth(1296, 12, p.spacing_rows, p.drift_rows_per_frame, 5.0);
        let est = estimate(&frames);
        assert!(
            (est.drift_rows_per_frame - p.drift_rows_per_frame).abs() < 3.0,
            "{est:?} {p:?}"
        );
        assert!(est.is_steady());
    }

    #[test]
    fn black_frame_is_not_steady() {
        let mut f = synth(480, 24, 37.5, 5.0, 8.0);
        f[11] = vec![0.0; 480];
        let est = estimate(&f);
        assert!(!est.is_steady(), "{est:?}");
        assert!(est.break_frames.contains(&11), "{est:?}");
    }

    #[test]
    fn flat_and_noise_are_not_steady() {
        assert!(!estimate(&vec![vec![50.0; 200]; 10]).is_steady());
        let mut s = 12345u32;
        let noise: Vec<Vec<f32>> = (0..20)
            .map(|_| {
                (0..300)
                    .map(|_| {
                        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                        (s >> 16) as f32 / 65535.0 * 10.0
                    })
                    .collect()
            })
            .collect();
        assert!(!estimate(&noise).is_steady(), "{:?}", estimate(&noise));
        assert!(!estimate(&[]).is_steady());
    }
}
