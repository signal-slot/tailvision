// SPDX-License-Identifier: MIT
//! H.264 encoder parameters for `record`, chosen so a one-frame glitch
//! survives compression: enough bits per frame that a brief black frame or
//! tear is not smeared by rate control, and a keyframe every second so a
//! player can seek close to any event.
//!
//! The same [`EncodeParams`] feed both boards: rpicam-vid on the Pi (its
//! hardware encoder) and cvi-still's video mode on the LicheeRV (CVI VENC).

#![allow(dead_code)]

/// Bits per pixel per frame to start from (screen content compresses well,
/// but glitches are exactly the content that does not).
const BITS_PER_PIXEL: f64 = 0.1;
const MIN_BITRATE_BPS: u32 = 2_000_000;
const MAX_BITRATE_BPS: u32 = 20_000_000;
/// Never reduce below this even when space is short.
const FLOOR_BITRATE_BPS: u32 = 250_000;
/// MP4 container and rate-control overshoot allowance.
const OVERHEAD: f64 = 1.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateControl {
    Cbr,
    Vbr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EncodeParams {
    pub bitrate_bps: u32,
    /// Keyframe interval in frames.
    pub gop: u32,
    /// H.264 level as text: "3", "4", "4.1", "4.2", "5", "5.1", "5.2".
    pub level: &'static str,
    pub profile: &'static str,
    pub rc: RateControl,
    pub notes: Vec<String>,
}

/// H.264 Table A-1: (level, MaxMBPS macroblocks/s, MaxFS macroblocks/frame).
const LEVELS: &[(&str, u32, u32)] = &[
    ("1", 1_485, 99),
    ("1.1", 3_000, 396),
    ("1.2", 6_000, 396),
    ("1.3", 11_880, 396),
    ("2", 11_880, 396),
    ("2.1", 19_800, 792),
    ("2.2", 20_250, 1_620),
    ("3", 40_500, 1_620),
    ("3.1", 108_000, 3_600),
    ("3.2", 216_000, 5_120),
    ("4", 245_760, 8_192),
    ("4.1", 245_760, 8_192),
    ("4.2", 522_240, 8_704),
    ("5", 589_824, 22_080),
    ("5.1", 983_040, 36_864),
    ("5.2", 2_073_600, 36_864),
];

/// Lowest level whose MaxMBPS and MaxFS hold the stream (5.2 if none does).
/// Level 4.0 and 4.1 share limits, so 4 wins.
pub fn level_for(width: u32, height: u32, fps: u32) -> &'static str {
    let mbs = width.div_ceil(16) * height.div_ceil(16);
    let mbps = u64::from(mbs) * u64::from(fps);
    LEVELS
        .iter()
        .find(|&&(_, max_mbps, max_fs)| mbs <= max_fs && mbps <= u64::from(max_mbps))
        .map_or("5.2", |l| l.0)
}

pub fn choose(
    width: u32,
    height: u32,
    fps: u32,
    seconds: u32,
    free_bytes: Option<u64>,
) -> EncodeParams {
    let fps = fps.max(1);
    let mut notes = Vec::new();
    let want = (f64::from(width) * f64::from(height) * f64::from(fps) * BITS_PER_PIXEL) as u64;
    let mut bitrate = want.clamp(u64::from(MIN_BITRATE_BPS), u64::from(MAX_BITRATE_BPS)) as u32;
    if u64::from(bitrate) != want {
        notes.push(format!("bitrate clamped from {want} to {bitrate} bit/s"));
    }
    if let Some(free) = free_bytes {
        let secs = f64::from(seconds.max(1));
        let need = f64::from(bitrate) / 8.0 * secs * OVERHEAD;
        if need > free as f64 {
            let fit = (free as f64 * 8.0 / (secs * OVERHEAD)) as u64;
            let new = fit.clamp(u64::from(FLOOR_BITRATE_BPS), u64::from(bitrate)) as u32;
            notes.push(format!(
                "bitrate reduced from {bitrate} to {new} bit/s: {free} bytes free for {seconds} s"
            ));
            bitrate = new;
        }
    }
    EncodeParams {
        bitrate_bps: bitrate,
        gop: fps,
        level: level_for(width, height, fps),
        profile: "high",
        rc: RateControl::Cbr,
        notes,
    }
}

/// Arguments for `rpicam-vid`. Its encoder only knows levels 4, 4.1 and 4.2,
/// so the level is clamped into that range.
pub fn rpicam_vid_args(p: &EncodeParams) -> Vec<String> {
    let level = match p.level {
        "4.1" => "4.1",
        "4.2" => "4.2",
        l if level_rank(l) > level_rank("4.2") => "4.2",
        _ => "4",
    };
    vec![
        "--bitrate".into(),
        p.bitrate_bps.to_string(),
        "--intra".into(),
        p.gop.to_string(),
        "--level".into(),
        level.into(),
        "--profile".into(),
        p.profile.into(),
    ]
}

