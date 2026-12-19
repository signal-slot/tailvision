// SPDX-License-Identifier: MIT
//! Event area on synthetic luma frames of the AM62P region size
//! ([1080,280,1600,790] -> 520x510).
//!
//! The module reports a bounding box snapped to its 16x9 grid, so boxes are
//! compared with one grid cell of tolerance (32 px wide, 57 px high).

#[path = "../src/event_area.rs"]
mod event_area;

use event_area::{DEFAULT_COLS, DEFAULT_ROWS, Shape, analyze};

const W: usize = 520;
const H: usize = 510;
const CW: usize = W / DEFAULT_COLS + 1;
const CH: usize = H / DEFAULT_ROWS + 1;

/// Textured, deterministic reference (luma 60..~200) so cells differ.
fn reference() -> Vec<u8> {
    (0..W * H)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            (60 + (x * 7 + y * 3 + (x * y) % 11) % 140) as u8
        })
        .collect()
}

fn fill(g: &mut [u8], x0: usize, y0: usize, x1: usize, y1: usize, f: impl Fn(u8) -> u8) {
    for y in y0..y1 {
        for x in x0..x1 {
            g[y * W + x] = f(g[y * W + x]);
        }
    }
}

/// bbox must contain the changed rect and exceed it by at most one cell.
fn assert_bbox(a: &event_area::EventArea, x0: usize, y0: usize, x1: usize, y1: usize) {
    let b = a.bbox.expect("bbox");
    assert!(b.x0 <= x0 && x0 - b.x0 <= CW, "{b:?}");
    assert!(b.y0 <= y0 && y0 - b.y0 <= CH, "{b:?}");
    assert!(b.x1 >= x1 && b.x1 - x1 <= CW, "{b:?}");
    assert!(b.y1 >= y1 && b.y1 - y1 <= CH, "{b:?}");
    assert!(b.x1 <= W && b.y1 <= H);
}

#[test]
fn whole_screen_black() {
    let r = reference();
    let g = vec![0u8; W * H];
    let a = analyze(W, H, &g, &r);
    assert_eq!(a.shape, Shape::WholeScreen);
    assert!(a.affected_fraction > 0.97, "{}", a.affected_fraction);
    let b = a.bbox.unwrap();
    assert_eq!((b.x0, b.y0, b.x1, b.y1), (0, 0, W, H));
    assert!(a.luma_change < -0.9, "{}", a.luma_change);
    assert!(a.text.starts_with("whole screen"), "{}", a.text);
}

#[test]
fn horizontal_band_rows_200_to_260() {
    let r = reference();
    let mut g = r.clone();
    fill(&mut g, 0, 200, W, 260, |v| v.saturating_add(70));
    let a = analyze(W, H, &g, &r);
    assert_eq!(a.shape, Shape::Band);
    assert_bbox(&a, 0, 200, W, 260);
    let (s, e) = a.row_span.unwrap();
    let cell = 1.0 / DEFAULT_ROWS as f32;
    assert!((s - 200.0 / H as f32).abs() <= cell, "{s}");
    assert!((e - 260.0 / H as f32).abs() <= cell, "{e}");
    assert!(a.affected_fraction < 0.35 && a.affected_fraction > 0.1);
    assert!(a.luma_change > 0.0);
    assert!(a.text.starts_with("band rows"), "{}", a.text);
}

#[test]
fn one_quadrant() {
    let r = reference();
    let mut g = r.clone();
    // bottom-right quadrant, inverted
    fill(&mut g, W / 2, H / 2, W, H, |v| 255 - v);
    let a = analyze(W, H, &g, &r);
    assert!(
        matches!(a.shape, Shape::Local | Shape::Corner),
        "{:?}",
        a.shape
    );
    let b = a.bbox.unwrap();
    assert_eq!((b.x1, b.y1), (W, H));
    assert!(b.x0 >= W / 2 - CW && b.x0 <= W / 2 + CW, "{b:?}");
    assert!(b.y0 >= H / 2 - CH && b.y0 <= H / 2 + CH, "{b:?}");
    assert!(
        (a.affected_fraction - 0.25).abs() < 0.08,
        "{}",
        a.affected_fraction
    );
}

#[test]
fn tiny_local_change() {
    let r = reference();
    let mut g = r.clone();
    fill(&mut g, 300, 150, 340, 200, |_| 255);
    let a = analyze(W, H, &g, &r);
    assert_eq!(a.shape, Shape::Local);
    assert_bbox(&a, 300, 150, 340, 200);
    assert!(a.affected_fraction < 0.05, "{}", a.affected_fraction);
}

#[test]
fn no_change() {
    let r = reference();
    let a = analyze(W, H, &r, &r);
    assert_eq!(a.shape, Shape::None);
    assert_eq!(a.affected_fraction, 0.0);
    assert!(a.bbox.is_none() && a.bbox_norm.is_none() && a.row_span.is_none());
}

#[test]
fn changes_at_edges_stay_in_bounds() {
    let r = reference();
    // each frame edge / corner, 6 px thick or 10x10
    let cases: [(usize, usize, usize, usize); 6] = [
        (0, 0, W, 6),
        (0, H - 6, W, H),
        (0, 0, 6, H),
        (W - 6, 0, W, H),
        (0, 0, 10, 10),
        (W - 10, H - 10, W, H),
    ];
    for (x0, y0, x1, y1) in cases {
        let mut g = r.clone();
        fill(&mut g, x0, y0, x1, y1, |_| 255);
        let a = analyze(W, H, &g, &r);
        if let Some(b) = a.bbox {
            assert!(
                b.x0 < b.x1 && b.y0 < b.y1 && b.x1 <= W && b.y1 <= H,
                "{b:?}"
            );
            assert!(
                b.x0 <= x0 && b.y0 <= y0 && b.x1 >= x1 && b.y1 >= y1,
                "{b:?}"
            );
            let n = a.bbox_norm.unwrap();
            assert!((0.0..=1.0).contains(&n.x1) && (0.0..=1.0).contains(&n.y1));
            assert!(a.affected_fraction > 0.0 && a.affected_fraction <= 1.0);
        }
    }
    // a 10x10 corner change is clearly visible and must be reported in the corner
    let mut g = r.clone();
    fill(&mut g, W - 10, H - 10, W, H, |_| 255);
    let a = analyze(W, H, &g, &r);
    assert_eq!(a.shape, Shape::Corner);
    assert_eq!(a.bbox.unwrap().x1, W);
    assert_eq!(a.bbox.unwrap().y1, H);
}

#[test]
fn degenerate_input_does_not_panic() {
    let r = reference();
    assert_eq!(analyze(W, H, &r[..100], &r).shape, Shape::None);
    assert_eq!(analyze(0, H, &[], &[]).shape, Shape::None);
    // region smaller than the grid
    let (g, rr) = (vec![255u8; 5 * 3], vec![0u8; 5 * 3]);
    let a = analyze(5, 3, &g, &rr);
    assert_eq!(a.shape, Shape::WholeScreen);
}
