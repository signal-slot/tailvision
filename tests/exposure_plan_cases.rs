// SPDX-License-Identifier: MIT
//! Full-frame exposure leaves no gap a one-frame (60 Hz) event can fall into.

#[path = "../src/exposure_plan.rs"]
mod exposure_plan;

use exposure_plan::{cvi_still_args, describe, full_frame, rpicam_vid_args};

const FPS: [f32; 5] = [30.0, 48.0, 56.0, 60.0, 120.0];
/// Plausible sensor minimum blanking overheads (us).
const OVERHEADS: [u32; 4] = [100, 300, 1000, 2000];
/// One 60 Hz display frame in microseconds.
const DISPLAY_FRAME_US: u32 = 16_667;

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == name)?;
    args.get(i + 1).map(String::as_str)
}

#[test]
fn exposure_covers_interval_minus_overhead() {
    for fps in FPS {
        for oh in OVERHEADS {
            let p = full_frame(fps, oh, 5000, 2.0);
            let iv = (1e6 / fps).round() as u32;
            assert_eq!(p.frame_interval_us, iv, "fps {fps}");
            assert_eq!(p.exposure_us, iv - oh, "fps {fps} oh {oh}");
            assert_eq!(p.gap_us, oh);
            assert_eq!(p.exposure_us + p.gap_us, p.frame_interval_us);
            assert!(p.exposure_us > 0);
            let want = p.exposure_us as f32 / iv as f32;
            assert!((p.coverage - want).abs() < 1e-6);
        }
    }
}

#[test]
fn gap_is_shorter_than_one_display_frame() {
    for fps in FPS {
        for oh in OVERHEADS {
            let p = full_frame(fps, oh, 5000, 2.0);
            // overexposure warnings are fine here; only the gap matters
            assert!(
                p.gap_us < DISPLAY_FRAME_US,
                "fps {fps} oh {oh}: gap {} us could hide a 16.7 ms event",
                p.gap_us
            );
            // A 16.7 ms event starting anywhere overlaps some exposure iff
            // gap < event length.
            assert!(p.gap_us + 1 < DISPLAY_FRAME_US);
        }
    }
}

#[test]
fn coverage_is_high_at_realistic_overhead() {
    for fps in FPS {
        let p = full_frame(fps, 300, 5000, 2.0);
        assert!(p.coverage >= 0.96, "fps {fps}: {}", p.coverage);
        assert!(p.coverage <= 1.0);
    }
}

#[test]
fn describe_mentions_gap_and_coverage() {
    let d = describe(&full_frame(56.0, 300, 5000, 2.0));
    assert!(d.contains("coverage") && d.contains("gap"), "{d}");
}

#[test]
fn gain_compensates_and_stays_within_limits() {
    for fps in FPS {
        let p = full_frame(fps, 300, 4000, 8.0);
        if p.exposure_us <= 4000 {
            continue;
        }
        let g = p.analogue_gain.unwrap();
        assert!(g >= 1.0, "fps {fps}: gain {g}");
        assert!(g <= 8.0, "fps {fps}: gain {g} above the input");
        // Brightness (exposure * gain) preserved when exposure was lengthened.
        let before = 4000.0 * 8.0;
        let after = p.exposure_us as f32 * g;
        if g > 1.0 {
            assert!((after - before).abs() / before < 1e-3, "fps {fps}");
        } else {
            assert!(!p.warnings.is_empty(), "fps {fps}: clamped without warning");
        }
    }
}

#[test]
fn too_bright_warns_and_clamps_gain_to_one() {
    // Bright wall: auto picked a short exposure at minimum gain.
    for fps in FPS {
        let p = full_frame(fps, 300, 2000, 1.2);
        assert_eq!(p.analogue_gain, Some(1.0), "fps {fps}");
        assert!(
            p.warnings.iter().any(|w| w.contains("overexposed")),
            "fps {fps}: {:?}",
            p.warnings
        );
    }
}

#[test]
fn am62p_gain_5_25_at_56fps_is_reduced_not_amplified() {
    // am62p-early: gain 5.25 saturated a bright wall at 56 fps.
    let p = full_frame(56.0, 300, 4000, 5.25);
    let g = p.analogue_gain.unwrap();
    assert!((1.0..5.25).contains(&g), "{g}");
    assert_eq!(p.frame_interval_us, 17_857);
    assert_eq!(p.exposure_us, 17_557);
}

