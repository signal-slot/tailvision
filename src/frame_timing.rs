// SPDX-License-Identifier: MIT
//! Frame-timing analysis for video recordings: could this recording have
//! missed a one-frame (~16 ms at 60 Hz) LCD glitch?
//!
//! [`analyze`] takes the per-frame presentation timestamps of a recording, in
//! microseconds, and — optionally — the per-frame sensor exposure times, also
//! in microseconds, and answers the questions a glitch hunter cares about:
//!
//! * how many frames arrived, at what nominal interval and measured fps;
//! * how much the arrival times jitter (p95 absolute deviation);
//! * where timestamps jumped (gaps longer than 1.5× the frame interval) and
//!   how many frames each gap stands for;
//! * whether the exposure covered the whole frame interval or left dark time
//!   in which a one-frame event could have come and gone unseen.
//!
//! [`analyze_with_expected_interval`] does the same with the frame period the
//! recording asked for, which timestamps alone cannot show: a recording that
//! lost every second frame looks like a steady one at half the rate.
//!
//! Timestamps may arrive in any order and may repeat (an encoder or the ISP
//! can duplicate a frame); they are sorted before differencing, and repeated
//! timestamps count as duplicates rather than as gaps.
//!
//! [`display_frame_seen`] answers the paired question on the display side:
//! with this camera fps and exposure coverage, is a single display frame
//! (default 60 Hz, i.e. ~16.7 ms of refreshed content) always caught at least
//! partially? Note that this ignores rolling-shutter readout and refresh-beat
//! aliasing (banding); the model here is the coarse "exposure on, dark gap
//! off" one.

/// The display refresh rate assumed when the caller does not say: the common
/// 60 Hz panel.
pub const DEFAULT_DISPLAY_REFRESH_HZ: f64 = 60.0;

/// A timestamp jump longer than [`GAP_FACTOR`] × the frame interval.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Gap {
    /// Index (in sorted order) of the frame the gap follows.
    pub after_frame: usize,
    /// Index (in sorted order) of the frame the gap precedes.
    pub before_frame: usize,
    /// Length of the gap in microseconds.
    pub gap_us: u64,
    /// Frames the gap stands for: `round(gap_us / interval) - 1`, at least 1.
    /// An estimate — a slow-down and a drop look the same from timestamps.
    pub missing_frames: usize,
}

/// What [`analyze`] says about a recording's frame timing.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct FrameTimingReport {
    /// Number of timestamps given (duplicates included).
    pub frame_count: usize,
    /// Timestamps that repeat an earlier one; not gaps, not extra frames.
    pub duplicate_timestamps: usize,
    /// Median of the positive inter-frame differences, in microseconds;
    /// `None` when there are no positive differences at all.
    pub nominal_interval_us: Option<u64>,
    /// The frame period the recording asked for, when the caller gave one
    /// ([`analyze_with_expected_interval`]). Gaps and coverage are measured
    /// against the shorter of this and [`Self::nominal_interval_us`].
    pub expected_interval_us: Option<u64>,
    /// Frames per second over the whole span: `(distinct timestamps - 1) /
    /// span`. Repeated timestamps are not counted: a frame delivered twice is
    /// one moment of the screen, not two, so it must not raise the rate.
    /// `None` with fewer than two distinct timestamps.
    pub measured_fps: Option<f64>,
    /// p95 of `|diff - nominal_interval_us|` over the positive differences,
    /// in microseconds. Small for a steady stream, large when the pipeline
    /// stalls unpredictably.
    pub jitter_p95_us: f64,
    /// Every gap longer than [`GAP_FACTOR`] × the frame interval, in order.
    pub gaps: Vec<Gap>,
    /// Sum of [`Gap::missing_frames`] over all gaps.
    pub dropped_frames: usize,
    /// Smallest `exposure / frame interval` over the frames, when exposures
    /// were given and a frame interval could be derived. Below 1.0 the sensor
    /// sat dark for part of each frame interval.
    pub exposure_min_coverage: Option<f64>,
    /// Median of the same ratio.
    pub exposure_median_coverage: Option<f64>,
    /// True when the timestamps or the measured exposure show that this
    /// recording could have missed a one-frame event: frames were dropped,
    /// the dark time between exposures is at least one display frame long
    /// (the same answer [`display_frame_seen`] gives on the same numbers), or
    /// the input is too degenerate to tell (then the safe answer is "yes").
    ///
    /// Unknown exposure (no exposure times given) does not set it: a clean
    /// stream from a source that reports no exposure would otherwise always
    /// be flagged. The `sentence` says the coverage is unknown instead, and
    /// [`Self::exposure_min_coverage`] is `None`.
    pub may_miss_one_frame_events: bool,
    /// A short human sentence saying the same thing, for tool replies.
    pub sentence: String,
}