/// Arguments for cvi-still's video mode. The cvi-still CLI must match these
/// names (`--bitrate` in bit/s, `--gop` in frames); as of writing
/// lichee/cvi-still/cvi-still.c does not have them yet, so the cvi-still
/// item has to add exactly these two options.
pub fn cvi_still_args(p: &EncodeParams) -> Vec<String> {
    vec![
        "--bitrate".into(),
        p.bitrate_bps.to_string(),
        "--gop".into(),
        p.gop.to_string(),
    ]
}

fn level_rank(l: &str) -> usize {
    LEVELS.iter().position(|x| x.0 == l).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        assert_eq!(level_for(2304, 1296, 30), "5");
        assert_eq!(level_for(2304, 1296, 56), "5.1");
        assert_eq!(level_for(1536, 864, 120), "5.1");
        assert_eq!(level_for(1920, 1080, 60), "4.2");
        assert_eq!(level_for(640, 480, 30), "3");
    }

    #[test]
    fn clamping() {
        let lo = choose(640, 480, 30, 10, None);
        assert_eq!(lo.bitrate_bps, 2_000_000);
        assert!(!lo.notes.is_empty());
        let hi = choose(2304, 1296, 120, 10, None);
        assert_eq!(hi.bitrate_bps, 20_000_000);
        let mid = choose(1920, 1080, 60, 10, None);
        assert_eq!(mid.bitrate_bps, 12_441_600);
        assert!(mid.notes.is_empty());
        assert_eq!(mid.gop, 60);
        assert_eq!(mid.profile, "high");
    }

    #[test]
    fn free_space() {
        // 12.4 Mbit/s * 10 s * 1.05 = ~16 MB; give 4 MB.
        let p = choose(1920, 1080, 60, 10, Some(4_000_000));
        assert!(p.bitrate_bps < 3_100_000 && p.bitrate_bps > 3_000_000);
        assert!(p.notes.iter().any(|n| n.contains("reduced")));
        let ok = choose(1920, 1080, 60, 10, Some(1 << 30));
        assert_eq!(ok.bitrate_bps, 12_441_600);
        let tiny = choose(1920, 1080, 60, 10, Some(10));
        assert_eq!(tiny.bitrate_bps, 250_000);
    }

    #[test]
    fn arg_lists() {
        let p = choose(1920, 1080, 60, 10, None);
        assert_eq!(
            rpicam_vid_args(&p),
            [
                "--bitrate",
                "12441600",
                "--intra",
                "60",
                "--level",
                "4.2",
                "--profile",
                "high"
            ]
        );
        assert_eq!(cvi_still_args(&p), ["--bitrate", "12441600", "--gop", "60"]);
        let big = choose(2304, 1296, 56, 10, None);
        assert_eq!(rpicam_vid_args(&big)[5], "4.2");
        let small = choose(640, 480, 30, 10, None);
        assert_eq!(rpicam_vid_args(&small)[5], "4");
    }

    #[test]
    fn free_space_threshold_is_exact() {
        // 640x480x30 clamps to 2 Mbit/s: need = 2e6 / 8 * 10 s * 1.05 = 2_625_000 B.
        let at = choose(640, 480, 30, 10, Some(2_625_000));
        assert_eq!(at.bitrate_bps, 2_000_000);
        assert!(
            !at.notes.iter().any(|n| n.contains("reduced")),
            "{:?}",
            at.notes
        );
        let below = choose(640, 480, 30, 10, Some(2_624_999));
        assert!(below.bitrate_bps < 2_000_000, "{}", below.bitrate_bps);
        assert!(below.notes.iter().any(|n| n.contains("reduced")));
        let above = choose(640, 480, 30, 10, Some(2_625_001));
        assert_eq!(above.bitrate_bps, 2_000_000);
        assert!(!above.notes.iter().any(|n| n.contains("reduced")));
        // The reduced rate is what just fits: free * 8 / (secs * 1.05).
        let half = choose(640, 480, 30, 10, Some(1_312_500));
        assert_eq!(half.bitrate_bps, 1_000_000);
    }

    #[test]
    fn rpicam_level_4_1_is_kept() {
        let mut p = choose(1920, 1080, 30, 10, None);
        p.level = "4.1";
        assert_eq!(rpicam_vid_args(&p)[5], "4.1");
        p.level = "4.2";
        assert_eq!(rpicam_vid_args(&p)[5], "4.2");
    }
}
