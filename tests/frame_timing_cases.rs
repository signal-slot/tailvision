// SPDX-License-Identifier: MIT
//! Frame-timing analysis (`src/frame_timing.rs`) on synthetic per-frame
//! timestamp streams: a steady 56 fps recording, 30 fps with drops spread over
//! the whole recording, a run of consecutive drops, ±1 ms jitter that must not
//! be counted as drops, exposure that fills the frame interval against exposure
//! that covers half of it, timestamps that repeat or go backwards, and empty
//! and single-frame inputs.
//!
//! Host-only, no board, no fixtures: every stream is built here from a frame
//! period. The periods are the ones the boards report — `frame_period_us:
//! 17850` at 56 fps for the LicheeRV Nano's 2304x1296 binned mode
//! (`lichee/README.md`) — so the numbers below are the ones a real recording
//! produces rather than round figures.
//!
//! The last section holds the findings this file first recorded against the
//! module (once `#[ignore]`d), now fixed in the module or, where the first
//! expectation could not hold, restated; each says which.

#[path = "../src/frame_timing.rs"]
#[allow(dead_code)]
mod frame_timing;

use frame_timing::{
    COVERAGE_FLOOR, DEFAULT_DISPLAY_REFRESH_HZ, GAP_FACTOR, analyze,
    analyze_with_expected_interval, display_frame_seen, display_frame_seen_with_default_refresh,
};

/// The LicheeRV Nano's measured frame period at 56 fps, microseconds
/// (`frame_period_us` in the video-mode info record).
const P56: u64 = 17_850;
/// One frame at 30 fps, microseconds.
const P30: u64 = 33_333;
/// One 60 Hz display frame, microseconds: the event a recording must not miss.
const DISPLAY_FRAME_US: u64 = 16_667;

/// `n` timestamps one frame period apart, starting at 0.
fn stream(n: u64, period_us: u64) -> Vec<u64> {
    (0..n).map(|i| i * period_us).collect()
}

/// A 20-frame stream whose one long interval (between frames 10 and 11) is
/// `long_us`; every other interval is one frame period.
fn stream_with_one_long_interval(long_us: u64) -> Vec<u64> {
    let mut ts = stream(20, P56);
    for t in ts.iter_mut().skip(11) {
        *t += long_us - P56;
    }
    ts
}

/// The intervals of `ts`, in order.
fn diffs(ts: &[u64]) -> Vec<u64> {
    ts.windows(2).map(|w| w[1] - w[0]).collect()
}

// ---- steady recordings ----

#[test]
fn steady_56fps_has_no_drops_and_no_jitter() {
    // 10 s of the LicheeRV Nano's measured 56 fps: 561 frames at 17850 us.
    let ts = stream(561, P56);
    let r = analyze(&ts, None);

    assert_eq!(r.frame_count, 561);
    assert_eq!(r.duplicate_timestamps, 0);
    assert_eq!(r.nominal_interval_us, Some(P56));
    assert!((r.measured_fps.unwrap() - 1_000_000.0 / P56 as f64).abs() < 1e-9);
    assert!(r.measured_fps.unwrap() > 56.0 && r.measured_fps.unwrap() < 56.1);
    assert_eq!(r.jitter_p95_us, 0.0);
    assert!(r.gaps.is_empty(), "{:?}", r.gaps);
    assert_eq!(r.dropped_frames, 0);
    assert!(!r.may_miss_one_frame_events);
    assert!(r.sentence.contains("561 frames"), "{}", r.sentence);
    assert!(r.sentence.contains("no dropped frames"), "{}", r.sentence);
}

