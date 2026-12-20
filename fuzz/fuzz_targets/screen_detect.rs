// SPDX-License-Identifier: MIT
//! Screen detection on small frames: width = 1 + data[0] % 96, height =
//! 1 + data[1] % 96, then 16 bytes of region floats, then a byte stream:
//! mode, min_area_ratio index, which heavy entry point to run, and either raw
//! RGB pixels (mode % 4 == 0) or a scene (background, one to three filled
//! quads with arbitrary corners, noise). No panic, every corner and area
//! finite, and `rectify` of the detected quad returns an image.
#![no_main]

use image::RgbImage;
use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::{
    Options, Quad, detect, detect_all, detect_in, find_all_screens, find_screen_quad,
    find_screen_quads, rectify,
};

fn finite(q: &Quad, what: &str) {
    for (x, y) in q.0 {
        assert!(
            x.is_finite() && y.is_finite(),
            "{what}: corner not finite: {q:?}"
        );
    }
    let a = q.area();
    assert!(
        a.is_finite() && a >= 0.0,
        "{what}: area not finite or negative ({a}): {q:?}"
    );
}

/// Sequential reader over the input; reads past the end give 0.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u8(&mut self) -> u8 {
        let (b, rest) = self.0.split_first().map_or((0, self.0), |(b, r)| (*b, r));
        self.0 = rest;
        b
    }
    fn rgb(&mut self) -> [u8; 3] {
        [self.u8(), self.u8(), self.u8()]
    }
    /// 0..=1 from one byte.
    fn unit(&mut self) -> f32 {
        f32::from(self.u8()) / 255.0
    }
}

/// Even-odd point-in-polygon test (any corner order, also self-crossing).
fn inside(poly: &[(f32, f32); 4], x: f32, y: f32) -> bool {
    let mut c = false;
    for i in 0..4 {
        let (a, b) = (poly[i], poly[(i + 1) % 4]);
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
    }
    c
}

/// A scene: a background, one to three filled quads (corners may lie outside
/// the frame), then speckle noise.
fn scene(w: u32, h: u32, b: &mut Bytes) -> RgbImage {
    let bg = b.rgb();
    let grad = b.u8() % 3; // flat, horizontal or vertical gradient
    let mut img = RgbImage::from_fn(w, h, |x, y| {
        let t = match grad {
            1 => x as f32 / w as f32,
            2 => y as f32 / h as f32,
            _ => 0.0,
        };
        image::Rgb(bg.map(|c| (f32::from(c) * (1.0 - 0.5 * t)) as u8))
    });
    let nq = 1 + b.u8() % 3;
    for _ in 0..nq {
        let mut poly = [(0.0f32, 0.0f32); 4];
        for p in &mut poly {
            // -50% .. +150% of the frame
            p.0 = (b.unit() * 2.0 - 0.5) * w as f32;
            p.1 = (b.unit() * 2.0 - 0.5) * h as f32;
        }
        let col = b.rgb();
        for y in 0..h {
            for x in 0..w {
                if inside(&poly, x as f32 + 0.5, y as f32 + 0.5) {
                    img.put_pixel(x, y, image::Rgb(col));
                }
            }
        }
    }
    let noise = usize::from(b.u8());
    for _ in 0..noise {
        let x = u32::from(b.u8()) % w;
        let y = u32::from(b.u8()) % h;
        img.put_pixel(x, y, image::Rgb(b.rgb()));
    }
    img
}

const RATIOS: [f32; 9] = [0.0, 1e-9, 1e-4, 0.01, 0.03, 0.05, 0.5, 1.0, 4.0];

pub fn run(data: &[u8]) {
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
    let mut b = Bytes(pixels);
    // First pixel byte: mode (raw pixels for 0 mod 4, else a scene), the
    // min_area_ratio, and which of the heavy 480 px entry points to run.
    let sel = b.u8();
    let ratio = match b.u8() % 10 {
        9 => Options::default().min_area_ratio,
        i => RATIOS[usize::from(i)],
    };
    let heavy = b.u8() % 4;
    let img = if sel % 4 == 0 {
        let mut buf = vec![0u8; (w * h * 3) as usize];
        let n = buf.len().min(b.0.len());
        buf[..n].copy_from_slice(&b.0[..n]);
        RgbImage::from_raw(w, h, buf).expect("buffer size")
    } else {
        // Region for detect_in from the scene bytes: mostly inside 0..1.
        region = [
            b.unit() * 1.2 - 0.1,
            b.unit() * 1.2 - 0.1,
            b.unit(),
            b.unit(),
        ];
        scene(w, h, &mut b)
    };

    let mut found = None;
    if let Some(q) = find_screen_quad(&img, ratio) {
        finite(&q, "find_screen_quad");
        found = Some(q);
    }
    for (_, q) in find_screen_quads(&img, ratio) {
        finite(&q, "find_screen_quads");
    }
    for (_, q) in find_all_screens(&img, ratio) {
        finite(&q, "find_all_screens");
    }
    match heavy {
        0 => {
            if let Ok(q) = detect(&img, ratio, None) {
                finite(&q, "detect");
                found = Some(q);
            }
        }
        1 => {
            if let Ok(qs) = detect_all(&img, ratio, None) {
                for q in &qs {
                    finite(q, "detect_all");
                }
            }
        }
        2 => {
            if let Ok(q) = detect_in(&img, region, None) {
                finite(&q, "detect_in");
                found = Some(q);
            }
        }
        _ => {}
    }
    if let Some(q) = found {
        let opts = Options {
            min_area_ratio: ratio,
            output_width: Some(1 + u32::from(sel) % 24),
            output_height: if sel & 0x80 != 0 {
                Some(1 + u32::from(sel >> 2) % 24)
            } else {
                None
            },
            margin_ratio: [0.0, 0.05, 0.5][usize::from(sel >> 4) % 3],
            rotation_degrees: i32::from(sel >> 1 & 3) * 90,
            flip_horizontal: sel & 0x20 != 0,
            flip_vertical: sel & 0x40 != 0,
        };
        let out = rectify(&img, q, &opts, None);
        assert!(out.width() > 0 && out.height() > 0, "rectify: empty output");
    }
}

fuzz_target!(|data: &[u8]| run(data));