#[test]
#[ignore = "bug: when the plan's exposure is shorter than auto's, gain is kept, not raised; the image darkens silently (no cap/report either way)"]
fn shorter_exposure_gets_gain_or_warning() {
    // 120 fps: plan exposure 8033 us vs auto 30000 us at gain 3.0.
    let p = full_frame(120.0, 300, 30_000, 3.0);
    let g = p.analogue_gain.unwrap();
    let compensated = g > 3.0;
    assert!(
        compensated || !p.warnings.is_empty(),
        "image becomes ~3.7x darker with gain {g} and no warning"
    );
}

#[test]
#[ignore = "bug: no upper gain cap: gain 5.25 from auto passes through unchanged at 120 fps and a huge gain is not reported"]
fn very_high_gain_is_capped_or_reported() {
    let p = full_frame(120.0, 300, 8000, 40.0);
    let g = p.analogue_gain.unwrap();
    assert!(g <= 16.0 || !p.warnings.is_empty(), "gain {g}");
}

#[test]
fn unknown_auto_values_give_no_gain() {
    for (e, g) in [(0, 2.0), (5000, 0.0), (5000, f32::NAN), (5000, -1.0)] {
        let p = full_frame(60.0, 300, e, g);
        assert_eq!(p.analogue_gain, None, "({e},{g})");
        assert_eq!(p.exposure_us, 16_367);
    }
}

#[test]
fn overhead_too_large_warns() {
    let p = full_frame(120.0, 9000, 1000, 1.0);
    assert!(p.warnings.iter().any(|w| w.contains("cannot run")));
    assert_eq!(p.exposure_us, 1);
    assert_eq!(p.gap_us, p.frame_interval_us - 1);
}

#[test]
fn invalid_fps_falls_back_with_warning() {
    for bad in [0.0, -5.0, f32::NAN, f32::INFINITY] {
        let p = full_frame(bad, 300, 5000, 2.0);
        assert_eq!(p.fps, 30.0);
        assert!(p.warnings.iter().any(|w| w.contains("invalid fps")));
    }
}

#[test]
fn rpicam_vid_args_are_well_formed() {
    for fps in FPS {
        let p = full_frame(fps, 300, 8000, 8.0);
        let a = rpicam_vid_args(&p);
        assert_eq!(a.len() % 2, 0);
        assert!(a.iter().all(|s| !s.is_empty() && !s.contains(' ')));
        assert_eq!(
            flag(&a, "--framerate").unwrap().parse::<f32>().unwrap(),
            fps
        );
        let shutter: u32 = flag(&a, "--shutter").unwrap().parse().unwrap();
        assert_eq!(shutter, p.exposure_us);
        // shutter must fit in the frame interval at the requested framerate
        assert!(shutter < (1e6 / fps).round() as u32);
        let gain: f32 = flag(&a, "--gain").unwrap().parse().unwrap();
        assert!((gain - p.analogue_gain.unwrap()).abs() < 1e-3);
        // flags are options, values are not
        for (i, s) in a.iter().enumerate() {
            assert_eq!(s.starts_with("--"), i % 2 == 0, "{a:?}");
        }
    }
}

#[test]
fn cvi_still_args_are_well_formed() {
    for fps in FPS {
        let p = full_frame(fps, 300, 8000, 8.0);
        let a = cvi_still_args(&p);
        assert_eq!(a.len() % 2, 0);
        let e: u32 = flag(&a, "--exposure-us").unwrap().parse().unwrap();
        assert_eq!(e, p.exposure_us);
        let gain: f32 = flag(&a, "--gain").unwrap().parse().unwrap();
        assert!((gain - p.analogue_gain.unwrap()).abs() < 1e-3);
        // frame rate is chosen by the sensor mode, not an option here
        assert!(
            !a.iter()
                .any(|s| s.contains("framerate") || s.contains("fps"))
        );
    }
}

#[test]
fn args_omit_gain_when_unknown_and_agree_on_exposure() {
    let p = full_frame(48.0, 300, 0, 0.0);
    let r = rpicam_vid_args(&p);
    let c = cvi_still_args(&p);
    assert!(flag(&r, "--gain").is_none() && flag(&c, "--gain").is_none());
    assert_eq!(flag(&r, "--shutter"), flag(&c, "--exposure-us"));
    assert_eq!(flag(&r, "--framerate"), Some("48"));
}