#[test]
fn steady_56fps_with_full_exposure_is_clean() {
    let ts = stream(561, P56);
    // The exposure of a full-frame-exposure recording: it fills the interval.
    let exposures = vec![P56; ts.len()];
    let r = analyze(&ts, Some(&exposures));

    assert!((r.exposure_min_coverage.unwrap() - 1.0).abs() < 1e-9);
    assert!(
        (r.exposure_median_coverage.unwrap() - 1.0).abs() < 1e-9,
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

// ---- dropped frames ----

#[test]
fn thirty_fps_with_nine_dropped_frames_spread_over_the_recording() {
    // The venc-bench shape: a 30 fps recording in which the recorder missed
    // nine single frames, spread over the recording rather than clustered. 310
    // frames were made and 301 arrived.
    const MADE: u64 = 310;
    const DROPPED: [u64; 9] = [17, 51, 85, 119, 153, 187, 221, 255, 289];
    let ts: Vec<u64> = stream(MADE, P30)
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !DROPPED.contains(&(*i as u64)))
        .map(|(_, t)| t)
        .collect();
    assert_eq!(ts.len(), 301);

    let r = analyze(&ts, None);
    assert_eq!(r.frame_count, 301);
    assert_eq!(r.duplicate_timestamps, 0);

    // The median interval is still one frame: nine doubled intervals out of
    // 300 do not move it.
    assert_eq!(r.nominal_interval_us, Some(P30));
    assert_eq!(r.gaps.len(), 9, "{:?}", r.gaps);
    assert!(
        r.gaps.iter().all(|g| g.missing_frames == 1),
        "each gap stands for one missing frame: {:?}",
        r.gaps
    );
    assert_eq!(r.dropped_frames, 9);
    assert!(r.may_miss_one_frame_events);
    assert!(
        r.sentence.contains("9 frame(s) dropped in 9 gap(s)"),
        "{}",
        r.sentence
    );

    // Each gap sits where a frame was dropped, and no gap is a false positive:
    // a doubled interval is exactly two frame periods. `after_frame` counts
    // delivered frames, so the i-th dropped frame follows `dropped - 1 - i` of
    // them.
    for (i, (g, dropped)) in r.gaps.iter().zip(DROPPED).enumerate() {
        assert_eq!(g.gap_us, 2 * P30, "gap after frame {}", g.after_frame);
        assert_eq!(
            g.after_frame,
            dropped as usize - 1 - i,
            "the gap after delivered frame {} is the drop of made frame {dropped}",
            g.after_frame
        );
        assert_eq!(g.before_frame, g.after_frame + 1);
    }

    // Nine drops over 300 intervals are 3% of them, so they are below the p95
    // rank: the jitter stays 0 and the drops are found by the gaps alone. A
    // reader of the report must not expect jitter to reveal sparse drops.
    assert_eq!(r.jitter_p95_us, 0.0, "{}", r.jitter_p95_us);
    // And the measured rate over the span is below 30 fps, because the frames
    // that never arrived are not in the stream.
    let expected_fps = 300.0 * 1_000_000.0 / ((MADE - 1) * P30) as f64;
    assert!(
        (r.measured_fps.unwrap() - expected_fps).abs() < 1e-9,
        "{} vs {expected_fps}",
        r.measured_fps.unwrap()
    );
}

#[test]
fn a_run_of_consecutive_drops_is_one_gap_of_that_many_missing_frames() {
    // One drop of three frames in a row, and the same for runs of 1..=5.
    for run in 1..=5u64 {
        let mut ts = stream(100, P56);
        for i in (50..50 + run).rev() {
            ts.remove(i as usize);
        }
        let r = analyze(&ts, None);

        assert_eq!(r.frame_count, (100 - run) as usize, "run {run}");
        assert_eq!(r.gaps.len(), 1, "run {run}: {:?}", r.gaps);
        let g = &r.gaps[0];
        assert_eq!(g.after_frame, 49, "run {run}");
        assert_eq!(g.before_frame, 50, "run {run}");
        assert_eq!(g.gap_us, (run + 1) * P56, "run {run}");
        assert_eq!(g.missing_frames, run as usize, "run {run}");
        assert_eq!(r.dropped_frames, run as usize, "run {run}");
        assert!(r.may_miss_one_frame_events, "run {run}");
    }
}

#[test]
fn the_gap_threshold_sits_between_jitter_and_a_missing_frame() {
    // Just under GAP_FACTOR x the nominal interval: a slow frame, not a drop.
    let under = analyze(&stream_with_one_long_interval(26_774), None);
    assert!(under.gaps.is_empty(), "{:?}", under.gaps);
    assert_eq!(under.dropped_frames, 0);
    assert!(!under.may_miss_one_frame_events);

    // One microsecond over the threshold: a missing frame.
    let over = analyze(&stream_with_one_long_interval(26_776), None);
    assert_eq!(over.gaps.len(), 1, "{:?}", over.gaps);
    assert_eq!(over.dropped_frames, 1);
    assert!(over.may_miss_one_frame_events);

    // The threshold is where the constant says it is.
    assert_eq!(GAP_FACTOR, 1.5);
    assert_eq!((GAP_FACTOR * P56 as f64) as u64, 26_775);
}

// ---- jitter ----

#[test]
fn jitter_of_plus_minus_one_millisecond_is_not_counted_as_drops() {
    // 600 intervals alternating ±1 ms around the 56 fps period: the largest is
    // 18850 us, well under the 26775 us threshold, so nothing is a drop.
    let mut ts = vec![0u64];
    let mut t = 0u64;
    for i in 0..600 {
        t += if i % 2 == 0 { P56 - 1_000 } else { P56 + 1_000 };
        ts.push(t);
    }
    let r = analyze(&ts, None);

    assert_eq!(r.frame_count, 601);
    assert_eq!(r.nominal_interval_us, Some(P56));
    assert!(r.gaps.is_empty(), "{:?}", r.gaps);
    assert_eq!(r.dropped_frames, 0);
    assert!(!r.may_miss_one_frame_events);
    // The jitter is reported, not hidden: p95 deviation is 1 ms.
    assert!(
        (r.jitter_p95_us - 1_000.0).abs() < 1.0,
        "jitter_p95_us {}",
        r.jitter_p95_us
    );
}

#[test]
fn random_jitter_within_one_millisecond_never_invents_a_drop() {
    // xorshift, so the stream is reproducible without a rand dependency.
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut ts = vec![0u64];
    let mut t = 0u64;
    for _ in 0..600 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        // An interval within ±1 ms of the frame period.
        t += (P56 - 1_000) + state % 2_001;
        ts.push(t);
    }
    assert!(
        diffs(&ts)
            .iter()
            .all(|d| (P56 as i64 - *d as i64).abs() <= 1_000)
    );

    let r = analyze(&ts, None);
    assert_eq!(r.frame_count, 601);
    assert!(r.gaps.is_empty(), "{:?}", r.gaps);
    assert_eq!(r.dropped_frames, 0);
    assert!(!r.may_miss_one_frame_events);
    assert!(
        r.jitter_p95_us <= 1_000.0,
        "jitter_p95_us {} must not exceed the jitter put in",
        r.jitter_p95_us
    );
}

