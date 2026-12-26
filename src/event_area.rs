// SPDX-License-Identifier: MIT
//! Which part of the screen a glitch event affects.
//!
//! Input is the luma of the screen region in the glitch frame and in a
//! reference (the mean of the neighbouring frames before and after). The region
//! is split into a grid (16x9 by default); the per-cell mean absolute
//! difference is compared with a robust noise level (median + k * scaled MAD of
//! the cells) to decide which cells are affected.

#![allow(dead_code)]

/// Default grid.
pub const DEFAULT_COLS: usize = 16;
pub const DEFAULT_ROWS: usize = 9;
/// Default MAD multiplier.
pub const DEFAULT_K: f32 = 4.0;
/// A cell must differ by at least this many luma levels (of 255) to count.
pub const MIN_CELL_DIFF: f32 = 2.0;

/// Pixel rectangle `x0..x1`, `y0..y1` (end exclusive) in region coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

/// Same rectangle normalised to 0..1 of the region.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// Rough shape of the affected area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    None,
    WholeScreen,
    Band,
    Corner,
    Local,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventArea {
    pub shape: Shape,
    /// Fraction of the region's pixel area in affected cells (0..1).
    pub affected_fraction: f32,
    pub bbox: Option<Rect>,
    pub bbox_norm: Option<NormRect>,
    /// Affected row span, normalised 0..1 (start, end).
    pub row_span: Option<(f32, f32)>,
    /// Signed mean luma change over affected cells, as a fraction of the
    /// reference mean there (-0.38 = 38% darker).
    pub luma_change: f32,
    /// Signed mean luma change in levels (0..255).
    pub luma_change_abs: f32,
    pub cols: usize,
    pub rows: usize,
    /// Threshold applied to the per-cell absolute difference (levels).
    pub threshold: f32,
    pub text: String,
}

