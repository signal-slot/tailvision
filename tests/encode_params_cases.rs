// SPDX-License-Identifier: MIT
//! Contract of `encode_params` on every mode the module knows: the level
//! holds the mode, the bitrate fits the level and is generous per frame, the
//! GOP is short, and odd inputs never panic.

#[path = "../src/encode_params.rs"]
mod encode_params;

use encode_params::{choose, cvi_still_args, level_for, rpicam_vid_args};

/// (width, height, fps): SG2002 and Pi modes named in the plan plus the
/// 60/120 fps research modes.
const MODES: &[(u32, u32, u32)] = &[
    (640, 480, 30),
    (1280, 720, 30),
    (1280, 720, 56),
    (1920, 1080, 30),
    (1920, 1080, 60),
    (2304, 1296, 15),
    (2304, 1296, 30),
    (2304, 1296, 56),
    (1536, 864, 60),
    (1536, 864, 120),
    (1332, 990, 120),
];

/// H.264 Table A-1: (level, MaxMBPS, MaxFS, MaxBR in kbit/s for Baseline/Main;
/// High is 1.25x that, so the base value is the conservative bound).
const TABLE: &[(&str, u64, u64, u64)] = &[
    ("3", 40_500, 1_620, 10_000),
    ("3.1", 108_000, 3_600, 14_000),
    ("3.2", 216_000, 5_120, 20_000),
    ("4", 245_760, 8_192, 20_000),
    ("4.1", 245_760, 8_192, 50_000),
    ("4.2", 522_240, 8_704, 50_000),
    ("5", 589_824, 22_080, 135_000),
    ("5.1", 983_040, 36_864, 240_000),
    ("5.2", 2_073_600, 36_864, 240_000),
];

fn limits(level: &str) -> (u64, u64, u64) {
    let l = TABLE
        .iter()
        .find(|l| l.0 == level)
        .unwrap_or_else(|| panic!("level {level} not in 3..5.2"));
    (l.1, l.2, l.3)
}

#[test]
fn level_holds_every_mode() {
    for &(w, h, fps) in MODES {
        let p = choose(w, h, fps, 10, None);
        let (max_mbps, max_fs, _) = limits(p.level);
        let mbs = u64::from(w.div_ceil(16)) * u64::from(h.div_ceil(16));
        assert!(mbs <= max_fs, "{w}x{h}: {mbs} MB > MaxFS {max_fs}");
        assert!(
            mbs * u64::from(fps) <= max_mbps,
            "{w}x{h}@{fps}: level {} too low",
            p.level
        );
    }
}

#[test]
fn level_is_the_lowest_that_fits() {
    for &(w, h, fps) in MODES {
        let lvl = level_for(w, h, fps);
        let mbs = u64::from(w.div_ceil(16)) * u64::from(h.div_ceil(16));
        let fits = |l: &(&str, u64, u64, u64)| mbs <= l.2 && mbs * u64::from(fps) <= l.1;
        let first = TABLE.iter().find(|l| fits(l)).unwrap();
        // Level 4 and 4.1 share limits; the module picks 4.
        assert_eq!(first.0, lvl, "{w}x{h}@{fps}");
    }
}

#[test]
fn researched_levels() {
    assert_eq!(level_for(1536, 864, 120), "5.1");
    assert_eq!(level_for(1920, 1080, 60), "4.2");
    assert_eq!(level_for(2304, 1296, 56), "5.1");
    assert_eq!(level_for(1280, 720, 56), "3.2");
}

