// SPDX-License-Identifier: MIT
//! Every advertised sensor mode, at its maximum fps and a few lower ones,
//! gets an exposure that covers the whole frame interval.

#[path = "../src/exposure_plan.rs"]
mod exposure_plan;
#[path = "../src/sensor_modes.rs"]
mod sensor_modes;

use exposure_plan::{MAX_GAIN, describe, full_frame};
use sensor_modes::{Board, SensorMode, modes};

const BOARDS: [Board; 3] = [Board::LicheeRvNano, Board::PiZeroW, Board::PiZero2W];
const LOWER_FPS: [f32; 3] = [30.0, 24.0, 15.0];
/// One 60 Hz display frame in microseconds.
const DISPLAY_FRAME_US: u32 = 16_667;

/// Minimum blanking margin assumed for a mode: 20 sensor lines, at least
/// 100 us. (The module takes the margin from the caller; the mode table has
/// no blanking field, only the line time.)
fn overhead_us(m: &SensorMode) -> u32 {
    ((m.line_time_us * 20.0).round() as u32).max(100)
}

/// (board, mode, fps) for max fps and each lower fps the mode can reach.
fn cases() -> Vec<(Board, SensorMode, f32)> {
    let mut v = Vec::new();
    for b in BOARDS {
        for m in modes(b) {
            v.push((b, *m, m.max_fps));
            for f in LOWER_FPS {
                if f < m.max_fps {
                    v.push((b, *m, f));
                }
            }
        }
    }
    v
}

#[test]
fn modes_are_listed() {
    // the sweep must include the fast binned and cropped modes
    for b in BOARDS {
        assert!(modes(b).iter().any(|m| m.max_fps >= 56.0), "{b:?}");
        assert!(modes(b).iter().any(|m| m.max_fps >= 120.0), "{b:?}");
    }
    assert!(cases().len() >= 20);
}

#[test]
fn exposure_covers_interval_minus_margin() {
    for (b, m, fps) in cases() {
        let oh = overhead_us(&m);
        let p = full_frame(fps, oh, 5000, 2.0);
        let iv = (1e6 / fps).round() as u32;
        let id = format!("{b:?} {} @ {fps}", m.name);
        assert_eq!(p.frame_interval_us, iv, "{id}");
        assert!(p.exposure_us >= iv - oh, "{id}: {}", p.exposure_us);
        assert!(
            p.exposure_us <= p.frame_interval_us,
            "{id}: longer than frame"
        );
        assert_eq!(p.exposure_us + p.gap_us, iv, "{id}");
        assert!(p.gap_us <= oh, "{id}");
    }
}

#[test]
fn coverage_is_truthful() {
    for (b, m, fps) in cases() {
        let p = full_frame(fps, overhead_us(&m), 5000, 2.0);
        let id = format!("{b:?} {} @ {fps}", m.name);
        let c = p.exposure_us as f32 / p.frame_interval_us as f32;
        assert!((p.coverage - c).abs() < 1e-6, "{id}");
        assert!(p.coverage > 0.0 && p.coverage <= 1.0, "{id}");
        // the described line states the same percentage and gap
        let d = describe(&p);
        assert!(
            d.contains(&format!("{:.0}% coverage", c * 100.0)),
            "{id}: {d}"
        );
        assert!(
            d.contains(&format!("{:.1} ms gap", p.gap_us as f32 / 1000.0)),
            "{id}: {d}"
        );
        // realistic margins keep high coverage even at the highest fps
        assert!(p.coverage >= 0.9, "{id}: coverage {}", p.coverage);
    }
}

#[test]
fn gap_is_shorter_than_a_60hz_frame() {
    for (b, m, fps) in cases() {
        let p = full_frame(fps, overhead_us(&m), 5000, 2.0);
        let id = format!("{b:?} {} @ {fps}", m.name);
        // gap = period - exposure = period * (1 - c)
        let gap = p.frame_interval_us as f32 * (1.0 - p.coverage);
        assert!(gap < DISPLAY_FRAME_US as f32, "{id}: gap {gap} us");
        assert!(p.gap_us < DISPLAY_FRAME_US, "{id}");
        // so a 16.7 ms event overlaps at least one exposure
        assert!(p.gap_us + 1 < DISPLAY_FRAME_US, "{id}");
    }
}

#[test]
fn gain_warnings_match_brightness_change() {
    // (current exposure us, current gain) for dim and bright scenes
    let scenes = [
        (5000u32, 2.0f32),
        (33_000, 1.0),
        (8000, 8.0),
        (2000, 12.0),
        (30_000, 3.0),
    ];
    for (b, m, fps) in cases() {
        for (ce, cg) in scenes {
            let p = full_frame(fps, overhead_us(&m), ce, cg);
            let id = format!("{b:?} {} @ {fps} scene {ce}/{cg}", m.name);
            let want = cg * ce as f32 / p.exposure_us as f32;
            let warned = |s: &str| p.warnings.iter().any(|w| w.contains(s));
            let g = p.analogue_gain.expect("known scene gives a gain");
            if want > MAX_GAIN {
                assert_eq!(g, MAX_GAIN, "{id}");
                assert!(warned("darker"), "{id}: {:?}", p.warnings);
                assert!(p.notes.iter().any(|n| n.contains("capped")), "{id}");
            } else if want < 1.0 {
                assert_eq!(g, 1.0, "{id}");
                assert!(warned("overexposed"), "{id}: {:?}", p.warnings);
            } else {
                assert!((g - want).abs() < 1e-3, "{id}: {g} vs {want}");
                assert!(p.warnings.is_empty(), "{id}: {:?}", p.warnings);
            }
            assert!((1.0..=MAX_GAIN).contains(&g), "{id}");
            // never claims more coverage than it has, whatever the gain
            assert!(
                p.coverage <= 1.0 && p.exposure_us <= p.frame_interval_us,
                "{id}"
            );
        }
    }
}

#[test]
fn unknown_scene_has_no_gain_and_no_false_warning() {
    for (b, m, fps) in cases() {
        let p = full_frame(fps, overhead_us(&m), 0, 0.0);
        assert!(p.analogue_gain.is_none(), "{b:?} {}", m.name);
        assert!(p.warnings.is_empty(), "{b:?} {}: {:?}", m.name, p.warnings);
    }
}

#[test]
fn impossible_margin_is_never_called_full_coverage() {
    for (_, m, fps) in cases() {
        let iv = (1e6 / fps).round() as u32;
        let p = full_frame(fps, iv, 5000, 2.0);
        assert!(!p.warnings.is_empty(), "{} @ {fps}", m.name);
        assert!(p.coverage < 0.01, "{} @ {fps}: {}", m.name, p.coverage);
        assert!(p.exposure_us <= p.frame_interval_us);
    }
}
