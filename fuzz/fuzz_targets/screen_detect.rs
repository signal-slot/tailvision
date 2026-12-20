// SPDX-License-Identifier: MIT
//! Screen detection on arbitrary small frames: width = 1 + data[0] % 256,
//! height = 1 + data[1] % 256 (inputs under 16 px on a side are skipped),
//! then one byte each for the requested rectify output width and height
//! (0 = unset, else up to 512), 16 bytes of region floats, then RGB pixels
//! (zero-padded). No panic or hang. Non-finite corners are not asserted:
//! they are counted, one example is kept in artifacts/screen_detect/, and
//! the count is printed once at exit.
#![no_main]

use std::sync::atomic::{AtomicU64, Ordering};

use image::RgbImage;
use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::{
    Options, Quad, detect, detect_all, detect_in, find_all_screens, find_screen_quad,
    find_screen_quads, rectify,
};

static NONFINITE: AtomicU64 = AtomicU64::new(0);

extern "C" fn report() {
    let n = NONFINITE.load(Ordering::Relaxed);
    eprintln!("screen_detect: non-finite corners seen: {n}");
}

fn nonfinite(what: &str, q: &Quad, data: &[u8]) {
    if NONFINITE.fetch_add(1, Ordering::Relaxed) == 0 {
        eprintln!("screen_detect: first non-finite corner: {what}: {q:?}");
        let _ = std::fs::create_dir_all("artifacts/screen_detect");
        let _ = std::fs::write("artifacts/screen_detect/nonfinite-example", data);
        // SAFETY: registers a plain extern "C" fn without arguments.
        unsafe {
            libc::atexit(report);
        }
    }
}

/// Frames smaller than this on either side are skipped: detection runs on a
/// camera frame (DETECT_SIZE = 480 long side in src/screen.rs), and its
/// region and line-length thresholds (3 % of the frame, 15 % of the short
/// side) are meaningless below about 16 px.
const MIN_SIDE: u32 = 16;
/// Largest frame side the harness builds.
const MAX_SIDE: u32 = 256;
/// Largest `output_width` / `output_height` asked of `rectify`.
const MAX_OUT: u32 = 512;

fn finite(q: &Quad) -> bool {
    q.0.iter().all(|(x, y)| x.is_finite() && y.is_finite())
}

fn run(data: &[u8]) {
    if data.len() < 4 {
        return;
    }
    let w = 1 + u32::from(data[0]) % MAX_SIDE;
    let h = 1 + u32::from(data[1]) % MAX_SIDE;
    if w < MIN_SIDE || h < MIN_SIDE {
        return;
    }
    // 0 = not given, else 1..=MAX_OUT
    let out = |b: u8| (b != 0).then(|| 1 + u32::from(b) * (MAX_OUT - 1) / 255);
    let (out_w, out_h) = (out(data[2]), out(data[3]));
    let rest = &data[4..];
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
    let mut found = Vec::new();
    for ratio in [opts.min_area_ratio, 0.05] {
        if let Some(q) = find_screen_quad(&img, ratio) {
            found.push(("find_screen_quad", q));
        }
        for (_, q) in find_screen_quads(&img, ratio) {
            found.push(("find_screen_quads", q));
        }
        for (_, q) in find_all_screens(&img, ratio) {
            found.push(("find_all_screens", q));
        }
        if let Ok(q) = detect(&img, ratio, None) {
            found.push(("detect", q));
        }
        if let Ok(qs) = detect_all(&img, ratio, None) {
            found.extend(qs.into_iter().map(|q| ("detect_all", q)));
        }
    }
    if let Ok(q) = detect_in(&img, region, None) {
        found.push(("detect_in", q));
    }
    for (what, q) in found {
        if finite(&q) {
            let ropts = Options {
                output_width: out_w,
                output_height: out_h,
                ..opts.clone()
            };
            let r = rectify(&img, q, &ropts, None);
            assert!(r.width() <= 4 * MAX_OUT && r.height() <= 4 * MAX_OUT);
        } else {
            nonfinite(what, &q, data);
        }
    }
}

fuzz_target!(|data: &[u8]| run(data));