// ---- exposure coverage ----

#[test]
fn exposure_of_half_the_interval_reports_the_dark_time_and_flags_it_when_a_frame_can_hide() {
    let ts = stream(120, P56);

    // Full coverage: the exposure is the whole frame interval.
    let full = analyze(&ts, Some(&vec![P56; ts.len()]));
    assert!((full.exposure_min_coverage.unwrap() - 1.0).abs() < 1e-9);
    assert!(
        (full.exposure_median_coverage.unwrap() - 1.0).abs() < 1e-9,
        "{:?}",
        full.exposure_median_coverage
    );
    assert!(!full.may_miss_one_frame_events);

    // Half coverage: 8.9 ms of every 17.85 ms. The report says the sensor sat
    // dark between exposures. The dark gap is shorter than one 16.7 ms display
    // frame, so a one-frame event is still caught (only weaker) and the
    // recording is not flagged — the answer `display_frame_seen` gives on the
    // same numbers (see `coverage_floor_and_the_beat_model_agree_on_half_coverage`).
    let half = analyze(&ts, Some(&vec![P56 / 2; ts.len()]));
    let min = half.exposure_min_coverage.unwrap();
    assert!((min - 0.5).abs() < 1e-9, "{min}");
    assert!(
        (half.exposure_median_coverage.unwrap() - 0.5).abs() < 1e-9,
        "{:?}",
        half.exposure_median_coverage
    );
    assert!(min < COVERAGE_FLOOR, "{min} vs {COVERAGE_FLOOR}");
    assert!(!half.may_miss_one_frame_events);
    assert!(half.sentence.contains("dark"), "{}", half.sentence);
    assert!(half.sentence.contains("weaker"), "{}", half.sentence);

    // Half coverage at 25 fps: 20 ms dark between exposures, longer than one
    // display frame, so a one-frame event can vanish and the recording is
    // flagged.
    let slow = stream(120, 40_000);
    let half25 = analyze(&slow, Some(&vec![20_000; slow.len()]));
    assert!(half25.may_miss_one_frame_events);
    assert!(half25.sentence.contains("dark"), "{}", half25.sentence);
    assert!(half25.sentence.contains("be missed"), "{}", half25.sentence);

    // The coverage floor is the constant the sentence quotes.
    assert_eq!(COVERAGE_FLOOR, 0.9);
}