/// A gap counts as dropped frames only when it is longer than this multiple
/// of the nominal interval. 1.5× tolerates ordinary jitter while catching a
/// missing 60 fps frame (2×) and beyond.
pub const GAP_FACTOR: f64 = 1.5;

/// Below this exposure/interval ratio the report's sentence warns that the
/// sensor sat dark between exposures, so a one-frame display event is only
/// partly exposed and looks weaker in the recording. Whether the event can
/// vanish entirely depends on the frame rate too (the dark gap against one
/// display frame, see [`display_frame_seen`]); only that sets
/// [`FrameTimingReport::may_miss_one_frame_events`].
pub const COVERAGE_FLOOR: f64 = 0.9;

/// Analyze a recording's frame timing from its timestamps alone.
///
/// * `presentation_ts_us` — one presentation timestamp per frame, in
///   microseconds. Order does not matter; duplicates are tolerated.
/// * `exposures_us` — per-frame exposure times in microseconds, when the
///   source reports them. If given, its length must match
///   `presentation_ts_us` (a mismatch is treated as "no exposures", since
///   pairing them up would be guesswork).
///
/// The frame interval is taken from the timestamps (the median interval), so
/// a recording in which most intervals are gaps — every second frame lost —
/// looks like a steady recording at the lower rate. When the frame period
/// the recording asked for is known, use [`analyze_with_expected_interval`].
#[must_use]
pub fn analyze(presentation_ts_us: &[u64], exposures_us: Option<&[u64]>) -> FrameTimingReport {
    analyze_with_expected_interval(presentation_ts_us, exposures_us, None)
}

/// [`analyze`] with the frame period the recording asked for
/// (`expected_interval_us`, e.g. cvi-still's `frame_period_us` or
/// `1e6 / fps` given to rpicam-vid).
///
/// Gaps and exposure coverage are measured against the shorter of the
/// expected interval and the observed median interval, so drops are found
/// even when they are the majority of the intervals, and a camera that runs
/// faster than asked is still judged against its real interval. `None` or
/// `Some(0)` behaves exactly like [`analyze`].
#[must_use]
pub fn analyze_with_expected_interval(
    presentation_ts_us: &[u64],
    exposures_us: Option<&[u64]>,
    expected_interval_us: Option<u64>,
) -> FrameTimingReport {
    let frame_count = presentation_ts_us.len();
    let expected_interval_us = expected_interval_us.filter(|e| *e > 0);
    let mut sorted = presentation_ts_us.to_vec();
    sorted.sort_unstable();
    sorted.dedup();

    let duplicate_timestamps = frame_count.saturating_sub(sorted.len());

    // Differences between consecutive distinct timestamps (all positive after
    // the dedup); the duplicates carry no timing information, so they are
    // excluded from interval statistics (they still count towards
    // frame_count).
    let diffs: Vec<u64> = sorted.windows(2).map(|w| w[1] - w[0]).collect();

    let nominal = median_u64(&diffs);
    // The interval gaps and coverage are measured against.
    let reference = match (nominal, expected_interval_us) {
        (Some(n), Some(e)) => Some(n.min(e)),
        (n, _) => n,
    };

    let measured_fps = if sorted.len() >= 2 {
        let span = sorted[sorted.len() - 1] - sorted[0];
        if span > 0 {
            Some((sorted.len() - 1) as f64 * 1_000_000.0 / span as f64)
        } else {
            None
        }
    } else {
        None
    };

    let jitter_p95_us = match nominal {
        Some(nom) if !diffs.is_empty() => {
            let mut devs: Vec<f64> = diffs
                .iter()
                .map(|d| (*d as f64 - nom as f64).abs())
                .collect();
            devs.sort_by(f64::total_cmp);
            percentile_nearest_rank(&devs, 0.95)
        }
        _ => 0.0,
    };

    let mut gaps = Vec::new();
    let mut dropped_frames = 0usize;
    if let Some(reference) = reference {
        for (i, gap_us) in diffs.iter().copied().enumerate() {
            if gap_us as f64 > GAP_FACTOR * reference as f64 {
                let missing = ((gap_us as f64 / reference as f64).round() as usize)
                    .saturating_sub(1)
                    .max(1);
                dropped_frames = dropped_frames.saturating_add(missing);
                gaps.push(Gap {
                    after_frame: i,
                    before_frame: i + 1,
                    gap_us,
                    missing_frames: missing,
                });
            }
        }
    }

    let (exposure_min_coverage, exposure_median_coverage) = match (exposures_us, reference) {
        (Some(exposures), Some(reference)) if exposures.len() == frame_count => {
            let reference = reference as f64;
            let mut covs: Vec<f64> = exposures.iter().map(|e| *e as f64 / reference).collect();
            covs.sort_by(f64::total_cmp);
            (Some(covs[0]), Some(median_f64(&covs)))
        }
        _ => (None, None),
    };

    // The same question `display_frame_seen` answers, on the same numbers, so
    // the two public answers cannot disagree.
    let beat = match (exposure_min_coverage, reference) {
        (Some(cov), Some(reference)) => Some(display_frame_seen(
            1_000_000.0 / reference as f64,
            Some(cov),
            DEFAULT_DISPLAY_REFRESH_HZ,
        )),
        _ => None,
    };

    let too_degenerate = nominal.is_none();
    let may_miss = too_degenerate
        || dropped_frames > 0
        || beat
            .as_ref()
            .is_some_and(|b| !b.always_seen_at_least_partially);

    let sentence = build_sentence(
        frame_count,
        measured_fps,
        dropped_frames,
        gaps.len(),
        exposure_min_coverage,
        beat.as_ref(),
        too_degenerate,
    );

    FrameTimingReport {
        frame_count,
        duplicate_timestamps,
        nominal_interval_us: nominal,
        expected_interval_us,
        measured_fps,
        jitter_p95_us,
        gaps,
        dropped_frames,
        exposure_min_coverage,
        exposure_median_coverage,
        may_miss_one_frame_events: may_miss,
        sentence,
    }
}

