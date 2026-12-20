// SPDX-License-Identifier: MIT
//! The `record` reply stays small and names what an agent needs, however many
//! events the glitch finder found. src/record_report.rs has no lib target, so
//! it is included by path.

#![allow(dead_code)]

#[path = "../src/record_report.rs"]
mod record_report;

use record_report::*;

/// Size budget for the reply text (bytes). The module defines none; this is
/// the test's own limit for a reply an agent reads in one go.
const TEXT_LIMIT: usize = 4000;
const URL: &str = "http://tailvision.local:8080/recordings/rec-0001.mp4";

fn video(duration_s: f64, fps: f64, dropped: u32) -> VideoFacts {
    VideoFacts {
        url: URL.into(),
        codec: "h264".into(),
        width: 640,
        height: 480,
        fps_requested: Some(fps),
        fps_actual: fps,
        duration_s,
        frames: (duration_s * fps) as u32,
        dropped,
        sensor_mode: Some("640x480@60".into()),
        exposure_ms: Some(16.6),
        frame_interval_ms: Some(16.7),
    }
}

fn event(i: u32, fps: f64, score: f64, frames: u32, kind: EventKind) -> Event {
    let frame = 20 + i * 111;
    Event {
        frame,
        t_s: frame as f64 / fps,
        score,
        frames,
        kind,
        area_fraction: Some(1.0),
        area_box: None,
        stills: vec![
            format!("/recordings/rec-0001/e{i}-before.jpg"),
            format!("/recordings/rec-0001/e{i}-glitch.jpg"),
            format!("/recordings/rec-0001/e{i}-after.jpg"),
        ],
    }
}

fn report(v: VideoFacts, events: Vec<Event>) -> RecordReport {
    RecordReport {
        video: v,
        analysis: Some(AnalysisFacts {
            region: "screen".into(),
            baseline_p50: 1.2,
            baseline_p95: 3.4,
            events,
        }),
        period: None,
        notes: vec![],
    }
}

fn basics(text: &str, r: &RecordReport) {
    assert!(text.contains(URL), "download URL missing:\n{text}");
    assert!(text.contains("60 fps"), "fps missing:\n{text}");
    assert!(
        text.contains(&format!("{}s", r.video.duration_s)),
        "duration missing:\n{text}"
    );
    assert!(
        text.contains(&format!("{} dropped", r.video.dropped)),
        "drops missing:\n{text}"
    );
}

#[test]
fn no_events() {
    let r = report(video(15.0, 60.0, 0), vec![]);
    let t = r.text(DEFAULT_MAX_EVENTS);
    assert!(t.len() < TEXT_LIMIT, "{} bytes", t.len());
    basics(&t, &r);
    assert!(t.contains("No glitch found"));
    assert!(t.contains("p95 3.4"), "baseline missing:\n{t}");
}

#[test]
fn am62p_periodic_dips() {
    let fps = 60.0;
    let mut events: Vec<Event> = (0..10)
        .map(|i| {
            let mut e = event(i, fps, 40.0 + i as f64, 2 + i % 3, EventKind::Dip);
            e.t_s = 1.85 * (i + 1) as f64;
            e.frame = (e.t_s * fps) as u32;
            e
        })
        .collect();
    events.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut r = report(video(20.0, fps, 3), events.clone());
    r.period = Some(PeriodFacts {
        mean_s: 1.85,
        min_s: 1.8,
        max_s: 1.9,
        count: 10,
    });
    let t = r.text(DEFAULT_MAX_EVENTS);
    assert!(t.len() < TEXT_LIMIT, "{} bytes:\n{t}", t.len());
    basics(&t, &r);
    assert!(t.contains("10 events"));
    assert!(t.contains("Periodic: 10 events about every 1.9 s") || t.contains("1.8 s"));
    for e in &events {
        let line = t
            .lines()
            .find(|l| l.contains(&format!("frame {} ", e.frame)))
            .unwrap_or_else(|| panic!("event at frame {} missing:\n{t}", e.frame));
        assert!(line.contains(&format!("t={}s", {
            let s = format!("{:.2}", e.t_s);
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        })));
        assert!(line.contains("score"));
        assert!(line.contains("x p95)"), "baseline ratio missing: {line}");
        assert!(line.contains("dip"));
        assert!(line.contains("area 100%"));
    }
    assert!(!t.contains("more (see JSON"), "nothing should be truncated");
}

#[test]
fn many_events_are_summarised() {
    let fps = 60.0;
    let n = 400u32;
    let mut events: Vec<Event> = (0..n)
        .map(|i| event(i, fps, 10.0 + (i % 97) as f64, 1, EventKind::Local))
        .collect();
    events.sort_by(|a, b| b.score.total_cmp(&a.score));
    let r = report(video(60.0, fps, 7), events.clone());
    for max in [DEFAULT_MAX_EVENTS, 5, 1] {
        let t = r.text(max);
        assert!(t.len() < TEXT_LIMIT, "max {max}: {} bytes", t.len());
        basics(&t, &r);
        assert!(t.contains(&format!("{n} events:")), "total count:\n{t}");
        // Exactly the `max` worst events are listed, worst first.
        let listed = t.lines().filter(|l| l.starts_with("- frame ")).count();
        assert_eq!(listed, max);
        for e in &events[..max] {
            assert!(t.contains(&format!("- frame {} ", e.frame)), "{t}");
        }
        assert!(!t.contains(&format!("- frame {} ", events[max].frame)));
        let top = t.lines().find(|l| l.starts_with("- frame ")).unwrap();
        assert!(top.contains(&format!("score {}", 10 + 96)), "{top}");
        // Truncation is stated with the exact count, not silent.
        assert!(
            t.contains(&format!("+{} more", n as usize - max)),
            "no truncation summary:\n{t}"
        );
    }
    // The JSON is capped the same way and says how many it left out.
    let j: serde_json::Value = serde_json::from_str(&r.json(DEFAULT_MAX_EVENTS)).unwrap();
    assert_eq!(j["analysis"]["events"].as_array().unwrap().len(), 10);
    assert_eq!(j["events_omitted"], n - 10);
    assert!(r.json(DEFAULT_MAX_EVENTS).len() < 8000);
}

#[test]
fn board_that_cannot_record() {
    let r = RecordReport {
        video: VideoFacts {
            url: URL.into(),
            ..Default::default()
        },
        analysis: None,
        period: None,
        notes: vec!["This board cannot record video: no hardware H.264 encoder.".into()],
    };
    let t = r.text(DEFAULT_MAX_EVENTS);
    assert!(t.len() < TEXT_LIMIT);
    assert!(t.contains("cannot record"), "{t}");
    assert!(t.contains("Analysis unavailable"));
    assert!(!t.contains("No glitch found"), "must not claim a clean run");
    assert!(t.contains("0 dropped"));
    let j: serde_json::Value = serde_json::from_str(&r.json(DEFAULT_MAX_EVENTS)).unwrap();
    assert!(j["analysis"].is_null());
}