#[test]
fn at_30fps_half_coverage_lets_a_60hz_frame_hide_in_the_dark_gap() {
    // 30 fps: a 33.3 ms interval, so half coverage leaves a 16.7 ms dark gap —
    // as long as one 60 Hz display frame, which can therefore fall entirely
    // inside it.
    let beat = display_frame_seen(30.0, Some(0.5), DEFAULT_DISPLAY_REFRESH_HZ);
    assert!(!beat.always_seen_at_least_partially);
    assert!(!beat.assumed_full_coverage);
    assert!(
        (beat.dark_gap_ms - DISPLAY_FRAME_US as f64 / 1000.0).abs() < 0.01,
        "dark_gap_ms {}",
        beat.dark_gap_ms
    );
    assert!(
        beat.sentence.contains("can fall entirely in the dark gap"),
        "{}",
        beat.sentence
    );

    // The same 50% coverage at 56 fps leaves only an 8.9 ms dark gap, shorter
    // than one display frame: the beat model says the frame is still seen. See
    // `coverage_floor_and_the_beat_model_disagree_on_half_coverage` below.
    let fast = display_frame_seen(56.0, Some(0.5), DEFAULT_DISPLAY_REFRESH_HZ);
    assert!(fast.always_seen_at_least_partially);
    assert!(fast.dark_gap_ms < 1000.0 / 60.0);

    // Unknown coverage is assumed full and says so.
    let assumed = display_frame_seen_with_default_refresh(56.0, None);
    assert!(assumed.assumed_full_coverage);
    assert_eq!(assumed.exposure_coverage, 1.0);
    assert!(assumed.always_seen_at_least_partially);
}

// ---- timestamps that repeat or go backwards ----

#[test]
fn timestamps_that_repeat_or_go_backwards_do_not_panic_and_do_not_invent_drops() {
    let mut ts = stream(50, P56);
    // A frame delivered twice, and a timestamp that arrives out of order.
    ts.push(ts[7]);
    ts.push(ts[3]);
    let r = analyze(&ts, None);

    assert_eq!(r.frame_count, 52);
    assert_eq!(r.duplicate_timestamps, 2);
    assert!(r.gaps.is_empty(), "{:?}", r.gaps);
    assert_eq!(r.dropped_frames, 0);
    assert!(!r.may_miss_one_frame_events);
    assert_eq!(r.nominal_interval_us, Some(P56));

    // Repeating and reordering change the counts, not the timing.
    let clean = analyze(&stream(50, P56), None);
    assert_eq!(r.nominal_interval_us, clean.nominal_interval_us);
    assert_eq!(r.gaps, clean.gaps);

    // A fully reversed stream sorts back to the same thing.
    let mut reversed = stream(50, P56);
    reversed.reverse();
    assert_eq!(analyze(&reversed, None), clean);
}

