//! /record.mp4 response headers are valid and truthful.
#![allow(dead_code)]

#[path = "../src/record_headers.rs"]
mod record_headers;

use axum::http::{HeaderMap, HeaderValue};
use record_headers::{RecordInfo, record_headers as build, safe_id};

fn info() -> RecordInfo {
    RecordInfo {
        width: 1280,
        height: 720,
        frames: 1234,
        dropped: 7,
        fps: 59.94,
        duration_s: 20.587,
        glitch_events: 5,
        size: 9_876_543,
        report_url: "/recordings/abc/report.json".into(),
        id: "rec_2026-12-19".into(),
    }
}

fn get<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
    h.get(k)
        .unwrap_or_else(|| panic!("missing {k}"))
        .to_str()
        .unwrap()
}

#[test]
fn content_type_and_disposition() {
    let h = build(&info());
    assert_eq!(get(&h, "content-type"), "video/mp4");
    let cd = get(&h, "content-disposition");
    let name = cd
        .strip_prefix("attachment; filename=\"")
        .and_then(|s| s.strip_suffix('"'))
        .expect("attachment; filename=\"...\"");
    assert!(name.ends_with(".mp4"));
    assert!(
        name.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    );
}

#[test]
fn numbers_match_inputs_exactly() {
    let i = info();
    let h = build(&i);
    assert_eq!(get(&h, "x-tailvision-frames"), "1234");
    assert_eq!(get(&h, "x-tailvision-dropped"), "7");
    assert_eq!(get(&h, "x-tailvision-glitch-events"), "5");
    assert_eq!(get(&h, "x-tailvision-size"), "9876543");
    assert_eq!(get(&h, "x-tailvision-resolution"), "1280x720");
    assert_eq!(get(&h, "x-tailvision-fps"), "59.940");
    assert_eq!(get(&h, "x-tailvision-duration"), "20.587");
}

#[test]
fn fps_claim_is_the_real_rate() {
    // Rates the sensor modes can really produce, including non-round ones.
    for fps in [
        1.0, 15.0, 23.976, 29.97, 30.0, 47.5, 59.94, 60.0, 120.0, 29.9701,
    ] {
        let mut i = info();
        i.fps = fps;
        let h = build(&i);
        let claimed: f64 = get(&h, "x-tailvision-fps").parse().unwrap();
        // 3 decimals: error is at most half a unit of the last digit.
        assert!((claimed - fps).abs() <= 0.0005 + 1e-9, "{fps} -> {claimed}");
        // a 16 ms frame event is only findable if the rate is not inflated
        assert!(claimed <= fps + 0.0005);
    }
}

#[test]
fn extreme_counts_are_exact() {
    let mut i = info();
    i.frames = u64::MAX;
    i.dropped = u64::MAX;
    i.size = u64::MAX;
    i.glitch_events = u32::MAX;
    let h = build(&i);
    assert_eq!(get(&h, "x-tailvision-frames"), u64::MAX.to_string());
    assert_eq!(get(&h, "x-tailvision-dropped"), u64::MAX.to_string());
    assert_eq!(get(&h, "x-tailvision-size"), u64::MAX.to_string());
    assert_eq!(get(&h, "x-tailvision-glitch-events"), u32::MAX.to_string());
}

#[test]
fn every_value_is_a_valid_header_value() {
    let hostile = [
        "",
        "a\r\nSet-Cookie: x=1",
        "\u{0}\u{7f}é日本語 \t\"<>\\",
        "/ok/../..",
    ];
    for id in hostile {
        for url in hostile {
            for fps in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, 1e300] {
                let mut i = info();
                i.id = id.into();
                i.report_url = url.into();
                i.fps = fps;
                i.duration_s = fps;
                let h = build(&i);
                for (k, v) in h.iter() {
                    HeaderValue::from_bytes(v.as_bytes()).unwrap();
                    let s = v.to_str().expect("visible ASCII");
                    assert!(s.bytes().all(|b| (0x20..0x7f).contains(&b)), "{k}: {s:?}");
                    assert!(!s.is_empty(), "{k} empty");
                }
                for k in ["x-tailvision-fps", "x-tailvision-duration"] {
                    let n: f64 = get(&h, k).parse().unwrap();
                    assert!(n.is_finite() && n >= 0.0, "{k}");
                }
                assert!(h.get("set-cookie").is_none());
            }
        }
    }
}

#[test]
fn headers_do_not_grow_with_events() {
    let size = |n: u32| -> usize {
        let mut i = info();
        i.glitch_events = n;
        build(&i)
            .iter()
            .map(|(k, v)| k.as_str().len() + v.len())
            .sum()
    };
    let small = size(1);
    let big = size(u32::MAX);
    assert!(big <= small + 16, "{small} -> {big}");
    assert!(big < 1024);
}

#[test]
fn long_hostile_inputs_are_bounded() {
    let mut i = info();
    i.id = "a".repeat(100_000);
    let h = build(&i);
    assert!(get(&h, "content-disposition").len() < 128);
    assert_eq!(safe_id(&i.id).len(), 64);
}
