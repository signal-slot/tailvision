// SPDX-License-Identifier: MIT
//! Contract tests for the glitch score timeline PNG (src/score_plot.rs).

#[path = "../src/score_plot.rs"]
mod score_plot;

use score_plot::{DEFAULT_HEIGHT, DEFAULT_WIDTH, render};

/// The module's documented size bound for a typical plot.
const SIZE_BOUND: usize = 10_000;
const BG: u8 = 255;
const EVENT: u8 = 60;
const BASE: u8 = 110;

fn decode(png: &[u8]) -> (usize, usize, Vec<u8>) {
    let im = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .expect("valid PNG")
        .into_luma8();
    (im.width() as usize, im.height() as usize, im.into_raw())
}

fn series(n: usize, fps: f32) -> (Vec<f32>, Vec<f32>) {
    let t = (0..n).map(|i| i as f32 / fps).collect();
    let s = (0..n)
        .map(|i| 1.0 + ((i * 7919) % 13) as f32 * 0.02)
        .collect();
    (t, s)
}

#[test]
fn png_has_documented_size_and_is_small() {
    let (t, s) = series(600, 60.0);
    let png = render(&t, &s, 1.2, &[(2.0, "a")], DEFAULT_WIDTH, DEFAULT_HEIGHT);
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let (w, h, px) = decode(&png);
    assert_eq!((w as u32, h as u32), (DEFAULT_WIDTH, DEFAULT_HEIGHT));
    assert_eq!(px.len(), w * h);
    assert!(png.len() < SIZE_BOUND, "{} bytes", png.len());
}

#[test]
fn custom_size_is_honoured() {
    let (t, s) = series(100, 30.0);
    let (w, h, _) = decode(&render(&t, &s, 1.2, &[], 300, 80));
    assert_eq!((w, h), (300, 80));
}

#[test]
fn empty_and_single_frame_do_not_panic() {
    let png = render(&[], &[], 0.0, &[], DEFAULT_WIDTH, DEFAULT_HEIGHT);
    let (w, h, _) = decode(&png);
    assert_eq!((w as u32, h as u32), (DEFAULT_WIDTH, DEFAULT_HEIGHT));
    assert!(png.len() < SIZE_BOUND);

    let png = render(&[0.0], &[3.0], 1.0, &[(0.0, "e")], 640, 120);
    let (w, h, _) = decode(&png);
    assert_eq!((w, h), (640, 120));
    assert!(png.len() < SIZE_BOUND);

    // Single frame at a non-zero time, zero baseline.
    let png = render(&[5.0], &[0.0], 0.0, &[], 640, 120);
    assert!(image::load_from_memory(&png).is_ok());
}

#[test]
fn event_markers_are_at_the_right_columns() {
    let (t, s) = series(600, 60.0);
    let last = t[599];
    let events = [(2.5f32, "a"), (7.0, "b")];
    let (_, _, px) = decode(&render(&t, &s, 1.2, &events, 640, 120));
    for (et, _) in events {
        let x = ((et / last) * 639.0).round() as usize;
        // Top row of the plot: only an event line reaches it here.
        assert_eq!(px[x], EVENT, "event at {et}s, column {x}");
        assert_eq!(px[x + 4], BG, "one away from the marker");
        assert_eq!(px[x - 4], BG);
    }
}

#[test]
fn event_outside_the_data_range_is_not_drawn() {
    let (t, s) = series(300, 30.0);
    let (w, _, px) = decode(&render(&t, &s, 1.2, &[(500.0, "far")], 640, 120));
    assert!(!px[..w].contains(&EVENT));
}

#[test]
fn huge_outlier_does_not_hide_the_baseline() {
    let (t, mut s) = series(300, 30.0);
    s[100] = 1.0e6;
    let (w, h, px) = decode(&render(&t, &s, 1.2, &[], 640, 120));
    let rows: Vec<usize> = (0..h)
        .filter(|&y| (0..w).any(|x| px[y * w + x] == BASE))
        .collect();
    assert!(!rows.is_empty(), "baseline missing");
    // Linear scaling would put it within a pixel of the bottom of the plot.
    assert!(rows[0] < 100, "baseline row {rows:?}");
    // The outlier column still reaches the top.
    assert!(px[..w * 3].iter().any(|&p| p < 200));
}

#[test]
fn ten_thousand_frames_stay_within_the_bound() {
    for n in [10_000usize, 50_000] {
        let (t, mut s) = series(n, 60.0);
        for i in (0..n).step_by(97) {
            s[i] = 25.0;
        }
        let ev: Vec<(f32, &str)> = (0..32).map(|i| (i as f32 * 5.0, "e")).collect();
        let png = render(&t, &s, 1.3, &ev, 640, 120);
        let (w, h, _) = decode(&png);
        assert_eq!((w, h), (640, 120));
        assert!(png.len() < SIZE_BOUND, "{n} frames: {} bytes", png.len());
    }
}

#[test]
fn non_finite_input_is_tolerated() {
    let t = [0.0, 1.0, f32::NAN, 3.0];
    let s = [1.0, f32::INFINITY, 2.0, f32::NAN];
    let png = render(&t, &s, f32::NAN, &[(f32::NAN, "x")], 640, 120);
    assert!(image::load_from_memory(&png).is_ok());
}