#[test]
fn repeated_timestamps_and_extreme_values_are_survivable() {
    // Every frame stamped with the same time: no interval at all.
    let same = analyze(&[7u64; 10], None);
    assert_eq!(same.frame_count, 10);
    assert_eq!(same.duplicate_timestamps, 9);
    assert_eq!(same.nominal_interval_us, None);
    assert_eq!(same.measured_fps, None);
    assert!(same.gaps.is_empty());
    assert_eq!(same.dropped_frames, 0);
    // Too degenerate to judge, so the safe answer is "yes, it may miss".
    assert!(same.may_miss_one_frame_events);
    assert!(same.sentence.contains("too few"), "{}", same.sentence);

    // The extremes of u64 do not overflow or panic. Timestamps that large are
    // not real, but the analysis must not take the process down.
    let extreme = analyze(&[0u64, 1, u64::MAX - 1, u64::MAX], None);
    assert_eq!(extreme.frame_count, 4);
    assert_eq!(extreme.gaps.len(), 1);
    assert!(extreme.dropped_frames > 0);
    assert!(extreme.may_miss_one_frame_events);
}

// ---- degenerate inputs ----

#[test]
fn empty_and_single_frame_inputs_report_safely() {
    let empty = analyze(&[], None);
    assert_eq!(empty.frame_count, 0);
    assert_eq!(empty.duplicate_timestamps, 0);
    assert_eq!(empty.nominal_interval_us, None);
    assert_eq!(empty.measured_fps, None);
    assert_eq!(empty.jitter_p95_us, 0.0);
    assert!(empty.gaps.is_empty());
    assert_eq!(empty.dropped_frames, 0);
    assert_eq!(empty.exposure_min_coverage, None);
    assert_eq!(empty.exposure_median_coverage, None);
    assert!(empty.may_miss_one_frame_events);
    assert!(empty.sentence.contains("too few"), "{}", empty.sentence);

    // Exposures for an empty recording are ignored rather than paired with
    // nothing.
    let empty_with_exposures = analyze(&[], Some(&[]));
    assert_eq!(empty_with_exposures.exposure_min_coverage, None);
    assert!(empty_with_exposures.may_miss_one_frame_events);

    // One frame: nothing to difference, so the safe answer again.
    let one = analyze(&[12_345], None);
    assert_eq!(one.frame_count, 1);
    assert_eq!(one.nominal_interval_us, None);
    assert_eq!(one.measured_fps, None);
    assert!(one.gaps.is_empty());
    assert_eq!(one.dropped_frames, 0);
    assert!(one.may_miss_one_frame_events);
    assert!(one.sentence.contains("too few"), "{}", one.sentence);

    // One frame with its exposure: still no interval to cover.
    let one_with_exposure = analyze(&[12_345], Some(&[P56]));
    assert_eq!(one_with_exposure.exposure_min_coverage, None);
    assert!(one_with_exposure.may_miss_one_frame_events);
}

#[test]
fn exposure_of_the_wrong_length_is_ignored_not_paired_with_nothing() {
    let ts = stream(10, P56);
    let short = analyze(&ts, Some(&[P56; 3]));
    assert_eq!(short.exposure_min_coverage, None);
    assert_eq!(short.exposure_median_coverage, None);
    assert!(!short.may_miss_one_frame_events);

    let long = analyze(&ts, Some(&[P56; 11]));
    assert_eq!(long.exposure_min_coverage, None);
}

// ---- findings first recorded against the module, now settled ----

