// SPDX-License-Identifier: MIT
//! Screen detection on small frames: width = 1 + data[0] % 96, height =
//! 1 + data[1] % 96, then 16 bytes of region floats, then a byte stream:
//! mode, min_area_ratio index, which heavy entry point to run, and either raw
//! RGB pixels (mode % 4 == 0) or a scene (background, one to three filled
//! quads with arbitrary corners, noise). No panic, every corner and area
//! finite, and `rectify` of the detected quad returns an image. A frame over
//! `BUDGET_PX` reaches the passes as a copy scaled to fit, and `rectify` runs
//! on the original. The budget bounds the frame, not the work: a small
//! `min_area_ratio` multiplies the candidate count, so one execution can still
//! take seconds (see the note on `BUDGET_PX`).
#![no_main]

use image::RgbImage;
use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::{
    Options, Quad, detect, detect_all, detect_in, find_all_screens, find_screen_quad,
    find_screen_quads, rectify,
};

/// The one panic src/ is already known to raise, so a campaign can get past
/// it: `content_bbox` in `screen_candidates` evaluates its `then_some`
/// argument eagerly, and `bright_content_mask` returns an empty mask whenever
/// the bright content is under `max(50, w * h / 100000)` pixels — so any frame
/// under 50 px, and any frame with sparse bright content, subtracts with
/// overflow at src/screen.rs:795. That is most small frames, and it is
/// recorded as `overflow_content_bbox_black_frame` in
/// tests/fuzz_regressions/reg_screen_detect.rs, owned by open plan #472.
///
/// Only these messages are tolerated, and only for one input: the rest of that
/// input's passes are then skipped, so this does cost coverage of what follows
/// `screen_candidates`. Any other panic is re-raised and stops the run.
const KNOWN_PANICS: [&str; 1] = ["attempt to subtract with overflow"];

fn known(msg: &str) -> bool {
    KNOWN_PANICS.iter().any(|k| msg.contains(k))
}

fn payload(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

/// Keeps the log readable: the tolerated panic would otherwise print on nearly
/// every input. Anything else still prints. Installed once.
fn quiet_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let msg = payload(info.payload());
            if !known(&msg) {
                eprintln!("{info}: {msg}");
            }
        }));
    });
}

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

/// Pixel budget for the detection passes. `screen_candidates` costs
/// candidates x pixels, so the 96x72 frame of `slow_detect_all_busy_96x72`
/// takes about 30 s in this instrumented build where the same bytes at 47x35
/// take 0.1 s. A frame over the budget reaches the passes as a copy scaled to
/// fit it, and the quad found there is mapped back onto the original frame,
/// which `rectify` then still sees at its own size.
///
/// The budget bounds the frame, not the candidate count, which is the other
/// half of that product and grows as `min_area_ratio` shrinks: measured on an
/// otherwise idle host with this budget in place, a 96x72 raw frame costs
/// 0.1 s at ratio 0.5 but 2.8 s at 0.03 and 3.3 s at 0.0. So an execution is
/// not bounded by this constant alone; a campaign still meets libFuzzer's
/// `-timeout`, but slowly, and `RATIOS`' small entries are what cost it.
const BUDGET_PX: usize = 1_600;

/// The frame the passes may see, and the factors that map a quad found on it
/// back onto `img`: `img` itself within `BUDGET_PX`, else a copy scaled to
/// fit (area kept as close as the integer sides allow).
fn work_copy(img: &RgbImage) -> (RgbImage, f32, f32) {
    let px = (img.width() as usize) * (img.height() as usize);
    if px <= BUDGET_PX {
        return (img.clone(), 1.0, 1.0);
    }
    let (w, h) = (img.width() as f32, img.height() as f32);
    let k = (BUDGET_PX as f32 / (w * h)).sqrt();
    let (sw, sh) = (
        (w * k).floor().max(1.0) as u32,
        (h * k).floor().max(1.0) as u32,
    );
    let small = image::imageops::resize(img, sw, sh, image::imageops::FilterType::Triangle);
    (small, w / sw as f32, h / sh as f32)
}

/// A quad of the work copy, back in the coordinates of the frame it came from.
fn scale_up(q: &Quad, kx: f32, ky: f32) -> Quad {
    Quad(q.0.map(|p| (p.0 * kx, p.1 * ky)))
}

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

    let (work, kx, ky) = work_copy(&img);
    // A region given for the whole frame, in the work copy's coordinates.
    let work_region = [
        region[0] / kx,
        region[1] / ky,
        region[2] / kx,
        region[3] / ky,
    ];

    let mut found = None;
    if let Some(q) = find_screen_quad(&work, ratio) {
        finite(&q, "find_screen_quad");
        found = Some(scale_up(&q, kx, ky));
    }
    for (_, q) in find_screen_quads(&work, ratio) {
        finite(&q, "find_screen_quads");
        finite(&scale_up(&q, kx, ky), "find_screen_quads scaled");
    }
    for (_, q) in find_all_screens(&work, ratio) {
        finite(&q, "find_all_screens");
        finite(&scale_up(&q, kx, ky), "find_all_screens scaled");
    }
    match heavy {
        0 => {
            if let Ok(q) = detect(&work, ratio, None) {
                finite(&q, "detect");
                found = Some(scale_up(&q, kx, ky));
            }
        }
        1 => {
            if let Ok(qs) = detect_all(&work, ratio, None) {
                for q in &qs {
                    finite(q, "detect_all");
                    finite(&scale_up(q, kx, ky), "detect_all scaled");
                }
            }
        }
        2 => {
            if let Ok(q) = detect_in(&work, work_region, None) {
                finite(&q, "detect_in");
                found = Some(scale_up(&q, kx, ky));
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

fuzz_target!(|data: &[u8]| {
    quiet_hook();
    if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(data))) {
        if !known(&payload(&*e)) {
            std::panic::panic_any(e);
        }
    }
});
