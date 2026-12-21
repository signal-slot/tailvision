// SPDX-License-Identifier: MIT
//! The `record` reply answers the owner's AM62P questions: per event the
//! timestamp and frame number, how many frames it lasts, which part of the
//! screen it affects and what it looks like; overall the measured period.
//! src/record_report.rs has no lib target, so it is included by path.

#![allow(dead_code)]

#[path = "../src/record_report.rs"]
mod record_report;

use record_report::*;

/// The module documents no size limit; its own test bounds a truncated reply at 40
/// lines. 10 events with 3 stills each need about 50 lines, so this test
/// allows 60 lines and 4000 bytes for the full default listing.
const MAX_LINES: usize = 60;
const MAX_BYTES: usize = 4000;
const FPS: f64 = 40.0;

/// 10 events about every 2 s in a 20 s recording; 1 or 2 frames each.
fn events() -> Vec<Event> {
    let kinds = [
        EventKind::Dip,
        EventKind::Black,
        EventKind::Band,
        EventKind::Tear,
    ];
    (0..10u32)
        .map(|i| {
            let frame = 30 + 80 * i + (i % 3); // jitter of a frame or two
            let band = i % 2 == 1;
            Event {
                frame,
                t_s: frame as f64 / FPS,
                score: 20.0 + (i * 7 % 10) as f64 * 3.0, // distinct scores
                frames: 1 + (i % 2),
                kind: if band {
                    EventKind::Band
                } else {
                    kinds[(i as usize / 2) % 4]
                },
                area_fraction: Some(if band { 0.2 } else { 1.0 }),
                area_box: if band {
                    Some([0, 100 + i * 5, 640, 96])
                } else {
                    None
                },
                stills: vec![
                    format!("/recordings/r1/e{i}-before.jpg"),
                    format!("/recordings/r1/e{i}-glitch.jpg"),
                    format!("/recordings/r1/e{i}-after.jpg"),
                ],
            }
        })
        .collect()
}