/// `measured_fps` once had a field doc giving `(frame_count - 1) / span` while
/// the code differenced the *deduplicated* timestamps. The code is the right
/// one — a frame delivered twice is one moment of the screen, so counting it
/// would raise the rate above what the camera delivered (and `frame_count`
/// counts duplicates) — so the doc was fixed and this test pins the
/// deduplicated rate instead of the old documented one.
#[test]
fn measured_fps_does_not_count_repeated_timestamps() {
    // 100 frames at 56 fps, frame 40 delivered twice.
    let mut ts = stream(100, P56);
    ts.push(ts[40]);
    let r = analyze(&ts, None);

    assert_eq!(r.frame_count, 101);
    assert_eq!(r.duplicate_timestamps, 1);
    let span = (100 - 1) * P56;
    let deduplicated =
        (r.frame_count - r.duplicate_timestamps - 1) as f64 * 1_000_000.0 / span as f64;
    assert!(
        (r.measured_fps.unwrap() - deduplicated).abs() < 1e-9,
        "measured_fps {} vs the deduplicated {deduplicated}",
        r.measured_fps.unwrap()
    );
    // And it equals the rate of the same stream without the repeat.
    assert_eq!(
        r.measured_fps,
        analyze(&stream(100, P56), None).measured_fps
    );
}

/// The sentence of a recording that lost frames used to end in "..": the
/// dropped-frames clause ended with a full stop and another was appended when
/// no exposure coverage was known. The sentence goes straight into the
/// `record` tool reply. Fixed in the module.
#[test]
fn the_sentence_of_a_recording_that_lost_frames_ends_in_one_full_stop() {
    let mut ts = stream(100, P56);
    ts.remove(50);
    for exposures in [None, Some(vec![P56; 99]), Some(vec![P56 / 4; 99])] {
        let r = analyze(&ts, exposures.as_deref());
        assert_eq!(r.dropped_frames, 1);
        assert!(r.sentence.ends_with('.'), "{:?}", r.sentence);
        assert!(!r.sentence.contains(".."), "{:?}", r.sentence);
    }
}

/// This case first asked that a recording with no exposure information be
/// flagged as `may_miss_one_frame_events`. That expectation contradicts the
/// cases above that pin a clean stream without exposures as *not* flagged
/// (steady 56 fps, ±1 ms jitter, the gap threshold, repeated timestamps,
/// exposures of the wrong length): the flag says what the timestamps and the
/// measured exposure *show*, and a source that reports no exposure would
/// otherwise be flagged on every recording, which makes the flag useless.
/// What was really wrong is that the report then said nothing about the
/// unknown coverage. Now it says so, and never claims the event "should be
/// visible".
#[test]
fn unknown_exposure_coverage_is_stated_not_cleared() {
    let ts = stream(300, P56);
    let r = analyze(&ts, None);

    assert_eq!(r.exposure_min_coverage, None);
    assert!(!r.may_miss_one_frame_events);
    assert!(r.sentence.contains("unknown"), "{}", r.sentence);
    assert!(!r.sentence.contains("should be visible"), "{}", r.sentence);
}