/// Whether a single display frame is always seen at least partially by a
/// camera running at `camera_fps` with exposure coverage `exposure_coverage`
/// (exposure time / frame interval, as [`FrameTimingReport`] reports it).
///
/// The model: the camera exposes for `coverage / fps` seconds and is dark for
/// the rest of the `1 / fps` interval. A display state lasts
/// `1 / display_refresh_hz` seconds. An interval of dark time can hide a
/// display state entirely only when the dark gap is at least as long as the
/// display frame, so the guarantee holds exactly when
///
/// ```text
/// (1 - coverage) / camera_fps < 1 / display_refresh_hz
/// ```
///
/// i.e. the dark gap is shorter than one display frame. With unknown
/// coverage the exposure is assumed to fill the whole interval (coverage
/// 1.0) and [`DisplayBeat::assumed_full_coverage`] says so.
///
/// This ignores rolling-shutter readout and the beat between camera frame
/// rate and display refresh (banding): a camera at exactly 60 fps against a
/// 60 Hz panel can still show slow-moving bands. It answers only "can a
/// one-frame display event vanish between two exposures".
#[derive(Debug, Clone, serde::Serialize)]
pub struct DisplayBeat {
    /// Camera frames per second the answer was computed for.
    pub camera_fps: f64,
    /// Display refresh rate in hertz.
    pub display_refresh_hz: f64,
    /// Exposure coverage used (the given one, or 1.0 when assumed).
    pub exposure_coverage: f64,
    /// True when the assumed coverage was a stand-in, not a measurement.
    pub assumed_full_coverage: bool,
    /// One display frame's duration in milliseconds.
    pub display_frame_ms: f64,
    /// The camera's dark time between exposures, in milliseconds.
    pub dark_gap_ms: f64,
    /// True when no display frame can hide entirely in the dark gap.
    pub always_seen_at_least_partially: bool,
    /// Short human sentence saying the same thing.
    pub sentence: String,
}

/// Whether a display frame is always seen at least partially: see the
/// module-level note above [`DisplayBeat`].
#[must_use]
pub fn display_frame_seen(
    camera_fps: f64,
    exposure_coverage: Option<f64>,
    display_refresh_hz: f64,
) -> DisplayBeat {
    let (coverage, assumed) = match exposure_coverage {
        Some(c) if c.is_finite() && c >= 0.0 => (c.min(1.0), false),
        _ => (1.0, true),
    };
    let display_frame_ms = 1000.0 / display_refresh_hz;
    let interval_ms = 1000.0 / camera_fps;
    let dark_gap_ms = (1.0 - coverage) * interval_ms;
    let always = dark_gap_ms < display_frame_ms;
    let sentence = if assumed {
        format!(
            "Camera at {camera_fps:.1} fps against a {display_refresh_hz:.0} Hz display: exposure \
             time unknown, assumed to fill the whole frame interval; \
             {}",
            if always {
                "every display frame overlaps at least one exposure."
            } else {
                "a one-frame display event can fall entirely between exposures."
            }
        )
    } else {
        format!(
            "Camera at {camera_fps:.1} fps with {:.0}% exposure coverage against a \
             {display_refresh_hz:.0} Hz display: dark gap {dark_gap_ms:.1} ms vs display frame \
             {display_frame_ms:.1} ms, so {}",
            coverage * 100.0,
            if always {
                "every display frame is seen at least partially."
            } else {
                "a one-frame display event can fall entirely in the dark gap."
            }
        )
    };
    DisplayBeat {
        camera_fps,
        display_refresh_hz,
        exposure_coverage: coverage,
        assumed_full_coverage: assumed,
        display_frame_ms,
        dark_gap_ms,
        always_seen_at_least_partially: always,
        sentence,
    }
}

