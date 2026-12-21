// SPDX-License-Identifier: MIT
//! Measures rolling-shutter / refresh banding from row profiles.
//!
//! A refresh beat between the camera and the LCD shows up as horizontal bands
//! whose position drifts steadily from frame to frame. That is not a glitch.
//! This module takes successive screen-region luma frames, reduces each to a
//! row-mean profile (mean removed), estimates the dominant band period in
//! rows (DFT over the profile) and the drift between consecutive frames in
//! rows per frame (cross-correlation), and reports the implied beat
//! frequency and how steady the drift is. [`fits_band_pattern`] then says
//! whether one more frame still follows that pattern or breaks it.
//!
//! Sign convention: a positive drift means the pattern moves towards higher
//! row indices (down the image) from one frame to the next.

#![allow(dead_code)]

use std::f64::consts::PI;

/// Bands weaker than this (RMS of the profile, luma levels) are noise.
const MIN_RMS: f64 = 0.75;
/// Share of the profile's energy the dominant frequency must carry.
const MIN_POWER_SHARE: f64 = 0.25;
/// Shortest band period considered, in rows.
const MIN_PERIOD_ROWS: f64 = 4.0;
/// The profile must hold at least this many band periods.
const MIN_CYCLES: f64 = 1.5;
/// Normalised correlation a frame needs to count as following the pattern.
const FIT_THRESHOLD: f64 = 0.7;

/// Row means of an 8-bit luma frame (`width` x `height`, tightly packed)
/// with the overall mean removed. Empty for degenerate input.
pub fn row_profile(luma: &[u8], width: usize, height: usize) -> Vec<f64> {
    if width == 0 || height == 0 || luma.len() < width * height {
        return Vec::new();
    }
    let mut p: Vec<f64> = luma
        .chunks_exact(width)
        .take(height)
        .map(|r| r.iter().map(|&v| v as f64).sum::<f64>() / width as f64)
        .collect();
    let m = p.iter().sum::<f64>() / p.len() as f64;
    p.iter_mut().for_each(|v| *v -= m);
    p
}

fn rms(p: &[f64]) -> f64 {
    if p.is_empty() {
        return 0.0;
    }
    (p.iter().map(|v| v * v).sum::<f64>() / p.len() as f64).sqrt()
}

/// Dominant spatial period of a profile, in rows, with the share of the
/// profile's energy carried by that frequency. `None` if nothing periodic.
pub fn dominant_period(profile: &[f64]) -> Option<(f64, f64)> {
    let n = profile.len();
    if n < 8 || rms(profile) < MIN_RMS {
        return None;
    }
    let total: f64 = profile.iter().map(|v| v * v).sum();
    let f_min = MIN_CYCLES / n as f64;
    let f_max = 1.0 / MIN_PERIOD_ROWS;
    let steps = n * 8;
    let share_at = |s: usize| -> f64 {
        let f = f_min + (f_max - f_min) * s as f64 / steps as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in profile.iter().enumerate() {
            let (sn, cs) = (2.0 * PI * f * i as f64).sin_cos();
            re += v * cs;
            im += v * sn;
        }
        // Power share of a pure tone: 2|X|^2 / (n * sum x^2).
        2.0 * (re * re + im * im) / (n as f64 * total)
    };
    // Coarse pass on every COARSE-th grid point (spacing is a fraction of the
    // spectral main-lobe width 1/n), then the full grid around the best few.
    const COARSE: usize = 8;
    let mut coarse: Vec<(f64, usize)> = (0..=steps)
        .step_by(COARSE)
        .map(|s| (share_at(s), s))
        .collect();
    coarse.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut best = (0.0f64, 0.0f64); // (power, freq)
    let mut done = std::collections::HashSet::new();
    for &(_, c) in coarse.iter().take(3) {
        for s in c.saturating_sub(COARSE - 1)..=(c + COARSE - 1).min(steps) {
            if !done.insert(s) {
                continue;
            }
            let share = share_at(s);
            if share > best.0 {
                best = (share, f_min + (f_max - f_min) * s as f64 / steps as f64);
            }
        }
    }
    (best.0 >= MIN_POWER_SHARE).then(|| (1.0 / best.1, best.0))
}

