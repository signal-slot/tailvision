// SPDX-License-Identifier: MIT
//! Small grayscale PNG timeline of per-frame glitch scores.
//!
//! The score line is max-pooled per pixel column, so a one-frame spike among
//! thousands of frames still shows as a full-height column. A dashed line marks
//! the baseline (p95), vertical lines mark events, ticks along the bottom mark
//! seconds. Log scale is used when the peak is more than 20x the baseline.
//! Takes plain slices; no text, no fonts.

use image::{ColorType, ImageEncoder, codecs::png::PngEncoder};

/// Default plot size.
#[allow(dead_code)]
pub const DEFAULT_WIDTH: u32 = 640;
#[allow(dead_code)]
pub const DEFAULT_HEIGHT: u32 = 120;

const BG: u8 = 255;
const FILL: u8 = 190;
const LINE: u8 = 0;
const BASE: u8 = 110;
const EVENT: u8 = 60;
const TICK_H: u32 = 6;

/// Render the timeline as PNG bytes. `events` carry a time (s) and a label
/// (the label is not drawn; it is accepted so callers can pass their list).
#[allow(dead_code)]
pub fn render(
    times_s: &[f32],
    scores: &[f32],
    baseline_p95: f32,
    events: &[(f32, &str)],
    width: u32,
    height: u32,
) -> Vec<u8> {
    let w = width.clamp(16, 4096) as usize;
    let h = height.clamp(16, 2048) as usize;
    let tick_h = (TICK_H as usize).min(h / 4);
    let plot_h = h - tick_h; // rows 0..plot_h are the plot
    let mut img = vec![BG; w * h];

    let n = times_s.len().min(scores.len());
    let pts: Vec<(f32, f32)> = (0..n)
        .map(|i| (times_s[i], scores[i]))
        .filter(|(t, s)| t.is_finite() && s.is_finite())
        .collect();
    let base = if baseline_p95.is_finite() && baseline_p95 > 0.0 {
        baseline_p95
    } else {
        0.0
    };

    // Time range: frames plus events, so ticks outside the data still map.
    let mut t0 = f32::INFINITY;
    let mut t1 = f32::NEG_INFINITY;
    for &(t, _) in &pts {
        t0 = t0.min(t);
        t1 = t1.max(t);
    }
    if !t0.is_finite() {
        t0 = 0.0;
        t1 = 0.0;
    }
    let span = if t1 - t0 > 1e-6 { t1 - t0 } else { 1.0 };
    let col_of = |t: f32| -> usize {
        (((t - t0) / span) * (w - 1) as f32)
            .round()
            .clamp(0.0, (w - 1) as f32) as usize
    };

    // Max-pool per column.
    let mut col_max = vec![f32::NEG_INFINITY; w];
    for &(t, s) in &pts {
        let c = col_of(t);
        if s > col_max[c] {
            col_max[c] = s;
        }
    }
    let peak = col_max.iter().cloned().fold(0.0f32, f32::max);
    let log = base > 0.0 && peak / base > 20.0;
    let value = |s: f32| -> f32 {
        let s = s.max(0.0);
        if log {
            (s.max(base / 10.0) / (base / 10.0)).ln()
        } else {
            s
        }
    };
    let vmax = value(peak.max(base * 1.1)).max(1e-9);
    let row_of = |s: f32| -> usize {
        let f = (value(s) / vmax).clamp(0.0, 1.0);
        let top = ((1.0 - f) * (plot_h - 1) as f32).round() as usize;
        top.min(plot_h - 1)
    };

    // Baseline: dashed line (drawn first, bars cover it).
    if base > 0.0 && !pts.is_empty() {
        let y = row_of(base);
        for x in 0..w {
            if (x / 4) % 2 == 0 {
                img[y * w + x] = BASE;
            }
        }
    }

    // Score columns: light fill from the value down, dark top pixel.
    for (x, &m) in col_max.iter().enumerate() {
        if m == f32::NEG_INFINITY {
            continue;
        }
        let y = row_of(m);
        for yy in y..plot_h {
            img[yy * w + x] = FILL;
        }
        img[y * w + x] = LINE;
    }

    // Events: vertical line through the plot.
    for &(t, _) in events {
        if !t.is_finite() || t < t0 || t > t0 + span {
            continue;
        }
        let x = col_of(t);
        for y in 0..plot_h {
            img[y * w + x] = EVENT;
        }
    }

    // Seconds ticks along the bottom (every 10 s for long recordings).
    let step = if span > 120.0 { 10.0 } else { 1.0 };
    let mut k = (t0 / step).ceil();
    while k * step <= t0 + span + 1e-4 {
        let x = col_of(k * step);
        let long = (k as i64) % 5 == 0;
        let len = if long { tick_h } else { (tick_h / 2).max(1) };
        for y in (h - len)..h {
            img[y * w + x] = LINE;
        }
        k += 1.0;
    }
    // Separator between plot and tick strip.
    for x in 0..w {
        if img[plot_h * w + x] == BG {
            img[plot_h * w + x] = FILL;
        }
    }

    let mut out = Vec::new();
    PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::NoFilter,
    )
    .write_image(&img, w as u32, h as u32, ColorType::L8.into())
    .expect("png encode to Vec cannot fail");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(png: &[u8]) -> (usize, usize, Vec<u8>) {
        let im = image::load_from_memory(png).unwrap().to_luma8();
        (im.width() as usize, im.height() as usize, im.into_raw())
    }

    fn series(n: usize, fps: f32) -> (Vec<f32>, Vec<f32>) {
        let t: Vec<f32> = (0..n).map(|i| i as f32 / fps).collect();
        // small deterministic noise around 1.0
        let s: Vec<f32> = (0..n)
            .map(|i| 1.0 + ((i * 7919) % 13) as f32 * 0.02)
            .collect();
        (t, s)
    }

    #[test]
    fn single_spike_survives_max_pooling() {
        let (t, mut s) = series(3360, 56.0);
        s[1700] = 40.0;
        let png = render(&t, &s, 1.2, &[], 640, 120);
        let (w, h, px) = decode(&png);
        assert_eq!((w, h), (640, 120));
        let x = (((t[1700] - t[0]) / (t[3359] - t[0])) * 639.0).round() as usize;
        let dark_rows = |x: usize| (0..h).filter(|&y| px[y * w + x] < 200).count();
        let spike = dark_rows(x);
        let other = dark_rows(x + 20);
        assert!(spike > other + 40, "spike {spike} vs {other}");
        // The spike column reaches (near) the top; neighbours do not.
        assert!(px[..w * 5].contains(&LINE));
        assert!(px[2 * w + x + 20] == BG);
    }

    #[test]
    fn event_ticks_at_right_x() {
        let (t, s) = series(600, 60.0); // 0..9.98 s
        let events = [(2.5f32, "a"), (7.0, "b")];
        let png = render(&t, &s, 1.2, &events, 640, 120);
        let (w, _, px) = decode(&png);
        for (et, _) in events {
            let x = ((et / t[599]) * 639.0).round() as usize;
            // top row of the plot: only an event line is dark there
            assert_eq!(px[x], EVENT, "event at {et}");
            assert_eq!(px[x + 5], BG);
        }
        assert_eq!(px.len() % w, 0);
    }

    #[test]
    fn log_scale_keeps_baseline_visible() {
        let (t, mut s) = series(300, 30.0);
        s[100] = 500.0; // > 20x baseline
        let png = render(&t, &s, 1.2, &[], 640, 120);
        let (w, h, px) = decode(&png);
        // baseline dash row is well above the bottom in log mode
        let rows: Vec<usize> = (0..h)
            .filter(|&y| (0..w).any(|x| px[y * w + x] == BASE))
            .collect();
        assert!(!rows.is_empty());
        assert!(rows[0] < 100, "{rows:?}");
    }

    #[test]
    fn empty_input_is_blank_png() {
        let png = render(&[], &[], 0.0, &[], 640, 120);
        let (w, h, px) = decode(&png);
        assert_eq!((w, h), (640, 120));
        assert!(px[..w * (h - 6)].iter().all(|&p| p == BG));
        let png = render(&[], &[], f32::NAN, &[(1.0, "x")], 0, 0);
        assert!(image::load_from_memory(&png).is_ok());
    }

    #[test]
    fn size_bound_holds() {
        let (t, mut s) = series(3360, 56.0);
        for i in (0..3360).step_by(104) {
            s[i] = 30.0;
        }
        let ev: Vec<(f32, &str)> = (0..32).map(|i| (i as f32 * 1.85, "e")).collect();
        let png = render(&t, &s, 1.3, &ev, 640, 120);
        assert!(png.len() < 10_000, "{} bytes", png.len());
    }
}
