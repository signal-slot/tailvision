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

    /// Rows (top to bottom) that hold a `BASE` pixel anywhere.
    fn base_rows(px: &[u8], w: usize, h: usize) -> Vec<usize> {
        (0..h)
            .filter(|&y| (0..w).any(|x| px[y * w + x] == BASE))
            .collect()
    }

    fn ramp(n: usize) -> Vec<f32> {
        (0..n).map(|i| i as f32).collect()
    }

    #[test]
    fn baseline_row_and_dash_pattern_are_exact() {
        let t = ramp(10);
        let mut s = vec![1.0f32; 10];
        s[5] = 2.0;
        let png = render(&t, &s, 1.0, &[], 64, 64);
        let (w, h, px) = decode(&png);
        assert_eq!((w, h), (64, 64));
        // plot_h 58; vmax 2.0, baseline 1.0 -> row round(0.5 * 57) = 29.
        assert_eq!(base_rows(&px, w, h), vec![29]);
        // x = 1, 2, 3 and 9..11 are in dash segments, 5..7 are gaps; none of
        // them is a data column (data sits on 0, 7, 14, ... 63).
        for x in [1, 2, 3, 9, 10, 11] {
            assert_eq!(px[29 * w + x], BASE, "x {x}");
        }
        for x in [4, 5, 6, 12, 13] {
            assert_eq!(px[29 * w + x], BG, "x {x}");
        }
    }

    #[test]
    fn no_baseline_line_without_points_or_without_baseline() {
        // Baseline given but nothing to plot: no dashed line.
        let png = render(&[], &[], 1.0, &[], 64, 64);
        let (w, h, px) = decode(&png);
        assert!(base_rows(&px, w, h).is_empty());
        // Points but no usable baseline (0, negative, NaN): no dashed line.
        let t = ramp(10);
        let s = vec![1.0f32; 10];
        for b in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            let png = render(&t, &s, b, &[], 64, 64);
            let (w, h, px) = decode(&png);
            assert!(base_rows(&px, w, h).is_empty(), "baseline {b}");
        }
    }

    #[test]
    fn baseline_below_data_peak_floor_scales_to_one_point_one() {
        // Peak 1.0 is below 1.1 x baseline 2.0, so the scale tops out at 2.2:
        // baseline row round((1 - 2/2.2) * 57) = 5.
        let png = render(&ramp(10), &[1.0; 10], 2.0, &[], 64, 64);
        let (w, h, px) = decode(&png);
        assert_eq!(base_rows(&px, w, h), vec![5]);
    }

    #[test]
    fn log_switch_is_strictly_above_twenty_times_baseline() {
        let mut s = vec![2.0f32; 10];
        // Peak exactly 20 x baseline stays linear: baseline row
        // round((1 - 1/20) * 57) = 54.
        s[5] = 40.0;
        let (w, h, px) = decode(&render(&ramp(10), &s, 2.0, &[], 64, 64));
        assert_eq!(base_rows(&px, w, h), vec![54]);
        // Just above: log scale, vmax ln(200.4/...) puts the baseline high up.
        s[5] = 41.0;
        let (w, h, px) = decode(&render(&ramp(10), &s, 2.0, &[], 64, 64));
        let rows = base_rows(&px, w, h);
        assert_eq!(rows.len(), 1);
        assert!(rows[0] < 40, "{rows:?}");
    }

    #[test]
    fn log_scale_baseline_row_is_exact() {
        // base 1, peak 100: value(1) = ln 10, vmax = ln 1000 -> 1/3 of the
        // height, row round((1 - 1/3) * 57) = 38.
        let mut s = vec![1.0f32; 10];
        s[5] = 100.0;
        // A score below base / 10 is floored to it and sits on the bottom row
        // (column round(3 / 9 * 63) = 21).
        s[3] = 0.01;
        let (w, h, px) = decode(&render(&ramp(10), &s, 1.0, &[], 64, 64));
        assert_eq!(base_rows(&px, w, h), vec![38]);
        assert_eq!(px[57 * w + 21], LINE);
        assert_eq!(px[56 * w + 21], BG);
    }

    #[test]
    fn time_axis_maps_first_to_first_and_last_to_last_column() {
        // t 5, 7.5, 15 -> span 10 -> columns 0, 16, 64 of 65.
        let png = render(&[5.0, 7.5, 15.0], &[3.0, 3.0, 3.0], 0.0, &[], 65, 64);
        let (w, h, px) = decode(&png);
        assert_eq!((w, h), (65, 64));
        let top: Vec<usize> = (0..w).filter(|&x| px[x] == LINE).collect();
        assert_eq!(top, vec![0, 16, 64]);
    }

    #[test]
    fn time_span_threshold_is_strict() {
        // A span of exactly 1e-6 counts as degenerate (span 1.0): both points
        // share column 0. Just above, they spread to the first and last column.
        let png = render(&[0.0, 1e-6], &[5.0, 5.0], 0.0, &[], 64, 64);
        let (w, _, px) = decode(&png);
        let top: Vec<usize> = (0..w).filter(|&x| px[x] == LINE).collect();
        assert_eq!(top, vec![0]);
        let png = render(&[0.0, 1e-5], &[5.0, 5.0], 0.0, &[], 64, 64);
        let (w, _, px) = decode(&png);
        let top: Vec<usize> = (0..w).filter(|&x| px[x] == LINE).collect();
        assert_eq!(top, vec![0, 63]);
    }

    #[test]
    fn zero_baseline_keeps_the_scale_linear() {
        // Baseline 0 must not trigger the log scale (peak / 0 is infinite).
        // Linear: vmax 10, score 1 -> row round((1 - 0.1) * 57) = 51.
        let png = render(&ramp(3), &[1.0, 1.0, 10.0], 0.0, &[], 64, 64);
        let (w, _, px) = decode(&png);
        assert_eq!(px[51 * w], LINE);
        assert_eq!(px[50 * w], BG);
        assert_eq!(px[63], LINE); // peak column, top row
    }

    #[test]
    fn non_finite_points_do_not_move_the_time_range() {
        // The NaN-score point at t = 100 and the NaN-time point are dropped,
        // so the range is 0..1 and the last real point is the last column.
        let t = [0.0, 1.0, 100.0, f32::NAN];
        let s = [1.0, 1.0, f32::NAN, 9.0];
        let (w, _, px) = decode(&render(&t, &s, 0.0, &[], 64, 64));
        let top: Vec<usize> = (0..w).filter(|&x| px[x] == LINE).collect();
        assert_eq!(top, vec![0, 63]);
    }

    #[test]
    fn events_outside_the_data_range_or_not_finite_are_skipped() {
        let t = [5.0, 10.0, 15.0];
        let ev = [
            (4.0, "before"),
            (16.0, "after"),
            (f32::NAN, "nan"),
            (f32::INFINITY, "inf"),
            (f32::NEG_INFINITY, "-inf"),
        ];
        let (w, h, px) = decode(&render(&t, &[1.0; 3], 0.0, &ev, 64, 64));
        assert!(!px[..w * h].contains(&EVENT));
    }

    #[test]
    fn events_on_the_range_edges_are_drawn() {
        let t = [5.0, 10.0, 15.0];
        let ev = [(5.0, "first"), (10.0, "mid"), (15.0, "last")];
        let (w, _, px) = decode(&render(&t, &[1.0; 3], 0.0, &ev, 64, 64));
        // Row 1 is under the score line: only fill or an event line is there.
        let xs: Vec<usize> = (0..w).filter(|&x| px[w + x] == EVENT).collect();
        assert_eq!(xs, vec![0, 32, 63]);
        // The event line runs through the whole plot, not the tick strip.
        assert_eq!(px[57 * w + 32], EVENT);
        assert_ne!(px[58 * w + 32], EVENT);
    }

    #[test]
    fn a_single_instant_gets_a_one_second_axis() {
        // All points at t = 5: span falls back to 1 s (not t1 / t0 or 0), so
        // ticks sit at 5 s (column 0) and 6 s (last column).
        let (w, h, px) = decode(&render(&[5.0, 5.0], &[0.0, 0.0], 0.0, &[], 64, 64));
        assert_eq!(line_cols(&px, w, h - 1), vec![0, 63]);
    }

    #[test]
    fn events_without_points_use_a_unit_range() {
        let (w, _, px) = decode(&render(&[], &[], 0.0, &[(0.5, "x"), (1.0, "y")], 64, 64));
        let xs: Vec<usize> = (0..w).filter(|&x| px[x] == EVENT).collect();
        assert_eq!(xs, vec![32, 63]);
    }

    /// Columns holding a `LINE` pixel in image row `y`.
    fn line_cols(px: &[u8], w: usize, y: usize) -> Vec<usize> {
        (0..w).filter(|&x| px[y * w + x] == LINE).collect()
    }

    #[test]
    fn second_ticks_have_long_and_short_marks_and_a_separator() {
        // t 0..10 on 65 columns: tick k at column round(6.4 k).
        let t = [0.0, 10.0];
        let (w, h, px) = decode(&render(&t, &[0.0, 0.0], 0.0, &[], 65, 64));
        let all = vec![0, 6, 13, 19, 26, 32, 38, 45, 51, 58, 64];
        assert_eq!(line_cols(&px, w, h - 1), all);
        assert_eq!(line_cols(&px, w, h - 3), all); // short ticks are 3 long
        assert_eq!(line_cols(&px, w, h - 4), vec![0, 32, 64]); // k % 5 == 0
        assert_eq!(line_cols(&px, w, h - 6), vec![0, 32, 64]);
        assert!(line_cols(&px, w, h - 7).iter().all(|&x| x == 0 || x == 64));
        // Separator row between plot and ticks.
        for x in (0..w).filter(|x| ![0, 32, 64].contains(x)) {
            assert_eq!(px[(h - 6) * w + x], FILL, "x {x}");
            assert_eq!(px[(h - 7) * w + x], BG, "x {x}");
        }
    }

    #[test]
    fn tick_strip_shrinks_on_short_images() {
        // h = 16: tick_h = 16 / 4 = 4, so the separator is row 12 and a long
        // tick covers rows 12..16.
        let (w, h, px) = decode(&render(&[0.0, 10.0], &[0.0, 0.0], 0.0, &[], 65, 16));
        assert_eq!(h, 16);
        assert_eq!(px[12 * w + 5], FILL);
        assert_eq!(px[11 * w + 5], BG);
        assert_eq!(px[12 * w], LINE);
        // short tick: (4 / 2).max(1) = 2 rows
        assert_eq!(px[14 * w + 6], LINE);
        assert_ne!(px[13 * w + 6], LINE);
    }

    #[test]
    fn tick_step_switches_to_ten_seconds_above_120_s() {
        let ticks = |t0: f32, t1: f32| {
            let (w, h, px) = decode(&render(&[t0, t1], &[0.0, 0.0], 0.0, &[], 1024, 64));
            line_cols(&px, w, h - 1).len()
        };
        assert_eq!(ticks(0.0, 100.0), 101); // 1 s
        assert_eq!(ticks(0.0, 120.0), 121); // exactly 120 s still 1 s
        assert_eq!(ticks(0.0, 200.0), 21); // 10 s
        // First tick is the first multiple of the step at or after t0:
        // 30, 40, ..., 160.
        assert_eq!(ticks(25.0, 165.0), 14);
        // t0 on a multiple: ticks at 20 and 140 are both kept.
        assert_eq!(ticks(20.0, 160.0), 15);
    }

    #[test]
    fn ticks_are_placed_on_the_right_columns_with_an_offset_start() {
        // t 2.5..12.5 (span 10) on 65 columns: ticks at t = 3..12, column
        // round((t - 2.5) * 6.4) = 3, 10, 16, 22, 29, 35, 42, 48, 54, 61.
        let (w, h, px) = decode(&render(&[2.5, 12.5], &[0.0, 0.0], 0.0, &[], 65, 64));
        assert_eq!(
            line_cols(&px, w, h - 1),
            vec![3, 10, 16, 22, 29, 35, 42, 48, 54, 61]
        );
        // t = 5 and t = 10 are the long ones: columns 16 and 48.
        assert_eq!(line_cols(&px, w, h - 6), vec![16, 48]);
    }
}