/// Normalised correlation of `cur[i]` with `prev[i - shift]` over the rows
/// both cover; `prev` is sampled with linear interpolation.
fn corr_at(prev: &[f64], cur: &[f64], shift: f64) -> f64 {
    let n = cur.len().min(prev.len());
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for (i, &c) in cur.iter().enumerate().take(n) {
        let x = i as f64 - shift;
        if x < 0.0 || x > (n - 1) as f64 {
            continue;
        }
        let lo = x.floor() as usize;
        let hi = (lo + 1).min(n - 1);
        let t = x - lo as f64;
        let p = prev[lo] * (1.0 - t) + prev[hi] * t;
        sab += c * p;
        saa += c * c;
        sbb += p * p;
    }
    if saa <= 0.0 || sbb <= 0.0 {
        0.0
    } else {
        sab / (saa * sbb).sqrt()
    }
}

/// Shift of `cur` relative to `prev` in rows (positive = towards higher
/// rows) within `±max_shift`, and the correlation there.
pub fn estimate_shift(prev: &[f64], cur: &[f64], max_shift: f64) -> Option<(f64, f64)> {
    if prev.len() != cur.len() || prev.len() < 8 {
        return None;
    }
    let m = max_shift.floor() as i64;
    let (mut best_s, mut best_c) = (0i64, f64::NEG_INFINITY);
    for s in -m..=m {
        let c = corr_at(prev, cur, s as f64);
        if c > best_c {
            best_c = c;
            best_s = s;
        }
    }
    if !best_c.is_finite() {
        return None;
    }
    // Parabolic refinement around the integer peak.
    let (a, b, c) = (
        corr_at(prev, cur, (best_s - 1) as f64),
        best_c,
        corr_at(prev, cur, (best_s + 1) as f64),
    );
    let denom = a - 2.0 * b + c;
    let off = if denom < 0.0 {
        (0.5 * (a - c) / denom).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    Some((best_s as f64 + off, best_c))
}

/// Result of [`measure`].
#[derive(Debug, Clone, PartialEq)]
pub struct RefreshReport {
    /// Whether steady banding was found at all.
    pub banding: bool,
    /// Band period in rows (0 when no banding).
    pub period_rows: f64,
    /// Mean drift in rows per frame, signed.
    pub drift_rows_per_frame: f64,
    /// Variance of the per-pair drift (rows²); small = steady.
    pub drift_variance: f64,
    /// Drift beat in Hz: `fps * |drift| / period`.
    pub beat_hz: f64,
    /// Spatial band frequency in Hz: `1 / (period * row_time)`, the alias of
    /// the LCD refresh against the row clock. 0 if the row time is unknown.
    pub band_hz: f64,
    /// Number of frame pairs the drift came from.
    pub pairs: usize,
}

impl RefreshReport {
    fn none() -> Self {
        RefreshReport {
            banding: false,
            period_rows: 0.0,
            drift_rows_per_frame: 0.0,
            drift_variance: 0.0,
            beat_hz: 0.0,
            band_hz: 0.0,
            pairs: 0,
        }
    }

    /// Drift is steady if its std-dev is under a quarter of a row, or under
    /// 20% of the mean drift.
    pub fn steady(&self) -> bool {
        let sd = self.drift_variance.sqrt();
        self.banding && (sd <= 0.25 || sd <= 0.2 * self.drift_rows_per_frame.abs())
    }
}

/// Measure banding from row profiles (see [`row_profile`]) of successive
/// frames. Each profile must come from [`row_profile`] (mean removed): the
/// period search and the shift correlation assume zero-mean input, and a DC
/// offset would swamp the spectrum. `row_time_s` is the sensor's row readout
/// time, `fps` the frame rate. Needs at least three frames to say anything
/// about steadiness.
pub fn measure(profiles: &[Vec<f64>], row_time_s: f64, fps: f64) -> RefreshReport {
    if profiles.len() < 2 {
        return RefreshReport::none();
    }
    // Period: average the per-frame estimates that agree (median).
    let mut periods: Vec<f64> = profiles
        .iter()
        .filter_map(|p| dominant_period(p).map(|(per, _)| per))
        .collect();
    if periods.len() * 2 < profiles.len() {
        return RefreshReport::none();
    }
    periods.sort_by(|a, b| a.total_cmp(b));
    let period = periods[periods.len() / 2];

    let mut drifts = Vec::new();
    for w in profiles.windows(2) {
        if let Some((s, _)) =
            estimate_shift(&w[0], &w[1], period / 2.0).filter(|&(_, c)| c >= FIT_THRESHOLD)
        {
            drifts.push(s);
        }
    }
    if drifts.is_empty() {
        return RefreshReport::none();
    }
    let n = drifts.len() as f64;
    let mean = drifts.iter().sum::<f64>() / n;
    let var = drifts.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / n;
    RefreshReport {
        banding: true,
        period_rows: period,
        drift_rows_per_frame: mean,
        drift_variance: var,
        beat_hz: fps * mean.abs() / period,
        band_hz: if row_time_s > 0.0 {
            1.0 / (period * row_time_s)
        } else {
            0.0
        },
        pairs: drifts.len(),
    }
}

/// How a frame relates to the measured band pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PatternFit {
    /// No banding was measured, so there is no pattern to fit.
    NoBanding,
    /// The frame matches the previous one shifted by the predicted drift.
    Fits { correlation: f64 },
    /// It does not: a real glitch candidate.
    Breaks { correlation: f64 },
}

