// SPDX-License-Identifier: MIT
//! Exposure settings that leave no gap between frames, so a one-frame LCD
//! glitch (~16 ms at 60 Hz) cannot fall between two exposures.
//!
//! The exposure is the frame interval minus the sensor's minimum
//! vertical-blanking overhead. A longer exposure than auto-exposure chose
//! would brighten the picture, so the analogue gain is scaled down by the
//! same factor; below gain 1.0 that is impossible and the plan warns.

#![allow(dead_code)]

/// Result of [`full_frame`].
#[derive(Debug, Clone, PartialEq)]
pub struct ExposurePlan {
    /// Frames per second.
    pub fps: f32,
    /// 1e6 / fps, in microseconds.
    pub frame_interval_us: u32,
    /// Exposure time per frame.
    pub exposure_us: u32,
    /// Time per frame the sensor is not exposing (interval - exposure).
    pub gap_us: u32,
    /// exposure / interval, 0..=1.
    pub coverage: f32,
    /// Gain to use; `None` when the current auto gain is unknown.
    pub analogue_gain: Option<f32>,
    /// Things the caller should tell the agent.
    pub warnings: Vec<String>,
}

/// Plan an exposure covering the whole frame interval.
///
/// `min_frame_overhead_us` is the shortest time the sensor needs between the
/// end of one exposure and the start of the next. `current_exposure_us` and
/// `current_gain` are what auto-exposure picked (0 / non-positive when
/// unknown); the gain is scaled so brightness stays the same.
pub fn full_frame(
    fps: f32,
    min_frame_overhead_us: u32,
    current_exposure_us: u32,
    current_gain: f32,
) -> ExposurePlan {
    let mut warnings = Vec::new();
    let fps = if fps.is_finite() && fps > 0.0 {
        fps
    } else {
        warnings.push(format!("invalid fps {fps}, using 30"));
        30.0
    };
    let interval = (1_000_000.0 / fps).round().max(1.0) as u32;
    let exposure = if min_frame_overhead_us >= interval {
        warnings.push(format!(
            "frame overhead {min_frame_overhead_us} us is not shorter than the {interval} us frame interval; the sensor cannot run at {fps} fps"
        ));
        1
    } else {
        interval - min_frame_overhead_us
    };
    let gap = interval - exposure;
    let coverage = exposure as f32 / interval as f32;

    let known = current_exposure_us > 0 && current_gain.is_finite() && current_gain > 0.0;
    let gain = if !known {
        None
    } else if exposure <= current_exposure_us {
        Some(current_gain)
    } else {
        let scaled = current_gain * current_exposure_us as f32 / exposure as f32;
        if scaled < 1.0 {
            warnings.push(format!(
                "the image will be overexposed: matching the current brightness needs gain {scaled:.2}, below the minimum 1.0; use an ND filter or a lower fps"
            ));
            Some(1.0)
        } else {
            Some(scaled)
        }
    };

    ExposurePlan {
        fps,
        frame_interval_us: interval,
        exposure_us: exposure,
        gap_us: gap,
        coverage,
        analogue_gain: gain,
        warnings,
    }
}

/// `rpicam-vid` options: `--framerate`, `--shutter` (µs) and `--gain`.
pub fn rpicam_vid_args(plan: &ExposurePlan) -> Vec<String> {
    let mut a = vec![
        "--framerate".to_string(),
        format!("{}", plan.fps),
        "--shutter".to_string(),
        plan.exposure_us.to_string(),
    ];
    if let Some(g) = plan.analogue_gain {
        a.extend(["--gain".to_string(), format!("{g:.3}")]);
    }
    a
}

/// `cvi-still` options for the plan.
///
/// The option names are provisional: cvi-still's video-mode command line
/// must match them (or this function must follow it). The frame rate is
/// chosen by the sensor mode, not by an option here.
pub fn cvi_still_args(plan: &ExposurePlan) -> Vec<String> {
    let mut a = vec!["--exposure-us".to_string(), plan.exposure_us.to_string()];
    if let Some(g) = plan.analogue_gain {
        a.extend(["--gain".to_string(), format!("{g:.3}")]);
    }
    a
}

/// One line, e.g. `exposure 16.4 ms of 16.7 ms frame (98% coverage, 0.3 ms gap)`.
pub fn describe(plan: &ExposurePlan) -> String {
    format!(
        "exposure {:.1} ms of {:.1} ms frame ({:.0}% coverage, {:.1} ms gap)",
        plan.exposure_us as f32 / 1000.0,
        plan.frame_interval_us as f32 / 1000.0,
        plan.coverage * 100.0,
        plan.gap_us as f32 / 1000.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_at_30_60_120() {
        for (fps, iv) in [(30.0, 33_333), (60.0, 16_667), (120.0, 8_333)] {
            let p = full_frame(fps, 300, 5000, 2.0);
            assert_eq!(p.frame_interval_us, iv);
            assert_eq!(p.exposure_us, iv - 300);
            assert_eq!(p.gap_us, 300);
            assert!(p.coverage >= 0.95, "{fps}: {}", p.coverage);
        }
    }

    #[test]
    fn describe_line() {
        let p = full_frame(60.0, 300, 5000, 4.0);
        assert_eq!(
            describe(&p),
            "exposure 16.4 ms of 16.7 ms frame (98% coverage, 0.3 ms gap)"
        );
    }

    #[test]
    fn gain_scales_down() {
        // 8333 us -> 16367 us: gain 8 -> ~4.07
        let p = full_frame(60.0, 300, 8_000, 8.0);
        let g = p.analogue_gain.unwrap();
        assert!((g - 8.0 * 8000.0 / 16_367.0).abs() < 1e-3, "{g}");
        assert!(p.warnings.is_empty());
    }

    #[test]
    fn gain_kept_when_exposure_shorter() {
        let p = full_frame(120.0, 300, 30_000, 3.0);
        assert_eq!(p.analogue_gain, Some(3.0));
    }

    #[test]
    fn gain_below_one_warns() {
        let p = full_frame(30.0, 300, 4_000, 2.0);
        assert_eq!(p.analogue_gain, Some(1.0));
        assert_eq!(p.warnings.len(), 1);
        assert!(p.warnings[0].contains("overexposed"));
        assert!(p.warnings[0].contains("ND filter"));
    }

    #[test]
    fn unknown_current_gives_no_gain() {
        let p = full_frame(60.0, 300, 0, 0.0);
        assert_eq!(p.analogue_gain, None);
        assert!(!rpicam_vid_args(&p).contains(&"--gain".to_string()));
        assert!(!cvi_still_args(&p).contains(&"--gain".to_string()));
    }

    #[test]
    fn overhead_too_large_warns() {
        let p = full_frame(120.0, 9_000, 1000, 1.0);
        assert!(p.warnings.iter().any(|w| w.contains("cannot run")));
        assert_eq!(p.exposure_us, 1);
    }

    #[test]
    fn rpicam_args() {
        let p = full_frame(60.0, 300, 8_000, 8.0);
        let a = rpicam_vid_args(&p);
        assert_eq!(
            a,
            ["--framerate", "60", "--shutter", "16367", "--gain", "3.910"]
        );
    }

    #[test]
    fn cvi_args() {
        let p = full_frame(60.0, 300, 8_000, 8.0);
        assert_eq!(
            cvi_still_args(&p),
            ["--exposure-us", "16367", "--gain", "3.910"]
        );
    }
}
