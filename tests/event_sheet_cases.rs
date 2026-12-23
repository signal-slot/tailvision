// SPDX-License-Identifier: MIT
//! Event sheets: before/glitch/after tiles per event, from luma or NV12/NV21
//! frames, at the recording edges, within the byte cap, and the glitch frame
//! stands out in the decoded image.
#![allow(dead_code)]

#[path = "../src/contact_sheet.rs"]
mod contact_sheet;
#[path = "../src/event_sheet.rs"]
mod event_sheet;
#[path = "../src/glitch_stills.rs"]
mod glitch_stills;

use std::cell::RefCell;

use contact_sheet::DEFAULT_MAX_BYTES;
use event_sheet::{Frame, sheet};
use glitch_stills::{NvFormat, Rect};

const W: u32 = 320;
const H: u32 = 240;
const REGION: Rect = Rect {
    x: 60,
    y: 40,
    w: 160,
    h: 120,
};
const NORMAL: u8 = 40;
const GLITCH: u8 = 220;

fn luma(v: u8) -> Frame {
    Frame::Luma {
        data: vec![v; (W * H) as usize],
        w: W,
        h: H,
    }
}

fn nv(y: u8, format: NvFormat) -> Frame {
    let mut data = vec![y; (W * H) as usize];
    data.extend(std::iter::repeat_n(128u8, (W * H / 2) as usize));
    Frame::Nv {
        data,
        w: W,
        h: H,
        format,
    }
}

/// Frame `i` is the glitch value at `at`, normal otherwise.
fn lumas(at: usize) -> impl Fn(usize) -> Option<Frame> {
    move |i| Some(luma(if i == at { GLITCH } else { NORMAL }))
}

fn decode(j: &[u8]) -> image::GrayImage {
    assert_eq!(&j[..2], &[0xFF, 0xD8], "not a JPEG");
    image::load_from_memory_with_format(j, image::ImageFormat::Jpeg)
        .expect("valid JPEG")
        .into_luma8()
}

/// Mean brightness near the centre of the bottom of tile `i` of `n` in a
/// single-row sheet (labels sit at the top, so the bottom is tile content).
fn tile_mean(img: &image::GrayImage, i: u32, n: u32) -> f64 {
    let w = img.width();
    let cx = (2 * i + 1) * w / (2 * n);
    let y1 = img.height() - 2;
    let y0 = img.height() * 2 / 3;
    let (mut s, mut c) = (0u64, 0u64);
    for y in y0..y1 {
        for x in cx.saturating_sub(4)..(cx + 4).min(w) {
            s += u64::from(img.get_pixel(x, y).0[0]);
            c += 1;
        }
    }
    s as f64 / c as f64
}

#[test]
fn glitch_tile_differs_from_before_and_after() {
    let f = lumas(10);
    let j = sheet(&f, 30, 10, REGION, 3, 60.0, DEFAULT_MAX_BYTES).unwrap();
    let img = decode(&j);
    let (a, g, b) = (
        tile_mean(&img, 0, 3),
        tile_mean(&img, 1, 3),
        tile_mean(&img, 2, 3),
    );
    assert!(
        g - a > 100.0 && g - b > 100.0,
        "before {a} glitch {g} after {b}"
    );
    assert!((a - f64::from(NORMAL)).abs() < 20.0 && (b - f64::from(NORMAL)).abs() < 20.0);
}

#[test]
fn nv12_and_nv21_input() {
    for format in [NvFormat::Nv12, NvFormat::Nv21] {
        let f = move |i: usize| Some(nv(if i == 7 { GLITCH } else { NORMAL }, format));
        let j = sheet(&f, 20, 7, REGION, 3, 30.0, DEFAULT_MAX_BYTES).unwrap();
        let img = decode(&j);
        assert!(
            tile_mean(&img, 1, 3) - tile_mean(&img, 0, 3) > 100.0,
            "{format:?}"
        );
        assert!(
            tile_mean(&img, 1, 3) - tile_mean(&img, 2, 3) > 100.0,
            "{format:?}"
        );
    }
}

#[test]
fn events_at_first_and_last_frame_stay_in_range() {
    let total = 12;
    for event in [0usize, total - 1, total + 50] {
        let seen = RefCell::new(Vec::new());
        let f = |i: usize| {
            seen.borrow_mut().push(i);
            (i < total).then(|| luma(NORMAL))
        };
        let j = sheet(&f, total, event, REGION, 5, 60.0, DEFAULT_MAX_BYTES)
            .unwrap_or_else(|e| panic!("event {event}: {e}"));
        decode(&j);
        let seen = seen.into_inner();
        assert_eq!(seen.len(), 5, "event {event}: {seen:?}");
        assert!(seen.iter().all(|&i| i < total), "event {event}: {seen:?}");
        let mut u = seen.clone();
        u.dedup();
        assert_eq!(u.len(), 5, "distinct frames");
        let want = event.min(total - 1);
        assert!(seen.contains(&want), "event frame {want} in {seen:?}");
    }
}