/// Does `cur` follow the steady band pattern given `prev`? The prediction is
/// `prev` shifted by the report's drift.
pub fn fits_band_pattern(report: &RefreshReport, prev: &[f64], cur: &[f64]) -> PatternFit {
    if !report.banding || prev.len() != cur.len() || prev.len() < 8 {
        return PatternFit::NoBanding;
    }
    let c = corr_at(prev, cur, report.drift_rows_per_frame);
    if c >= FIT_THRESHOLD {
        PatternFit::Fits { correlation: c }
    } else {
        PatternFit::Breaks { correlation: c }
    }
}

/// Plain-language verdict for a reporter.
pub fn describe(fit: PatternFit) -> &'static str {
    match fit {
        PatternFit::NoBanding => "no banding measured",
        PatternFit::Fits { .. } => "banding, steady drift",
        PatternFit::Breaks { .. } => "breaks the band pattern",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: usize = 120;
    const W: usize = 16;

    fn frame(period: f64, phase_rows: f64, amp: f64) -> Vec<u8> {
        let mut v = Vec::new();
        for y in 0..H {
            let l = 128.0 + amp * (2.0 * PI * (y as f64 - phase_rows) / period).sin();
            v.extend(std::iter::repeat_n(l.round() as u8, W));
        }
        v
    }

    fn profiles(drift: f64, n: usize) -> Vec<Vec<f64>> {
        (0..n)
            .map(|i| row_profile(&frame(24.0, drift * i as f64, 20.0), W, H))
            .collect()
    }

    #[test]
    fn measures_drifting_bands() {
        let r = measure(&profiles(3.0, 10), 20e-6, 30.0);
        assert!(r.banding);
        assert!((r.period_rows - 24.0).abs() < 2.4, "{r:?}");
        assert!((r.drift_rows_per_frame - 3.0).abs() < 0.3, "{r:?}");
        assert!((r.beat_hz - 30.0 * 3.0 / 24.0).abs() < 0.4, "{r:?}");
        assert!(r.steady());
        let up = measure(&profiles(-3.0, 10), 20e-6, 30.0);
        assert!((up.drift_rows_per_frame + 3.0).abs() < 0.3, "{up:?}");
    }

    #[test]
    fn flat_frames_have_no_banding() {
        let flat = row_profile(&vec![100u8; W * H], W, H);
        let r = measure(&[flat.clone(), flat.clone(), flat.clone()], 20e-6, 30.0);
        assert!(!r.banding);
        assert_eq!(fits_band_pattern(&r, &flat, &flat), PatternFit::NoBanding);
    }

    #[test]
    fn follows_pattern_and_breaks_on_black_band() {
        let ps = profiles(3.0, 8);
        let r = measure(&ps, 20e-6, 30.0);
        let next = row_profile(&frame(24.0, 3.0 * 8.0, 20.0), W, H);
        let fit = fits_band_pattern(&r, &ps[7], &next);
        assert!(matches!(fit, PatternFit::Fits { .. }), "{fit:?}");
        assert_eq!(describe(fit), "banding, steady drift");

        let mut bad = frame(24.0, 3.0 * 8.0, 20.0);
        bad[40 * W..70 * W].fill(0);
        let fit = fits_band_pattern(&r, &ps[7], &row_profile(&bad, W, H));
        assert!(matches!(fit, PatternFit::Breaks { .. }), "{fit:?}");
        assert_eq!(describe(fit), "breaks the band pattern");
    }

    #[test]
    fn degenerate_input() {
        assert!(row_profile(&[], 0, 0).is_empty());
        assert!(!measure(&[], 1e-5, 30.0).banding);
    }
}
