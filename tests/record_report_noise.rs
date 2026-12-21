// SPDX-License-Identifier: MIT
//! The record reply warns when the scene is noisy (high baseline p95 or low
//! score/p95 ratio) and still prints the raw score for every event.

#![allow(dead_code)]

#[path = "../src/record_report.rs"]
mod record_report;

use record_report::*;

fn report(p95: f64, scores: &[f64]) -> RecordReport {
    RecordReport {
        analysis: Some(AnalysisFacts {
            region: "screen".into(),
            baseline_p50: p95 / 2.0,
            baseline_p95: p95,
            events: scores
                .iter()
                .enumerate()
                .map(|(i, &s)| Event {
                    frame: 10 + i as u32,
                    t_s: 0.5,
                    score: s,
                    frames: 1,
                    kind: EventKind::Dip,
                    area_fraction: Some(0.5),
                    area_box: None,
                    stills: vec![],
                })
                .collect(),
        }),
        ..Default::default()
    }
}

#[test]
fn quiet_scene_no_warning() {
    let r = report(3.9, &[40.0]);
    assert!(!r.text(10).contains("noisy"));
    assert!(!r.json(10).contains("noise_warning"));
}

#[test]
fn high_baseline_warns() {
    let r = report(19.0, &[60.0]);
    let t = r.text(10);
    assert!(t.contains("Warning: the scene is noisy"), "{t}");
    assert!(t.contains("absolute score"));
    assert!(t.contains("Raw scores are still shown"));
    assert!(t.contains("score 60 (3.16x p95)"), "{t}");
    let j: serde_json::Value = serde_json::from_str(&r.json(10)).unwrap();
    assert!(j["noise_warning"].as_str().unwrap().contains("noisy"));
}

#[test]
fn low_ratio_warns_even_with_low_baseline() {
    let r = report(5.0, &[7.5]);
    let t = r.text(10);
    assert!(t.contains("noisy"), "{t}");
    assert!(t.contains("score 7.5 (1.5x p95)"), "{t}");
}

#[test]
fn thresholds_are_boundaries() {
    assert!(
        report(NOISY_BASELINE_P95 - 0.1, &[100.0])
            .noise_warning()
            .is_none()
    );
    assert!(
        report(NOISY_BASELINE_P95, &[100.0])
            .noise_warning()
            .is_some()
    );
    assert!(
        report(5.0, &[5.0 * NOISY_MIN_RATIO])
            .noise_warning()
            .is_none()
    );
    assert!(
        report(5.0, &[5.0 * NOISY_MIN_RATIO - 0.1])
            .noise_warning()
            .is_some()
    );
}

#[test]
fn no_events_high_baseline_warns_and_no_analysis_does_not() {
    assert!(report(19.0, &[]).text(10).contains("noisy"));
    assert!(RecordReport::default().noise_warning().is_none());
}