/// [`display_frame_seen`] against the default 60 Hz panel.
#[must_use]
pub fn display_frame_seen_with_default_refresh(
    camera_fps: f64,
    exposure_coverage: Option<f64>,
) -> DisplayBeat {
    display_frame_seen(camera_fps, exposure_coverage, DEFAULT_DISPLAY_REFRESH_HZ)
}

fn build_sentence(
    frame_count: usize,
    measured_fps: Option<f64>,
    dropped_frames: usize,
    gap_count: usize,
    exposure_min_coverage: Option<f64>,
    beat: Option<&DisplayBeat>,
    too_degenerate: bool,
) -> String {
    if too_degenerate || frame_count < 2 {
        return format!(
            "Only {frame_count} frame timestamp(s): too few to judge whether one-frame events \
             could be missed."
        );
    }
    let head = match measured_fps {
        Some(fps) => format!("{frame_count} frames at {fps:.1} fps"),
        None => format!("{frame_count} frames"),
    };
    let mut sentences = vec![if dropped_frames > 0 {
        format!(
            "{head}: {dropped_frames} frame(s) dropped in {gap_count} gap(s) — this recording \
             may have missed one-frame events."
        )
    } else {
        format!("{head}: no dropped frames.")
    }];
    sentences.push(match (exposure_min_coverage, beat) {
        (Some(cov), Some(beat)) if !beat.always_seen_at_least_partially => format!(
            "Exposure covered only {:.0}% of the frame interval at minimum: the sensor was dark \
             for {:.1} ms between exposures, long enough for a one-frame ({:.1} ms) event to fall \
             in the dark and be missed.",
            cov * 100.0,
            beat.dark_gap_ms,
            beat.display_frame_ms
        ),
        (Some(cov), Some(beat)) if cov < COVERAGE_FLOOR => format!(
            "Exposure covered only {:.0}% of the frame interval at minimum: the sensor was dark \
             for {:.1} ms between exposures, shorter than one display frame ({:.1} ms), so a \
             one-frame event is still caught but only partly exposed and may look weaker.",
            cov * 100.0,
            beat.dark_gap_ms,
            beat.display_frame_ms
        ),
        (Some(cov), _) if dropped_frames > 0 => format!(
            "Exposure covered at least {:.0}% of every delivered frame interval.",
            cov.min(1.0) * 100.0
        ),
        (Some(cov), _) => format!(
            "Exposure covered at least {:.0}% of every frame interval, so a one-frame event \
             should be visible.",
            cov.min(1.0) * 100.0
        ),
        (None, _) => "Exposure times were not reported, so whether the exposure covered the \
                      whole frame interval is unknown."
            .to_string(),
    });
    sentences.join(" ")
}

/// Median of a non-empty slice, or `None` when empty.
fn median_u64(v: &[u64]) -> Option<u64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_unstable();
    let mid = s.len() / 2;
    Some(if s.len() % 2 == 1 {
        s[mid]
    } else {
        // `s[mid - 1] <= s[mid]`, so this cannot overflow.
        s[mid - 1] + (s[mid] - s[mid - 1]) / 2
    })
}