/// `analyze` takes the frame interval to be the *median* of the observed
/// intervals and calls an interval a gap when it exceeds 1.5× that. When drops
/// are the majority of the intervals, the median *is* a gap, and from the
/// timestamps alone a recording that lost every second 30 fps frame is
/// indistinguishable from a steady 15 fps one. The first form of this case
/// asked `analyze(&ts, None)` to report the drops, which no function of the
/// timestamps can do; the module now takes the frame period the recording
/// asked for (`analyze_with_expected_interval`), and with it the drops are
/// reported.
#[test]
fn drops_that_are_the_majority_are_reported_given_the_expected_period() {
    // 30 fps asked for, every second frame dropped: 15 fps delivered.
    let ts: Vec<u64> = (0..1000u64)
        .filter(|i| i % 2 == 0)
        .map(|i| i * P30)
        .collect();
    assert_eq!(ts.len(), 500);
    let r = analyze_with_expected_interval(&ts, None, Some(P30));

    // The delivered rate is half of what was asked for.
    assert!((r.measured_fps.unwrap() - 15.0).abs() < 0.1);
    assert_eq!(r.expected_interval_us, Some(P30));
    // Every interval is one missing frame.
    assert_eq!(r.gaps.len(), 499, "{:?}", r.gaps.len());
    assert_eq!(r.dropped_frames, 499);
    assert!(r.may_miss_one_frame_events);
    assert!(
        r.sentence.contains("499 frame(s) dropped"),
        "{}",
        r.sentence
    );

    // Keeping one frame in three: every interval is two missing frames.
    let thirds: Vec<u64> = (0..1000u64)
        .filter(|i| i % 3 == 0)
        .map(|i| i * P30)
        .collect();
    let r3 = analyze_with_expected_interval(&thirds, None, Some(P30));
    assert_eq!(r3.dropped_frames, 2 * (thirds.len() - 1));

    // Without the expected period the same stream reads as a steady 15 fps
    // recording: that is the limit of timestamps alone, and the reason the
    // record path should pass the period it asked for.
    let blind = analyze(&ts, None);
    assert_eq!(blind.nominal_interval_us, Some(2 * P30));
    assert_eq!(blind.dropped_frames, 0);

    // Drops that are the minority are found either way: the median stays at
    // one frame period.
    let minority: Vec<u64> = (0..1000u64)
        .filter(|i| i % 2 != 0 || i % 4 == 0)
        .map(|i| i * P30)
        .collect();
    let rm = analyze(&minority, None);
    assert_eq!(rm.nominal_interval_us, Some(P30));
    assert!(rm.dropped_frames > 0, "{:?}", rm.gaps);
    assert_eq!(
        analyze_with_expected_interval(&minority, None, Some(P30)).gaps,
        rm.gaps
    );

    // The expected period changes nothing on a clean stream, also when the
    // camera runs slightly slower than asked (17.9 ms frames for 17.85 asked),
    // and a camera faster than asked is judged against its real interval.
    let clean = stream(200, P56);
    assert_eq!(
        analyze_with_expected_interval(&clean, None, Some(P56)).gaps,
        Vec::new()
    );
    let slower = stream(200, 17_900);
    assert!(
        analyze_with_expected_interval(&slower, None, Some(P56))
            .gaps
            .is_empty()
    );
    let faster = stream(200, P56);
    assert!(
        analyze_with_expected_interval(&faster, None, Some(P30))
            .gaps
            .is_empty()
    );
    // `Some(0)` is "not known", not a division by zero.
    assert_eq!(
        analyze_with_expected_interval(&clean, None, Some(0)),
        analyze(&clean, None)
    );
}

/// `COVERAGE_FLOOR`'s doc said that below it "the dark time between exposures
/// is long enough that a one-frame display event can fall entirely inside it",
/// and the flag followed the floor. At 56 fps with 50% coverage the dark time
/// is 8.9 ms, shorter than the 16.7 ms display frame, so `display_frame_seen`
/// said the frame is always seen while the report flagged it. Fixed in the
/// module: the flag now asks the beat model, and the floor only words a
/// warning.
#[test]
fn coverage_floor_and_the_beat_model_agree_on_half_coverage() {
    for (period, coverage_num) in [(P56, 2u64), (P30, 2), (40_000, 2), (P56, 10), (P30, 4)] {
        let ts = stream(120, period);
        let r = analyze(&ts, Some(&vec![period / coverage_num; ts.len()]));
        let beat = display_frame_seen(
            1_000_000.0 / period as f64,
            r.exposure_min_coverage,
            DEFAULT_DISPLAY_REFRESH_HZ,
        );
        assert_eq!(
            r.may_miss_one_frame_events, !beat.always_seen_at_least_partially,
            "period {period} us, coverage {:?}: {} / {}",
            r.exposure_min_coverage, r.sentence, beat.sentence
        );
    }
}