/// Two decimals, trailing zeros trimmed, as the reply prints seconds.
fn trim(v: f64) -> String {
    format!("{v:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

fn report(events: Vec<Event>) -> RecordReport {
    RecordReport {
        video: VideoFacts {
            url: "http://tailvision-01:8080/recordings/r1.mp4".into(),
            codec: "h264".into(),
            width: 640,
            height: 480,
            fps_requested: Some(40.0),
            fps_actual: 40.0,
            duration_s: 20.0,
            frames: 800,
            dropped: 0,
            sensor_mode: Some("640x480@40".into()),
            exposure_ms: Some(25.0),
            frame_interval_ms: Some(25.0),
        },
        analysis: Some(AnalysisFacts {
            region: "am62p".into(),
            baseline_p50: 1.1,
            baseline_p95: 2.5,
            events,
        }),
        period: Some(PeriodFacts {
            mean_s: 2.0,
            min_s: 1.9,
            max_s: 2.1,
            count: 10,
        }),
        notes: vec![],
    }
}

#[test]
fn text_names_every_fact() {
    let ev = events();
    let r = report(ev.clone());
    let t = r.text(DEFAULT_MAX_EVENTS);
    assert!(t.lines().count() <= MAX_LINES, "{t}");
    assert!(t.len() <= MAX_BYTES, "{} bytes", t.len());
    assert!(t.contains("10 events:"), "{t}");
    for e in &ev {
        let line = t
            .lines()
            .find(|l| l.starts_with(&format!("- frame {} ", e.frame)))
            .unwrap_or_else(|| panic!("frame {} missing:\n{t}", e.frame));
        assert!(line.contains(&format!("t={}s", trim(e.t_s))), "{line}");
        let fr = if e.frames == 1 {
            "1 frame "
        } else {
            "2 frames "
        };
        assert!(line.contains(fr), "{line}");
        assert!(line.contains(e.kind.as_str()), "{line}");
        match e.area_box {
            Some(b) => assert!(
                line.contains(&format!("box {},{} {}x{}", b[0], b[1], b[2], b[3])),
                "{line}"
            ),
            None => assert!(line.contains("area 100%"), "{line}"),
        }
        assert!(line.contains("x p95"), "score ratio missing: {line}");
        for s in &e.stills {
            assert!(t.contains(&format!("still: {s}")), "{s}");
        }
    }
    assert!(
        t.contains("Periodic: 10 events about every 2.0 s (min 1.9, max 2.1)"),
        "{t}"
    );
    assert!(t.contains("Band:"), "band explanation missing");
    // Every look-alike class the owner asked about appears.
    for k in ["dip", "black", "band", "tear"] {
        assert!(t.contains(&format!(" {k}")), "{k} missing");
    }
}

#[test]
fn truncation_keeps_first_listed_and_counts_rest() {
    // The module lists events in the order given (the caller sorts) and
    // truncates from the end, so worst-first input keeps the worst.
    let mut ev = events();
    ev.sort_by(|a, b| b.score.total_cmp(&a.score));
    let r = report(ev.clone());
    let t = r.text(4);
    assert!(
        t.len() <= MAX_BYTES && t.lines().count() <= MAX_LINES,
        "{t}"
    );
    assert!(t.contains("10 events:") && t.contains("+6 more"), "{t}");
    let listed: Vec<f64> = t
        .lines()
        .filter(|l| l.starts_with("- frame "))
        .map(|l| {
            l.split("score ")
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap()
        })
        .collect();
    assert_eq!(listed.len(), 4);
    assert!(listed.windows(2).all(|w| w[0] >= w[1]), "{listed:?}");
    let omitted_max = ev[4..].iter().map(|e| e.score).fold(0.0, f64::max);
    assert!(listed[3] >= omitted_max);
}

#[test]
fn json_round_trips_the_same_facts() {
    let ev = events();
    let r = report(ev.clone());
    let j: serde_json::Value = serde_json::from_str(&r.json(DEFAULT_MAX_EVENTS)).unwrap();
    assert_eq!(j["video"]["frames"], 800);
    assert_eq!(j["video"]["duration_s"], 20.0);
    assert_eq!(j["period"]["count"], 10);
    assert_eq!(j["period"]["mean_s"], 2.0);
    assert!(j.get("events_omitted").is_none());
    let je = j["analysis"]["events"].as_array().unwrap();
    assert_eq!(je.len(), ev.len());
    for (a, e) in je.iter().zip(&ev) {
        assert_eq!(a["frame"], e.frame);
        assert_eq!(a["t_s"], e.t_s);
        assert_eq!(a["score"], e.score);
        assert_eq!(a["frames"], e.frames);
        assert_eq!(a["kind"], e.kind.as_str());
        assert_eq!(a["area_fraction"], e.area_fraction.unwrap());
        match e.area_box {
            Some(b) => assert_eq!(a["area_box"], serde_json::json!(b)),
            None => assert!(a["area_box"].is_null()),
        }
        assert_eq!(a["stills"].as_array().unwrap().len(), 3);
    }
    // Truncated JSON says how many it left out.
    let j: serde_json::Value = serde_json::from_str(&r.json(4)).unwrap();
    assert_eq!(j["analysis"]["events"].as_array().unwrap().len(), 4);
    assert_eq!(j["events_omitted"], 6);
}

/// The module does not rank events: with time-ordered input a truncated
/// reply lists the earliest events, not the worst. If the reply should be
/// worst-first by itself, text()/json() need to sort by score; remove
/// #[ignore] when that exists.
#[test]
#[ignore = "record_report does not sort events by score; callers must pass them worst-first"]
fn truncated_reply_lists_worst_first_from_time_ordered_input() {
    let ev = events(); // time order
    let r = report(ev.clone());
    let t = r.text(3);
    let mut scores: Vec<f64> = ev.iter().map(|e| e.score).collect();
    scores.sort_by(|a, b| b.total_cmp(a));
    let listed: Vec<f64> = t
        .lines()
        .filter(|l| l.starts_with("- frame "))
        .map(|l| {
            l.split("score ")
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap()
        })
        .collect();
    assert_eq!(listed, scores[..3]);
}