/// Median of a non-empty slice of f64.
fn median_f64(v: &[f64]) -> f64 {
    if v.len() % 2 == 1 {
        v[v.len() / 2]
    } else {
        (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2.0
    }
}

/// p95 by nearest rank: the element at `ceil(q * n)` in sorted order.
fn percentile_nearest_rank(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME_US: u64 = 16_667; // ~60 fps

    fn steady(n: u64, interval_us: u64) -> Vec<u64> {
        (0..n).map(|i| i * interval_us).collect()
    }

    #[test]
    fn steady_60fps_is_clean() {
        let ts = steady(300, FRAME_US);
        let r = analyze(&ts, None);
        assert_eq!(r.frame_count, 300);
        assert_eq!(r.duplicate_timestamps, 0);
        assert_eq!(r.nominal_interval_us, Some(FRAME_US));
        assert!(r.measured_fps.unwrap() > 59.9 && r.measured_fps.unwrap() < 60.1);
        assert!(r.gaps.is_empty());
        assert_eq!(r.dropped_frames, 0);
        assert_eq!(r.exposure_min_coverage, None);
        assert!(!r.may_miss_one_frame_events);
        assert!(r.sentence.contains("no dropped frames"), "{}", r.sentence);
    }

    #[test]
    fn three_frame_drop_is_one_gap_of_three_missing() {
        let mut ts = steady(100, FRAME_US);
        // Remove frames 50, 51, 52: the gap from 49 to 53 spans 4 intervals.
        for i in (50..=52).rev() {
            ts.remove(i);
        }
        let r = analyze(&ts, None);
        assert_eq!(r.frame_count, 97);
        assert_eq!(r.gaps.len(), 1);
        let g = &r.gaps[0];
        assert_eq!(g.after_frame, 49);
        assert_eq!(g.before_frame, 50);
        assert_eq!(g.gap_us, 4 * FRAME_US);
        assert_eq!(g.missing_frames, 3);
        assert_eq!(r.dropped_frames, 3);
        assert!(r.may_miss_one_frame_events);
        assert!(r.sentence.contains("3 frame(s) dropped"), "{}", r.sentence);
    }

    #[test]
    fn jitter_shows_up_in_p95() {
        // Alternate short and long intervals: half at 12 ms, half at 22 ms.
        let mut ts = vec![0u64];
        let mut t = 0u64;
        for i in 0..200 {
            t += if i % 2 == 0 { 12_000 } else { 22_000 };
            ts.push(t);
        }
        let r = analyze(&ts, None);
        // Median of {12k, 22k} is 17k; every diff deviates by 5k, so p95 is 5k.
        assert_eq!(r.nominal_interval_us, Some(17_000));
        assert!(
            (r.jitter_p95_us - 5_000.0).abs() < 1.0,
            "{}",
            r.jitter_p95_us
        );
        assert!(r.gaps.is_empty()); // 22k < 1.5 * 17k = 25.5k
        assert!(!r.may_miss_one_frame_events);
    }

    #[test]
    fn duplicates_and_shuffled_order_are_handled() {
        let mut ts = steady(100, FRAME_US);
        // Duplicate a few frames and shuffle the order.
        ts.push(ts[10]);
        ts.push(ts[10]);
        ts.push(ts[99]);
        let mut shuffled = ts.clone();
        // A simple deterministic shuffle (no rand dependency).
        for i in (1..shuffled.len()).rev() {
            let j = (i * 7 + 3) % (i + 1);
            shuffled.swap(i, j);
        }
        assert_ne!(shuffled, ts);
        let a = analyze(&ts, None);
        let b = analyze(&shuffled, None);
        assert_eq!(a, b);
        assert_eq!(a.frame_count, 103);
        assert_eq!(a.duplicate_timestamps, 3);
        assert_eq!(a.nominal_interval_us, Some(FRAME_US));
        assert!(a.gaps.is_empty());
        assert_eq!(a.dropped_frames, 0);
        assert!(!a.may_miss_one_frame_events);
    }

    #[test]
    fn duplicate_frames_do_not_hide_a_real_drop() {
        // 100 frames at 60 fps, frames 50..52 missing, and the pipeline
        // duplicated frame 49 and 60 — the gap must still be seen.
        let mut ts = steady(100, FRAME_US);
        for i in (50..=52).rev() {
            ts.remove(i);
        }
        ts.push(49 * FRAME_US);
        ts.push(60 * FRAME_US);
        let r = analyze(&ts, None);
        assert_eq!(r.duplicate_timestamps, 2);
        assert_eq!(r.gaps.len(), 1);
        assert_eq!(r.dropped_frames, 3);
        assert!(r.may_miss_one_frame_events);
    }

    #[test]
    fn coverage_flags_may_miss_only_when_the_dark_gap_can_hide_a_display_frame() {
        // 20 fps at half coverage: 25 ms dark between exposures, longer than a
        // 16.7 ms display frame, so a one-frame event can vanish.
        let ts = steady(60, 50_000);
        let r = analyze(&ts, Some(&[25_000; 60]));
        assert!(r.may_miss_one_frame_events);
        assert!(r.sentence.contains("be missed"), "{}", r.sentence);

        let ts = steady(60, FRAME_US);
        // 60 fps at half coverage: 8.3 ms dark, shorter than a display frame:
        // the event is caught, only weaker. Warned about, not flagged.
        let exposures: Vec<u64> = vec![FRAME_US / 2; 60];
        let r = analyze(&ts, Some(&exposures));
        assert!(
            (r.exposure_min_coverage.unwrap() - 0.5).abs() < 0.01,
            "{:?}",
            r.exposure_min_coverage
        );
        assert!(
            (r.exposure_median_coverage.unwrap() - 0.5).abs() < 0.01,
            "{:?}",
            r.exposure_median_coverage
        );
        assert!(!r.may_miss_one_frame_events);
        assert!(r.sentence.contains("dark"), "{}", r.sentence);
        assert!(r.sentence.contains("weaker"), "{}", r.sentence);

        // Exposure covering the whole interval: clean.
        let exposures: Vec<u64> = vec![FRAME_US; 60];
        let r = analyze(&ts, Some(&exposures));
        assert!(
            (r.exposure_min_coverage.unwrap() - 1.0).abs() < 0.01,
            "{:?}",
            r.exposure_min_coverage
        );
        assert!(
            (r.exposure_median_coverage.unwrap() - 1.0).abs() < 0.01,
            "{:?}",
            r.exposure_median_coverage
        );
        assert!(!r.may_miss_one_frame_events);
        assert!(
            r.sentence.contains("one-frame event should be visible"),
            "{}",
            r.sentence
        );
    }

    #[test]
    fn exposure_length_mismatch_is_ignored_not_panicked() {
        let ts = steady(10, FRAME_US);
        let r = analyze(&ts, Some(&[FRAME_US; 3]));
        assert_eq!(r.exposure_min_coverage, None);
        assert!(!r.may_miss_one_frame_events);
    }

    #[test]
    fn degenerate_inputs_flag_safely() {
        let empty = analyze(&[], None);
        assert!(empty.may_miss_one_frame_events);
        assert!(empty.sentence.contains("too few"));

        let one = analyze(&[0], None);
        assert!(one.may_miss_one_frame_events);
        assert_eq!(one.nominal_interval_us, None);
        assert_eq!(one.measured_fps, None);
    }

    #[test]
    fn camera_30fps_vs_60hz_display() {
        // 30 fps camera, exposure filling the whole interval: dark gap 0 ms,
        // shorter than the 16.7 ms display frame — always seen.
        let beat = display_frame_seen(30.0, Some(1.0), 60.0);
        assert!(beat.always_seen_at_least_partially);
        assert!((beat.display_frame_ms - 1000.0 / 60.0).abs() < 0.01);
        assert!(beat.dark_gap_ms.abs() < 0.01);

        // 30 fps camera, 50% coverage: dark gap 16.7 ms — equal to the
        // display frame, so not guaranteed.
        let beat = display_frame_seen(30.0, Some(0.5), 60.0);
        assert!(!beat.always_seen_at_least_partially);
        assert!((beat.dark_gap_ms - 1000.0 / 60.0).abs() < 0.01);

        // 10 fps camera at 50% coverage: 50 ms dark gap hides a 16.7 ms
        // display frame easily.
        let beat = display_frame_seen(10.0, Some(0.5), 60.0);
        assert!(!beat.always_seen_at_least_partially);
        assert!(beat.sentence.contains("dark gap"));

        // 60 fps camera at 90% coverage: dark gap 1.7 ms < 16.7 ms.
        let beat = display_frame_seen(60.0, Some(0.9), 60.0);
        assert!(beat.always_seen_at_least_partially);

        // Unknown coverage: assumed full, flagged as assumed.
        let beat = display_frame_seen(60.0, None, 60.0);
        assert!(beat.assumed_full_coverage);
        assert_eq!(beat.exposure_coverage, 1.0);
        assert!(beat.always_seen_at_least_partially);

        // Default-refresh helper matches the explicit 60 Hz call.
        let a = display_frame_seen_with_default_refresh(30.0, Some(1.0));
        let b = display_frame_seen(30.0, Some(1.0), DEFAULT_DISPLAY_REFRESH_HZ);
        assert_eq!(
            a.always_seen_at_least_partially,
            b.always_seen_at_least_partially
        );
        assert_eq!(a.sentence, b.sentence);
    }

    #[test]
    fn gap_factor_boundary_tells_jitter_from_a_drop() {
        // A gap of 1.44x nominal is jitter (below the 1.5x threshold)...
        let mut ts = steady(10, FRAME_US);
        for t in ts.iter_mut().skip(5) {
            *t += 24_000 - FRAME_US; // the diff between frames 4 and 5 becomes 24 ms
        }
        let r = analyze(&ts, None);
        assert!(r.gaps.is_empty(), "{:?}", r.gaps);
        assert_eq!(r.dropped_frames, 0);

        // ...while a 2-interval gap (a shifted frame) is one missing frame.
        let ts: Vec<u64> = steady(10, FRAME_US)
            .iter()
            .enumerate()
            .map(|(i, t)| if i >= 5 { t + FRAME_US } else { *t })
            .collect();
        let r = analyze(&ts, None);
        assert_eq!(r.gaps.len(), 1);
        assert_eq!(r.dropped_frames, 1);
    }

    // ---- cargo-mutants gap tests (docs/mutants/frame_timing.md) ----

    #[test]
    fn expected_interval_zero_is_ignored_and_a_positive_one_is_kept() {
        let ts = steady(20, 17_000);
        let plain = analyze(&ts, None);
        let zero = analyze_with_expected_interval(&ts, None, Some(0));
        assert_eq!(zero.expected_interval_us, None);
        assert_eq!(zero, plain);
        let kept = analyze_with_expected_interval(&ts, None, Some(20_000));
        assert_eq!(kept.expected_interval_us, Some(20_000));
        // The shorter of the two is the reference, so the nominal stays.
        assert_eq!(kept.nominal_interval_us, Some(17_000));
        // A shorter expected interval turns every 17 ms step into a gap.
        let short = analyze_with_expected_interval(&ts, None, Some(8_000));
        assert_eq!(short.expected_interval_us, Some(8_000));
        assert_eq!(short.gaps.len(), 19);
    }

    #[test]
    fn nominal_interval_and_fps_are_exact_for_a_late_starting_stream() {
        let ts = [5_000u64, 15_000, 25_000, 35_000];
        let r = analyze(&ts, None);
        assert_eq!(r.nominal_interval_us, Some(10_000));
        assert_eq!(r.measured_fps, Some(100.0));
        // Two distinct timestamps are enough for a rate.
        let r = analyze(&[5_000, 15_000], None);
        assert_eq!(r.measured_fps, Some(100.0));
        // One distinct timestamp is not.
        assert_eq!(analyze(&[5_000, 5_000], None).measured_fps, None);
        assert_eq!(analyze(&[5_000], None).measured_fps, None);
    }

    #[test]
    fn jitter_is_zero_for_a_single_interval_and_measured_otherwise() {
        // One diff: the median is the diff itself, so no deviation.
        assert_eq!(analyze(&[0, 10_000], None).jitter_p95_us, 0.0);
        // Diffs 10, 10, 40 ms: median 10 ms, deviations 0, 0, 30 ms; p95 of
        // three values is the largest.
        let r = analyze(&[0, 10_000, 20_000, 60_000], None);
        assert_eq!(r.jitter_p95_us, 30_000.0);
    }

    #[test]
    fn display_frame_seen_ignores_unusable_coverage_values() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.5] {
            let b = display_frame_seen(30.0, Some(bad), 60.0);
            assert!(b.assumed_full_coverage, "{bad}");
            assert_eq!(b.exposure_coverage, 1.0, "{bad}");
        }
        let b = display_frame_seen(30.0, Some(0.5), 60.0);
        assert!(!b.assumed_full_coverage);
        assert_eq!(b.exposure_coverage, 0.5);
        // Zero is a valid (if useless) measurement.
        let b = display_frame_seen(30.0, Some(0.0), 60.0);
        assert!(!b.assumed_full_coverage);
        assert_eq!(b.exposure_coverage, 0.0);
        // Above 1.0 is clamped, not assumed.
        let b = display_frame_seen(30.0, Some(1.5), 60.0);
        assert!(!b.assumed_full_coverage);
        assert_eq!(b.exposure_coverage, 1.0);
    }

    #[test]
    fn build_sentence_says_too_few_below_two_frames_only() {
        let few = |n, degenerate| build_sentence(n, None, 0, 0, None, None, degenerate);
        assert!(few(0, false).starts_with("Only 0 frame"));
        assert!(few(1, false).starts_with("Only 1 frame"));
        assert!(few(5, true).starts_with("Only 5 frame"));
        assert!(!few(2, false).starts_with("Only"), "{}", few(2, false));
    }

    #[test]
    fn exposure_sentence_differs_with_and_without_dropped_frames() {
        let full = vec![FRAME_US; 60];
        let ts = steady(60, FRAME_US);
        let r = analyze(&ts, Some(&full));
        assert!(
            r.sentence
                .contains("so a one-frame event should be visible"),
            "{}",
            r.sentence
        );
        assert!(!r.sentence.contains("delivered"), "{}", r.sentence);

        let mut dropped = ts.clone();
        dropped.remove(30);
        let r = analyze(&dropped, Some(&vec![FRAME_US; 59]));
        assert_eq!(r.dropped_frames, 1);
        assert!(
            r.sentence.contains("of every delivered frame interval"),
            "{}",
            r.sentence
        );
        assert!(!r.sentence.contains("should be visible"), "{}", r.sentence);
    }

    #[test]
    fn may_miss_follows_the_real_frame_interval_not_a_remainder() {
        // 1.67 fps at half coverage: 300 ms dark, far longer than a display
        // frame, so a one-frame event can vanish.
        let ts = steady(10, 600_000);
        let r = analyze(&ts, Some(&[300_000; 10]));
        assert_eq!(r.exposure_min_coverage, Some(0.5));
        assert!(r.may_miss_one_frame_events);
        assert!(r.sentence.contains("be missed"), "{}", r.sentence);
        // The same stream at full coverage is fine.
        let r = analyze(&ts, Some(&[600_000; 10]));
        assert!(!r.may_miss_one_frame_events);
    }

    #[test]
    fn median_u64_handles_odd_even_and_empty() {
        assert_eq!(median_u64(&[]), None);
        assert_eq!(median_u64(&[7]), Some(7));
        assert_eq!(median_u64(&[3, 1, 2]), Some(2));
        assert_eq!(median_u64(&[10, 20]), Some(15));
        assert_eq!(median_u64(&[40, 10, 30, 20]), Some(25));
        assert_eq!(median_u64(&[1, 2, 3, 4]), Some(2));
        assert_eq!(median_u64(&[u64::MAX, u64::MAX]), Some(u64::MAX));
    }

    #[test]
    fn median_f64_handles_odd_and_even() {
        assert_eq!(median_f64(&[4.0]), 4.0);
        assert_eq!(median_f64(&[1.0, 2.0, 3.0]), 2.0);
        assert_eq!(median_f64(&[1.0, 3.0]), 2.0);
        assert_eq!(median_f64(&[1.0, 2.0, 3.0, 4.0]), 2.5);
        assert_eq!(median_f64(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]), 3.5);
    }

    #[test]
    fn percentile_nearest_rank_picks_ceil_q_n() {
        let v: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(percentile_nearest_rank(&v, 0.95), 19.0);
        assert_eq!(percentile_nearest_rank(&v, 0.5), 10.0);
        assert_eq!(percentile_nearest_rank(&v, 1.0), 20.0);
        assert_eq!(percentile_nearest_rank(&v, 0.0), 1.0);
        assert_eq!(percentile_nearest_rank(&[], 0.95), 0.0);
        // A quantile past 1 clamps to the last element.
        assert_eq!(percentile_nearest_rank(&[1.0, 2.0, 3.0, 4.0], 1.5), 4.0);
    }

    #[test]
    fn a_gap_of_exactly_gap_factor_is_not_a_drop() {
        // Nominal 10 ms; one step of exactly 1.5x (15 ms) is on the line.
        let mut ts = steady(10, 10_000);
        for t in ts.iter_mut().skip(5) {
            *t += 5_000;
        }
        let r = analyze(&ts, None);
        assert_eq!(r.nominal_interval_us, Some(10_000));
        assert!(r.gaps.is_empty(), "{:?}", r.gaps);
        // One microsecond more crosses it (rounds to 2 intervals: 1 missing).
        for t in ts.iter_mut().skip(5) {
            *t += 1;
        }
        let r = analyze(&ts, None);
        assert_eq!(r.gaps.len(), 1);
        assert_eq!(r.gaps[0].gap_us, 15_001);
        assert_eq!(r.gaps[0].missing_frames, 1);
    }

    #[test]
    fn coverage_exactly_at_the_floor_is_not_warned_about() {
        let ts = steady(20, 10_000);
        let r = analyze(&ts, Some(&[9_000; 20]));
        assert_eq!(r.exposure_min_coverage, Some(COVERAGE_FLOOR));
        assert!(!r.may_miss_one_frame_events);
        assert!(r.sentence.contains("should be visible"), "{}", r.sentence);
        assert!(!r.sentence.contains("only 90%"), "{}", r.sentence);
        // Just below the floor is warned about.
        let r = analyze(&ts, Some(&[8_900; 20]));
        assert!(r.sentence.contains("only 89%"), "{}", r.sentence);
    }
}
