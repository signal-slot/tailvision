// SPDX-License-Identifier: MIT
//! Screen detection on arbitrary small frames: width = 1 + data[0] % 96,
//! height = 1 + data[1] % 96, then 16 bytes of region floats, then RGB
//! pixels (zero-padded). No panic, and every corner returned is finite.
#![no_main]

use image::RgbImage;
use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::{
    Options, Quad, detect, detect_all, detect_in, find_all_screens, find_screen_quad,
    find_screen_quads,
};

fn finite(q: &Quad, what: &str) {
    for (x, y) in q.0 {
        assert!(
            x.is_finite() && y.is_finite(),
            "{what}: corner not finite: {q:?}"
        );
    }
}

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 {
        return;
    }
    let w = 1 + u32::from(data[0]) % 96;
    let h = 1 + u32::from(data[1]) % 96;
    let rest = &data[2..];
    let (region_bytes, pixels) = rest.split_at(rest.len().min(16));
    let mut region = [0.0f32; 4];
    for (i, c) in region_bytes.as_chunks::<4>().0.iter().enumerate() {
        region[i] = f32::from_le_bytes(*c);
    }
    let mut buf = vec![0u8; (w * h * 3) as usize];
    let n = buf.len().min(pixels.len());
    buf[..n].copy_from_slice(&pixels[..n]);
    let img = RgbImage::from_raw(w, h, buf).expect("buffer size");

    let opts = Options::default();
    for ratio in [opts.min_area_ratio, 0.05] {
        if let Some(q) = find_screen_quad(&img, ratio) {
            finite(&q, "find_screen_quad");
        }
        for (_, q) in find_screen_quads(&img, ratio) {
            finite(&q, "find_screen_quads");
        }
        for (_, q) in find_all_screens(&img, ratio) {
            finite(&q, "find_all_screens");
        }
        if let Ok(q) = detect(&img, ratio, None) {
            finite(&q, "detect");
        }
        if let Ok(qs) = detect_all(&img, ratio, None) {
            for q in &qs {
                finite(q, "detect_all");
            }
        }
    }
    if let Ok(q) = detect_in(&img, region, None) {
        finite(&q, "detect_in");
    }
});
