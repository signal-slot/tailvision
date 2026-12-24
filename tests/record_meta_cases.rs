// SPDX-License-Identifier: MIT
//! Cases for src/record_meta.rs: the sidecar JSON round-trips, tolerates
//! newer fields, fails cleanly on damage, is written atomically and stays small.

#[path = "../src/record_meta.rs"]
#[allow(dead_code)]
mod record_meta;

use record_meta::*;
use std::path::{Path, PathBuf};

/// A per-process scratch directory, removed on drop (also when the test panics).
struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Under the compile-time CARGO_TARGET_TMPDIR only if it exists now (it does
/// not on a board); else under `std::env::temp_dir()`, which honours TMPDIR.
fn tmpdir(tag: &str) -> Scratch {
    let baked = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let base = if baked.is_dir() {
        baked.to_path_buf()
    } else {
        std::env::temp_dir()
    };
    let d = base.join(format!("rmc-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Scratch(d)
}

fn event(i: usize) -> EventMeta {
    EventMeta {
        frame: 100 + i as u32 * 111,
        t_s: (100 + i as u32 * 111) as f32 / 60.0,
        score: 5.0 + i as f32 * 0.25,
        kind: ["dip", "black", "band", "tear", "shift", "local"][i % 6].into(),
        frames_long: 1 + (i % 3) as u32,
        area: if i.is_multiple_of(2) {
            Some([10, 20, 300, 40 + i as u32])
        } else {
            None
        },
        stills: vec![
            format!("ev{i}-before.jpg"),
            format!("ev{i}-glitch.jpg"),
            format!("ev{i}-after.jpg"),
        ],
    }
}

fn meta(n: usize) -> RecordMeta {
    RecordMeta {
        version: 1,
        started_utc: "2026-12-19T10:00:00Z".into(),
        board: "licheerv-nano".into(),
        sensor_mode: "1280x720@60".into(),
        width: 1280,
        height: 720,
        fps_requested: Some(60.0),
        fps_nominal: 60.0,
        fps_measured: 59.71,
        frames: 3600,
        dropped: 3,
        duration_s: 60.0,
        exposure_us: Some(16666),
        region: Some([1, 2, 300, 400]),
        screen_quad: Some([[0.1, 0.2], [0.9, 0.2], [0.9, 0.8], [0.1, 0.8]]),
        crop: true,
        mp4: "rec-1.mp4".into(),
        events: (0..n).map(event).collect(),
        baseline: Some(Baseline {
            p50: 0.5,
            p95: 1.5,
            p99: 2.5,
            max: 9.0,
        }),
        period: Some(PeriodMeta {
            period_s: 1.85,
            jitter_s: 0.02,
            count: n as u32,
        }),
        notes: vec!["hello".into()],
    }
}

fn names(d: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(d)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    v.sort();
    v
}

#[test]
fn round_trip_am62p_like() {
    let d = tmpdir("am62p");
    let p = d.join("rec.json");
    let m = meta(10);
    m.write_atomic(&p).unwrap();
    let r = RecordMeta::read(&p).unwrap();
    assert_eq!(r, m);
    assert_eq!(r.events.len(), 10);
    assert_eq!(r.period.as_ref().unwrap().count, 10);
    assert_eq!(r.events[1].area, None);
    assert_eq!(r.events[0].stills.len(), 3);
}

#[test]
fn round_trip_all_options_none() {
    let d = tmpdir("none");
    let p = d.join("rec.json");
    let mut m = meta(0);
    m.fps_requested = None;
    m.exposure_us = None;
    m.region = None;
    m.screen_quad = None;
    m.baseline = None;
    m.period = None;
    m.crop = false;
    m.notes.clear();
    m.write_atomic(&p).unwrap();
    assert_eq!(RecordMeta::read(&p).unwrap(), m);
}

#[test]
fn unknown_fields_tolerated_at_every_level() {
    let d = tmpdir("unk");
    let p = d.join("rec.json");
    let mut v = serde_json::to_value(meta(2)).unwrap();
    v["future"] = serde_json::json!([1, 2]);
    v["baseline"]["p999"] = serde_json::json!(1.0);
    v["period"]["phase"] = serde_json::json!(0.1);
    v["events"][1]["extra"] = serde_json::json!({"a": null});
    std::fs::write(&p, serde_json::to_vec(&v).unwrap()).unwrap();
    assert_eq!(RecordMeta::read(&p).unwrap(), meta(2));
}

#[test]
fn truncated_sidecar_is_an_error_at_every_length() {
    let d = tmpdir("trunc");
    let good = d.join("good.json");
    meta(4).write_atomic(&good).unwrap();
    let bytes = std::fs::read(&good).unwrap();
    let p = d.join("bad.json");
    for cut in (0..bytes.len()).step_by(7) {
        std::fs::write(&p, &bytes[..cut]).unwrap();
        assert!(RecordMeta::read(&p).is_err(), "cut at {cut} accepted");
    }
}

#[test]
fn corrupt_sidecar_is_an_error() {
    let d = tmpdir("corrupt");
    let p = d.join("bad.json");
    let cases: Vec<Vec<u8>> = vec![
        b"".to_vec(),
        b"not json".to_vec(),
        b"{}".to_vec(),
        b"[]".to_vec(),
        b"null".to_vec(),
        vec![0xff, 0xfe, 0x00, 0x80],
        vec![0u8; 4096],
        br#"{"version":"one"}"#.to_vec(),
    ];
    for c in cases {
        std::fs::write(&p, &c).unwrap();
        assert!(RecordMeta::read(&p).is_err(), "accepted {c:?}");
    }
    // Wrong type for a field of an otherwise good file.
    let mut v = serde_json::to_value(meta(1)).unwrap();
    v["frames"] = serde_json::json!("many");
    std::fs::write(&p, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(RecordMeta::read(&p).is_err());
    // Missing required field.
    let mut v = serde_json::to_value(meta(1)).unwrap();
    v.as_object_mut().unwrap().remove("mp4");
    std::fs::write(&p, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(RecordMeta::read(&p).is_err());
}

#[test]
fn missing_file_is_not_found() {
    let d = tmpdir("missing");
    let e = RecordMeta::read(&d.join("nope.json")).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn write_leaves_only_the_target() {
    let d = tmpdir("only");
    let p = d.join("a.json");
    for n in [1, 5, 2] {
        meta(n).write_atomic(&p).unwrap();
        assert_eq!(names(&d), vec!["a.json"]);
        assert_eq!(RecordMeta::read(&p).unwrap().events.len(), n);
    }
}

#[test]
fn failed_write_leaves_nothing_and_keeps_the_old_file() {
    let d = tmpdir("fail");
    // Directory does not exist: error, nothing created.
    let missing = d.join("no-such-dir").join("a.json");
    assert!(meta(1).write_atomic(&missing).is_err());
    assert_eq!(names(&d), Vec::<String>::new());
    // Target is a directory: the rename fails, the temp file must be removed.
    let target = d.join("t.json");
    std::fs::create_dir(&target).unwrap();
    assert!(meta(1).write_atomic(&target).is_err());
    assert_eq!(names(&d), vec!["t.json"]);
    assert!(target.is_dir());
    // A path without a file name is an error, not a panic.
    assert!(meta(1).write_atomic(Path::new("/")).is_err());
}

#[test]
fn old_sidecar_survives_until_replaced() {
    let d = tmpdir("replace");
    let p = d.join("a.json");
    meta(1).write_atomic(&p).unwrap();
    let before = std::fs::read(&p).unwrap();
    // A stale temp file from a crashed writer does not break the next write
    // and does not corrupt the real sidecar while it exists.
    std::fs::write(
        d.join(format!("a.json.tmp{}", std::process::id())),
        b"{ partial",
    )
    .unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), before);
    meta(2).write_atomic(&p).unwrap();
    assert_eq!(RecordMeta::read(&p).unwrap().events.len(), 2);
}

#[test]
fn sidecar_path_stays_next_to_the_recording() {
    let s = |p: &str| sidecar_path(Path::new(p));
    assert_eq!(s("/r/x.mp4"), PathBuf::from("/r/x.json"));
    assert_eq!(s("x.mp4"), PathBuf::from("x.json"));
    assert_eq!(s("/r/a.b.mp4"), PathBuf::from("/r/a.b.json"));
    assert_eq!(s("/r/noext"), PathBuf::from("/r/noext.json"));
    assert_eq!(s("/r/x.MP4"), PathBuf::from("/r/x.json"));
    // Same directory, one file name, never a deeper or other path.
    for p in ["/r/x.mp4", "/r/ev 1.mp4", "/r/ü.mp4", "/r/x.y.z.mp4"] {
        let out = s(p);
        assert_eq!(out.parent(), Path::new(p).parent());
        assert_eq!(out.extension().unwrap(), "json");
    }
}

#[test]
fn sidecar_path_is_never_the_recording_itself() {
    // A name that already ends in .json would map to itself: the sidecar
    // would overwrite the recording. Recording names must never be .json.
    assert_eq!(
        sidecar_path(Path::new("/r/x.json")),
        PathBuf::from("/r/x.json")
    );
    for ext in ["mp4", "h264", ""] {
        let rec = PathBuf::from(format!("/r/x.{ext}"));
        assert_ne!(sidecar_path(&rec), rec);
    }
}

#[test]
fn size_is_bounded_with_many_events() {
    let d = tmpdir("size");
    let p = d.join("big.json");
    meta(MAX_EVENTS).write_atomic(&p).unwrap();
    let full = std::fs::metadata(&p).unwrap().len();
    for n in [MAX_EVENTS + 1, 1000, 20_000] {
        meta(n).write_atomic(&p).unwrap();
        let len = std::fs::metadata(&p).unwrap().len();
        // Never more than the capped size plus the one note line.
        assert!(len < full + 200, "{n} events -> {len} bytes (cap {full})");
        let r = RecordMeta::read(&p).unwrap();
        assert_eq!(r.events.len(), MAX_EVENTS);
        let extra = n - MAX_EVENTS;
        assert!(
            r.notes
                .iter()
                .any(|s| s.starts_with(&format!("{extra} more events"))),
            "notes {:?}",
            r.notes
        );
        // The head (worst first) is what is kept.
        assert_eq!(r.events[0], meta(n).events[0]);
        assert_eq!(r.events[MAX_EVENTS - 1], meta(n).events[MAX_EVENTS - 1]);
    }
    // A full sidecar stays small enough to read on a 64 MB board.
    assert!(full < 256 * 1024, "{full} bytes");
}

#[test]
fn exactly_max_events_adds_no_note() {
    let d = tmpdir("exact");
    let p = d.join("a.json");
    meta(MAX_EVENTS).write_atomic(&p).unwrap();
    let r = RecordMeta::read(&p).unwrap();
    assert_eq!(r.events.len(), MAX_EVENTS);
    assert_eq!(r.notes, vec!["hello".to_string()]);
}

#[test]
fn write_does_not_mutate_the_caller_value() {
    let d = tmpdir("nomut");
    let m = meta(MAX_EVENTS + 5);
    m.write_atomic(&d.join("a.json")).unwrap();
    assert_eq!(m.events.len(), MAX_EVENTS + 5);
    assert_eq!(m.notes.len(), 1);
}