#[test]
fn bitrate_within_level_and_generous_per_frame() {
    for &(w, h, fps) in MODES {
        let p = choose(w, h, fps, 10, None);
        let (_, _, max_br) = limits(p.level);
        assert!(
            u64::from(p.bitrate_bps) <= max_br * 1000,
            "{w}x{h}@{fps}: {} bit/s over level {} MaxBR",
            p.bitrate_bps,
            p.level
        );
        let bpp = f64::from(p.bitrate_bps) / (f64::from(w) * f64::from(h) * f64::from(fps));
        let clamped = p.notes.iter().any(|n| n.contains("clamped"));
        // 0.1 bit/pixel/frame is the documented target; only the 20 Mbit/s
        // cap may go below it, and then it says so and stays above 0.05.
        if bpp < 0.1 - 1e-6 {
            assert!(clamped, "{w}x{h}@{fps}: {bpp} bpp without a note");
            assert_eq!(p.bitrate_bps, 20_000_000);
            assert!(bpp >= 0.05, "{w}x{h}@{fps}: only {bpp} bpp");
        }
        assert!(p.bitrate_bps >= 2_000_000, "{w}x{h}@{fps}");
    }
}

#[test]
fn gop_is_whole_frames_and_short() {
    for &(w, h, fps) in MODES {
        let p = choose(w, h, fps, 10, None);
        assert!(p.gop >= 1, "{w}x{h}@{fps}");
        assert!(
            p.gop <= 3 * fps,
            "{w}x{h}@{fps}: GOP {} frames is over 3 s",
            p.gop
        );
        // One keyframe a second: a whole number of frames per second.
        assert_eq!(p.gop % fps, 0, "{w}x{h}@{fps}");
    }
}

#[test]
fn no_b_frames_in_the_arguments() {
    // The module has no B-frame/reordering knob and never emits one: the
    // profile is high with CBR, and neither argument list mentions B-frames.
    for &(w, h, fps) in MODES {
        let p = choose(w, h, fps, 10, None);
        for a in rpicam_vid_args(&p).iter().chain(&cvi_still_args(&p)) {
            let a = a.to_lowercase();
            assert!(!a.contains("bframe") && !a.contains("b-frame"), "{a}");
        }
    }
}

#[test]
fn rpicam_level_stays_in_encoder_range() {
    for &(w, h, fps) in MODES {
        let p = choose(w, h, fps, 10, None);
        let args = rpicam_vid_args(&p);
        let i = args.iter().position(|a| a == "--level").unwrap();
        assert!(["4", "4.1", "4.2"].contains(&args[i + 1].as_str()));
        let j = args.iter().position(|a| a == "--intra").unwrap();
        assert_eq!(args[j + 1], p.gop.to_string());
    }
}

#[test]
fn free_space_never_goes_below_floor_or_above_want() {
    for &(w, h, fps) in MODES {
        let full = choose(w, h, fps, 20, None).bitrate_bps;
        for free in [0u64, 10, 1_000_000, 50_000_000, 1 << 40] {
            let p = choose(w, h, fps, 20, Some(free));
            assert!(p.bitrate_bps >= 250_000 && p.bitrate_bps <= full);
            assert_eq!(p.gop, fps);
        }
    }
}

#[test]
fn odd_inputs_do_not_panic() {
    let cases = [
        (0u32, 0u32, 0u32, 0u32),
        (1920, 1080, 0, 10),
        (0, 1080, 60, 10),
        (1920, 0, 60, 10),
        (1920, 1080, 60, 0),
        (1920, 1080, u32::MAX, 10),
        (1920, 1080, 1_000_000, u32::MAX),
        (65_535, 65_535, 120, 10),
        (1, 1, 1, 1),
    ];
    for (w, h, fps, secs) in cases {
        let r = std::panic::catch_unwind(|| {
            let p = choose(w, h, fps, secs, Some(0));
            let _ = rpicam_vid_args(&p);
            let _ = cvi_still_args(&p);
            p
        });
        let p = r.unwrap_or_else(|_| panic!("panicked on {w}x{h}@{fps} for {secs}s"));
        assert!(p.gop >= 1);
        assert!(p.bitrate_bps >= 250_000);
    }
}

#[test]
fn absurd_fps_reports_top_level_not_a_fit() {
    // Nothing holds this; the module falls back to 5.2 and the caller must
    // not read that as "fits".
    assert_eq!(level_for(1920, 1080, u32::MAX), "5.2");
    let (max_mbps, _, _) = limits("5.2");
    assert!(8160u64 * u64::from(u32::MAX) > max_mbps);
}