fn median(v: &mut [f32]) -> f32 {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Analyse with the default grid and k.
pub fn analyze(width: usize, height: usize, glitch: &[u8], reference: &[u8]) -> EventArea {
    analyze_grid(
        width,
        height,
        glitch,
        reference,
        DEFAULT_COLS,
        DEFAULT_ROWS,
        DEFAULT_K,
    )
}

/// Analyse with an explicit grid and MAD multiplier `k`. The grid is clamped to
/// the region size. Invalid input (zero size, short slices) yields "none".
pub fn analyze_grid(
    width: usize,
    height: usize,
    glitch: &[u8],
    reference: &[u8],
    cols: usize,
    rows: usize,
    k: f32,
) -> EventArea {
    let cols = cols.min(width).max(1);
    let rows = rows.min(height).max(1);
    let none = |threshold: f32| EventArea {
        shape: Shape::None,
        affected_fraction: 0.0,
        bbox: None,
        bbox_norm: None,
        row_span: None,
        luma_change: 0.0,
        luma_change_abs: 0.0,
        cols,
        rows,
        threshold,
        text: "no area affected".to_string(),
    };
    let n = width.saturating_mul(height);
    if n == 0 || glitch.len() < n || reference.len() < n {
        return none(0.0);
    }

    // Per-cell signed mean difference and mean reference.
    let mut diff = vec![0f32; cols * rows];
    let mut refm = vec![0f32; cols * rows];
    let mut area = vec![0usize; cols * rows];
    for cy in 0..rows {
        let (y0, y1) = (cy * height / rows, (cy + 1) * height / rows);
        for cx in 0..cols {
            let (x0, x1) = (cx * width / cols, (cx + 1) * width / cols);
            let (mut sd, mut sr) = (0i64, 0i64);
            for y in y0..y1 {
                let off = y * width;
                for x in x0..x1 {
                    sd += glitch[off + x] as i64 - reference[off + x] as i64;
                    sr += reference[off + x] as i64;
                }
            }
            let a = (x1 - x0) * (y1 - y0);
            let i = cy * cols + cx;
            area[i] = a;
            if a > 0 {
                diff[i] = sd as f32 / a as f32;
                refm[i] = sr as f32 / a as f32;
            }
        }
    }

    let abs: Vec<f32> = diff.iter().map(|d| d.abs()).collect();
    let med = median(&mut abs.clone());
    let mut dev: Vec<f32> = abs.iter().map(|a| (a - med).abs()).collect();
    let sigma = 1.4826 * median(&mut dev);
    // If most cells moved, the event is broad: keep every cell that is not
    // clearly below the typical change. Otherwise pick outliers above the noise.
    let threshold = if med > MIN_CELL_DIFF {
        (med - k * sigma).max(MIN_CELL_DIFF)
    } else {
        (med + k * sigma).max(MIN_CELL_DIFF)
    };

    let hit: Vec<bool> = abs.iter().map(|&a| a >= threshold).collect();
    if !hit.iter().any(|&h| h) {
        return none(threshold);
    }

    let (mut cx0, mut cy0, mut cx1, mut cy1) = (cols, rows, 0, 0);
    let (mut hit_area, mut sum_d, mut sum_r) = (0usize, 0f32, 0f32);
    for cy in 0..rows {
        for cx in 0..cols {
            let i = cy * cols + cx;
            if hit[i] {
                cx0 = cx0.min(cx);
                cy0 = cy0.min(cy);
                cx1 = cx1.max(cx + 1);
                cy1 = cy1.max(cy + 1);
                hit_area += area[i];
                sum_d += diff[i] * area[i] as f32;
                sum_r += refm[i] * area[i] as f32;
            }
        }
    }
    let bbox = Rect {
        x0: cx0 * width / cols,
        y0: cy0 * height / rows,
        x1: cx1 * width / cols,
        y1: cy1 * height / rows,
    };
    let norm = NormRect {
        x0: bbox.x0 as f32 / width as f32,
        y0: bbox.y0 as f32 / height as f32,
        x1: bbox.x1 as f32 / width as f32,
        y1: bbox.y1 as f32 / height as f32,
    };
    let fraction = hit_area as f32 / n as f32;
    let luma_abs = sum_d / hit_area as f32;
    let luma = luma_abs / (sum_r / hit_area as f32).max(1.0);

    let full_w = norm.x1 - norm.x0 >= 0.85;
    let full_h = norm.y1 - norm.y0 >= 0.85;
    let at_x_edge = cx0 == 0 || cx1 == cols;
    let at_y_edge = cy0 == 0 || cy1 == rows;
    let shape = if fraction >= 0.85 {
        Shape::WholeScreen
    } else if full_w && !full_h {
        Shape::Band
    } else if at_x_edge && at_y_edge && fraction <= 0.3 {
        Shape::Corner
    } else {
        Shape::Local
    };

    let pct = |v: f32| (v * 100.0).round() as i32;
    let signed = format!("{:+}% luma", pct(luma));
    let (r0, r1) = (pct(norm.y0), pct(norm.y1));
    let text = match shape {
        Shape::WholeScreen => format!("whole screen, {signed}"),
        Shape::Band => format!("band rows {r0}-{r1}%, {signed}"),
        Shape::Corner => {
            let v = if cy0 == 0 { "top" } else { "bottom" };
            let h = if cx0 == 0 { "left" } else { "right" };
            format!("{v}-{h} corner, {}% of screen, {signed}", pct(fraction))
        }
        _ => format!(
            "area x {}-{}%, rows {r0}-{r1}%, {signed}",
            pct(norm.x0),
            pct(norm.x1)
        ),
    };

    EventArea {
        shape,
        affected_fraction: fraction,
        bbox: Some(bbox),
        bbox_norm: Some(norm),
        row_span: Some((norm.y0, norm.y1)),
        luma_change: luma,
        luma_change_abs: luma_abs,
        cols,
        rows,
        threshold,
        text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 160;
    const H: usize = 90;

    /// Textured reference so cells differ from each other.
    fn reference() -> Vec<u8> {
        (0..W * H)
            .map(|i| {
                let (x, y) = (i % W, i / W);
                (100 + (x * 3 + y * 5) % 80) as u8
            })
            .collect()
    }

    #[test]
    fn identical_is_none() {
        let r = reference();
        let a = analyze(W, H, &r, &r);
        assert_eq!(a.shape, Shape::None);
        assert_eq!(a.affected_fraction, 0.0);
        assert!(a.bbox.is_none());
    }

    #[test]
    fn small_noise_is_none() {
        let r = reference();
        let g: Vec<u8> = r
            .iter()
            .enumerate()
            .map(|(i, &v)| if i % 2 == 0 { v + 1 } else { v - 1 })
            .collect();
        assert_eq!(analyze(W, H, &g, &r).shape, Shape::None);
    }

    #[test]
    fn whole_frame_dip() {
        let r = reference();
        let g: Vec<u8> = r.iter().map(|&v| (v as f32 * 0.6) as u8).collect();
        let a = analyze(W, H, &g, &r);
        assert_eq!(a.shape, Shape::WholeScreen);
        assert!(a.luma_change < 0.0);
        assert!((a.luma_change + 0.4).abs() < 0.03, "{}", a.luma_change);
        assert!(a.text.starts_with("whole screen, -40"), "{}", a.text);
        assert!(a.affected_fraction > 0.99);
    }

    #[test]
    fn whole_frame_flash_is_positive() {
        let r = reference();
        let g: Vec<u8> = r.iter().map(|&v| v.saturating_add(40)).collect();
        let a = analyze(W, H, &g, &r);
        assert_eq!(a.shape, Shape::WholeScreen);
        assert!(a.luma_change > 0.0);
        assert!(a.text.contains("+"));
    }

    #[test]
    fn band_rows_30_to_40_percent() {
        let r = reference();
        let mut g = r.clone();
        for y in (H * 30 / 100)..(H * 40 / 100) {
            for x in 0..W {
                g[y * W + x] = g[y * W + x].saturating_add(30);
            }
        }
        let a = analyze(W, H, &g, &r);
        assert_eq!(a.shape, Shape::Band);
        let (s, e) = a.row_span.unwrap();
        let cell = 1.0 / DEFAULT_ROWS as f32;
        assert!((s - 0.30).abs() <= cell, "{s}");
        assert!((e - 0.40).abs() <= cell, "{e}");
        assert!(a.luma_change > 0.0);
        assert!(a.text.starts_with("band rows"), "{}", a.text);
    }

    #[test]
    fn local_square_bbox() {
        let r = reference();
        let mut g = r.clone();
        let (x0, y0, x1, y1) = (60, 30, 90, 60);
        for y in y0..y1 {
            for x in x0..x1 {
                g[y * W + x] = 255 - g[y * W + x] / 2;
            }
        }
        let a = analyze(W, H, &g, &r);
        assert_eq!(a.shape, Shape::Local);
        let b = a.bbox.unwrap();
        let (cw, ch) = (W / DEFAULT_COLS, H / DEFAULT_ROWS);
        assert!(b.x0 <= x0 && x0 - b.x0 <= cw, "{b:?}");
        assert!(b.y0 <= y0 && y0 - b.y0 <= ch, "{b:?}");
        assert!(b.x1 >= x1 && b.x1 - x1 <= cw, "{b:?}");
        assert!(b.y1 >= y1 && b.y1 - y1 <= ch, "{b:?}");
        assert!(a.affected_fraction < 0.2);
    }

    #[test]
    fn corner_and_bad_input() {
        let r = reference();
        let mut g = r.clone();
        for y in 0..20 {
            for x in 0..30 {
                g[y * W + x] = 0;
            }
        }
        let a = analyze(W, H, &g, &r);
        assert_eq!(a.shape, Shape::Corner);
        assert!(a.text.starts_with("top-left corner"), "{}", a.text);
        assert_eq!(analyze(0, 0, &[], &[]).shape, Shape::None);
        assert_eq!(analyze(W, H, &g[..10], &r).shape, Shape::None);
    }

    #[test]
    fn median_odd_even_and_single() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&mut [1.0, 3.0]), 2.0);
        assert_eq!(median(&mut [7.0]), 7.0);
        assert_eq!(median(&mut [9.0, 1.0, 5.0, 3.0, 7.0]), 5.0);
    }

    /// One-pixel cells: `n` x 1 grid over an `n` x 1 region whose
    /// reference is 100 everywhere and whose glitch adds `diffs`.
    fn strip(diffs: &[i32], k: f32) -> EventArea {
        let n = diffs.len();
        let r = vec![100u8; n];
        let g: Vec<u8> = diffs.iter().map(|&d| (100 + d) as u8).collect();
        analyze_grid(n, 1, &g, &r, n, 1, k)
    }

    #[test]
    fn threshold_when_most_cells_moved_subtracts_scaled_mad() {
        // |d| = 0,1,2,3,4,5,20: median 3 (> MIN_CELL_DIFF), deviations
        // 3,2,1,0,1,2,17 with median 2, so sigma = 1.4826 * 2.
        let a = strip(&[0, -1, 2, -3, 4, -5, 20], 0.1);
        let want = 3.0 - 0.1 * 1.4826 * 2.0;
        assert!((a.threshold - want).abs() < 1e-4, "{}", a.threshold);
        let b = a.bbox.unwrap();
        assert_eq!((b.x0, b.x1), (3, 7));
    }

    #[test]
    fn threshold_when_few_cells_moved_adds_scaled_mad() {
        // |d| = 0,0,0,1,1,2,10: median 1, deviations 1,1,1,0,0,1,9 with
        // median 1, so sigma = 1.4826.
        let a = strip(&[0, 0, 0, 1, -1, 2, 10], 2.0);
        let want = 1.0 + 2.0 * 1.4826;
        assert!((a.threshold - want).abs() < 1e-4, "{}", a.threshold);
        let b = a.bbox.unwrap();
        assert_eq!((b.x0, b.x1), (6, 7));
    }

    #[test]
    fn threshold_floor_is_min_cell_diff() {
        let a = strip(&[0, 0, 0, 0, 3], 4.0);
        assert_eq!(a.threshold, MIN_CELL_DIFF);
    }

    #[test]
    fn luma_change_is_relative_to_reference_mean_of_hit_cells() {
        // Two 2x2 cells: references 100 and 50, both +20.
        let r = [100u8, 100, 50, 50, 100, 100, 50, 50];
        let g: Vec<u8> = r.iter().map(|&v| v + 20).collect();
        let a = analyze_grid(4, 2, &g, &r, 2, 1, 4.0);
        assert!((a.luma_change_abs - 20.0).abs() < 1e-4, "{a:?}");
        assert!((a.luma_change - 20.0 / 75.0).abs() < 1e-4, "{a:?}");
        assert_eq!(a.shape, Shape::WholeScreen);
        assert!((a.affected_fraction - 1.0).abs() < 1e-6);
    }

    #[test]
    fn local_bbox_and_norm_are_exact() {
        let r = reference();
        let mut g = r.clone();
        for y in 30..60 {
            for x in 60..90 {
                g[y * W + x] = 255 - g[y * W + x] / 2;
            }
        }
        let a = analyze(W, H, &g, &r);
        assert_eq!(a.shape, Shape::Local);
        let b = a.bbox.unwrap();
        assert_eq!((b.x0, b.y0, b.x1, b.y1), (60, 30, 90, 60), "{a:?}");
        let n = a.bbox_norm.unwrap();
        assert!((n.x0 - 0.375).abs() < 1e-5, "{n:?}");
        assert!((n.y0 - 1.0 / 3.0).abs() < 1e-5, "{n:?}");
        assert!((n.x1 - 0.5625).abs() < 1e-5, "{n:?}");
        assert!((n.y1 - 2.0 / 3.0).abs() < 1e-5, "{n:?}");
        assert_eq!(a.row_span, Some((n.y0, n.y1)));
        assert!(
            a.text.starts_with("area x 38-56%, rows 33-67%"),
            "{}",
            a.text
        );
    }

    #[test]
    fn band_in_lower_half_is_a_band() {
        let r = reference();
        let mut g = r.clone();
        for y in 50..60 {
            for x in 0..W {
                g[y * W + x] = g[y * W + x].saturating_add(30);
            }
        }
        let a = analyze(W, H, &g, &r);
        assert_eq!(a.shape, Shape::Band, "{a:?}");
        assert!(a.text.starts_with("band rows 56-67%"), "{}", a.text);
    }

    fn darken(g: &mut [u8], x0: usize, y0: usize, x1: usize, y1: usize) {
        for y in y0..y1 {
            for x in x0..x1 {
                g[y * W + x] = 0;
            }
        }
    }

    #[test]
    fn bottom_right_corner_and_large_edge_block() {
        let r = reference();
        let mut g = r.clone();
        darken(&mut g, 130, 70, 160, 90);
        let a = analyze(W, H, &g, &r);
        assert_eq!(a.shape, Shape::Corner, "{a:?}");
        assert!(
            a.text.starts_with("bottom-right corner, 4% of screen"),
            "{}",
            a.text
        );
        // Top-right and bottom-left keep their own words.
        let mut g = r.clone();
        darken(&mut g, 130, 0, 160, 20);
        assert!(analyze(W, H, &g, &r).text.starts_with("top-right corner"));
        let mut g = r.clone();
        darken(&mut g, 0, 70, 30, 90);
        assert!(analyze(W, H, &g, &r).text.starts_with("bottom-left corner"));
        // Touches the top and left edges but covers a third of the screen
        // (more than 30%): not a corner.
        let mut g = r.clone();
        darken(&mut g, 0, 0, 120, 50);
        let a = analyze(W, H, &g, &r);
        assert!(a.affected_fraction > 0.3, "{a:?}");
        assert_eq!(a.shape, Shape::Local, "{a:?}");
        // A block touching only the left edge is local, not a corner.
        let mut g = r.clone();
        darken(&mut g, 0, 30, 30, 50);
        assert_eq!(analyze(W, H, &g, &r).shape, Shape::Local);
        // Likewise only the top edge.
        let mut g = r.clone();
        darken(&mut g, 60, 0, 90, 20);
        assert_eq!(analyze(W, H, &g, &r).shape, Shape::Local);
    }

    #[test]
    fn threshold_branch_at_exactly_min_cell_diff_adds_mad() {
        // |d| = 1,1,2,2,2,3,10: median exactly MIN_CELL_DIFF, MAD median 1.
        let a = strip(&[1, -1, 2, -2, 2, 3, 10], 1.0);
        let want = 2.0 + 1.4826;
        assert!((a.threshold - want).abs() < 1e-4, "{}", a.threshold);
    }

    #[test]
    fn short_reference_is_none() {
        let r = reference();
        assert_eq!(analyze(W, H, &r, &r[..10]).shape, Shape::None);
        assert_eq!(analyze(W, H, &r, &r[..W * H - 1]).shape, Shape::None);
    }
}
