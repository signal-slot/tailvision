//! Before/glitch/after stills crop the right area and stay small.
//!
//! Synthetic 2304x1296 luma frames carry a known dark marker inside the
//! screen region and bright (250) content outside it. The strip JPEG is
//! decoded and checked: the crop covers exactly the region (no outside
//! brightness leaks in, the region is not cut short), the marker sits at the
//! expected relative place in every panel, the panels are in BEFORE / GLITCH /
//! AFTER order, and the bytes stay under the module's cap.

#[path = "../src/glitch_stills.rs"]
mod glitch_stills;

use glitch_stills::{
    DEFAULT_MAX_BYTES, DEFAULT_MAX_LONG_SIDE, DEFAULT_SEPARATOR, Options, Rect, scaled_size,
    strip_jpeg,
};

const FW: u32 = 2304;
const FH: u32 = 1296;
/// Luma outside the region: must never show up in a panel.
const OUTSIDE: u8 = 250;
/// Region fill of the before / glitch / after frames: distinct per frame.
const FILLS: [u8; 3] = [60, 130, 200];
const MARKER: u8 = 0;

/// Marker box as fractions of the region: x 25..45 %, y 60..80 %.
const MARK: (f32, f32, f32, f32) = (0.25, 0.45, 0.60, 0.80);

fn frame(r: Rect, fill: u8) -> Vec<u8> {
    let mut f = vec![OUTSIDE; (FW * FH) as usize];
    let (x0, x1) = (
        r.x + (r.w as f32 * MARK.0) as u32,
        r.x + (r.w as f32 * MARK.1) as u32,
    );
    let (y0, y1) = (
        r.y + (r.h as f32 * MARK.2) as u32,
        r.y + (r.h as f32 * MARK.3) as u32,
    );
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let m = (x0..x1).contains(&x) && (y0..y1).contains(&y);
            f[(y * FW + x) as usize] = if m { MARKER } else { fill };
        }
    }
    f
}

/// Decode the strip and return (grey image, panel width, panel height, panel x origins).
fn decode(jpeg: &[u8], r: Rect) -> (image::GrayImage, u32, u32, [u32; 3]) {
    let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .expect("strip decodes")
        .into_luma8();
    let (pw, ph) = scaled_size(r.w, r.h, DEFAULT_MAX_LONG_SIDE);
    let sep = DEFAULT_SEPARATOR;
    assert_eq!(
        img.width(),
        3 * pw + 2 * sep,
        "strip width: three panels + two separators"
    );
    assert!(img.height() > ph, "strip has a label band above the panels");
    let xs = [0, pw + sep, 2 * (pw + sep)];
    (img, pw, ph, xs)
}

fn check(r: Rect) {
    let frames: Vec<Vec<u8>> = FILLS.iter().map(|&v| frame(r, v)).collect();
    let jpeg = strip_jpeg(
        &frames[0],
        &frames[1],
        &frames[2],
        (FW, FH),
        r,
        &Options::default(),
    )
    .expect("strip");
    assert!(
        jpeg.len() <= DEFAULT_MAX_BYTES,
        "{r:?}: {} bytes over the {DEFAULT_MAX_BYTES} cap",
        jpeg.len()
    );
    let (img, pw, ph, xs) = decode(&jpeg, r);
    let top = img.height() - ph;
    let px = |p: usize, fx: f32, fy: f32| {
        let x = xs[p] + ((pw as f32 * fx) as u32).min(pw - 1);
        let y = top + ((ph as f32 * fy) as u32).min(ph - 1);
        i32::from(img.get_pixel(x, y).0[0])
    };
    for (p, &fv) in FILLS.iter().enumerate() {
        let fill = i32::from(fv);
        // marker at its expected place (centre of the box)
        let m = px(p, 0.35, 0.70);
        assert!(
            (m - i32::from(MARKER)).abs() <= 12,
            "{r:?} panel {p}: marker luma {m}"
        );
        // region content elsewhere, including all four corners (nothing outside leaked in)
        for (fx, fy) in [
            (0.02, 0.02),
            (0.98, 0.02),
            (0.02, 0.98),
            (0.98, 0.98),
            (0.75, 0.30),
        ] {
            let v = px(p, fx, fy);
            assert!(
                (v - fill).abs() <= 12,
                "{r:?} panel {p} at ({fx},{fy}): {v}, want ~{fill}"
            );
        }
        // marker is not where it should not be
        let off = px(p, 0.35, 0.30);
        assert!(
            (off - fill).abs() <= 12,
            "{r:?} panel {p}: unexpected dark at (0.35,0.30): {off}"
        );
    }
    // order: panel fills rise before < glitch < after
    let c: Vec<i32> = (0..3).map(|p| px(p, 0.75, 0.30)).collect();
    assert!(c[0] < c[1] && c[1] < c[2], "{r:?}: panel order {c:?}");
    // separators between the panels are not frame content
    for (s, &x0) in xs.iter().take(2).enumerate() {
        let x = x0 + pw + DEFAULT_SEPARATOR / 2;
        let v = i32::from(img.get_pixel(x, top + ph / 2).0[0]);
        assert!((v - 128).abs() <= 20, "{r:?}: separator {s} luma {v}");
    }
}

#[test]
fn am62p_region() {
    check(Rect {
        x: 1080,
        y: 280,
        w: 520,
        h: 510,
    });
}

#[test]
fn region_at_top_left_corner() {
    check(Rect {
        x: 0,
        y: 0,
        w: 640,
        h: 360,
    });
}

#[test]
fn region_at_bottom_right_corner() {
    check(Rect {
        x: FW - 640,
        y: FH - 360,
        w: 640,
        h: 360,
    });
}

#[test]
fn full_frame_region_stays_small() {
    check(Rect {
        x: 0,
        y: 0,
        w: FW,
        h: FH,
    });
}

#[test]
fn small_region_is_not_scaled_up() {
    let r = Rect {
        x: 500,
        y: 400,
        w: 200,
        h: 120,
    };
    assert_eq!(scaled_size(r.w, r.h, DEFAULT_MAX_LONG_SIDE), (200, 120));
    check(r);
}

#[test]
fn byte_cap_is_honoured_on_busy_content() {
    // Noisy region: forces the quality loop; the cap still holds.
    let r = Rect {
        x: 1080,
        y: 280,
        w: 520,
        h: 510,
    };
    let mut seed = 12345u32;
    let mut noisy = |_: usize| {
        let mut f = frame(r, 128);
        for v in f.iter_mut() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *v = (seed >> 24) as u8;
        }
        f
    };
    let (a, b, c) = (noisy(0), noisy(1), noisy(2));
    let opts = Options {
        max_bytes: 24 * 1024,
        ..Options::default()
    };
    match strip_jpeg(&a, &b, &c, (FW, FH), r, &opts) {
        Ok(j) => assert!(j.len() <= 24 * 1024, "{} bytes", j.len()),
        Err(e) => assert!(e.to_string().contains("cap"), "unexpected error: {e}"),
    }
}