#[test]
fn glitch_at_first_frame_is_in_the_sheet() {
    let f = lumas(0);
    let img = decode(&sheet(&f, 10, 0, REGION, 3, 60.0, DEFAULT_MAX_BYTES).unwrap());
    // Window is shifted to frames 0,1,2: glitch is the first tile.
    assert!(tile_mean(&img, 0, 3) - tile_mean(&img, 1, 3) > 100.0);
}

#[test]
fn recording_shorter_than_window() {
    let f = lumas(1);
    let j = sheet(&f, 2, 1, REGION, 5, 60.0, DEFAULT_MAX_BYTES).unwrap();
    let img = decode(&j);
    assert!(tile_mean(&img, 1, 2) - tile_mean(&img, 0, 2) > 100.0);
}

#[test]
fn region_at_frame_edges() {
    let regions = [
        Rect {
            x: 0,
            y: 0,
            w: 50,
            h: 40,
        },
        Rect {
            x: W - 50,
            y: H - 40,
            w: 50,
            h: 40,
        },
        Rect {
            x: 0,
            y: 0,
            w: W,
            h: H,
        },
        // Overhangs the frame: the module must clip or refuse, not panic.
        Rect {
            x: W - 20,
            y: H - 20,
            w: 100,
            h: 100,
        },
    ];
    let f = lumas(5);
    for r in regions {
        match sheet(&f, 10, 5, r, 3, 60.0, DEFAULT_MAX_BYTES) {
            Ok(j) => {
                let img = decode(&j);
                assert!(
                    tile_mean(&img, 1, 3) - tile_mean(&img, 0, 3) > 100.0,
                    "{r:?}"
                );
            }
            Err(e) => assert!(!e.is_empty(), "{r:?}"),
        }
    }
    // The first three are fully inside and must succeed.
    for r in &regions[..3] {
        assert!(
            sheet(&f, 10, 5, *r, 3, 60.0, DEFAULT_MAX_BYTES).is_ok(),
            "{r:?}"
        );
    }
}

#[test]
fn region_outside_frame_is_an_error() {
    let r = Rect {
        x: W + 10,
        y: 0,
        w: 20,
        h: 20,
    };
    assert!(sheet(&lumas(5), 10, 5, r, 3, 60.0, DEFAULT_MAX_BYTES).is_err());
}

fn noise_frame(seed: u32) -> Frame {
    let mut s = seed;
    let data = (0..W * H)
        .map(|_| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 24) as u8
        })
        .collect();
    Frame::Luma { data, w: W, h: H }
}

#[test]
fn output_is_a_valid_image_under_the_cap() {
    let full = Rect {
        x: 0,
        y: 0,
        w: W,
        h: H,
    };
    let f = |i: usize| Some(noise_frame(i as u32 + 1));
    for cap in [DEFAULT_MAX_BYTES, 40_000, 12_000, 6_000] {
        let j = sheet(&f, 20, 10, full, 5, 60.0, cap).unwrap();
        assert!(j.len() <= cap, "{} > {cap}", j.len());
        let img = decode(&j);
        assert!(img.width() > 0 && img.height() > 0);
    }
}

#[test]
fn impossible_cap_is_an_error_not_an_oversize_image() {
    let full = Rect {
        x: 0,
        y: 0,
        w: W,
        h: H,
    };
    let f = |i: usize| Some(noise_frame(i as u32 + 1));
    assert!(sheet(&f, 10, 5, full, 5, 60.0, 100).is_err());
}

#[test]
fn small_cap_keeps_glitch_visible() {
    let f = lumas(10);
    let j = sheet(&f, 30, 10, REGION, 3, 60.0, 3_000).unwrap();
    assert!(j.len() <= 3_000);
    let img = decode(&j);
    assert!(tile_mean(&img, 1, 3) - tile_mean(&img, 0, 3) > 100.0);
}

#[test]
fn failing_frame_inside_window_is_an_error_naming_it() {
    let f = |i: usize| (i != 11).then(|| luma(NORMAL));
    let e = sheet(&f, 30, 10, REGION, 3, 60.0, DEFAULT_MAX_BYTES).unwrap_err();
    assert!(e.contains("11"), "{e}");
}

#[test]
fn failing_frame_outside_window_is_never_read() {
    let f = |i: usize| (i != 20).then(|| luma(NORMAL));
    assert!(sheet(&f, 30, 10, REGION, 3, 60.0, DEFAULT_MAX_BYTES).is_ok());
}

#[test]
fn bad_arguments_are_errors() {
    let f = lumas(0);
    assert!(sheet(&f, 0, 0, REGION, 3, 60.0, DEFAULT_MAX_BYTES).is_err());
    assert!(sheet(&f, 10, 0, REGION, 0, 60.0, DEFAULT_MAX_BYTES).is_err());
    assert!(
        sheet(
            &f,
            100,
            50,
            REGION,
            contact_sheet::MAX_TILES + 1,
            60.0,
            DEFAULT_MAX_BYTES
        )
        .is_err()
    );
}

#[test]
fn short_nv_frame_is_an_error() {
    let f = |_| {
        Some(Frame::Nv {
            data: vec![0; 100],
            w: W,
            h: H,
            format: NvFormat::Nv12,
        })
    };
    assert!(sheet(&f, 10, 5, REGION, 3, 60.0, DEFAULT_MAX_BYTES).is_err());
}
