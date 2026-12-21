// SPDX-License-Identifier: MIT
//! Periodic-event analysis for glitch reports.
//!
//! Takes the events a glitch finder reports (frame index, timestamp, score,
//! duration in frames) and answers the owner's question "does it happen every
//! N seconds, and for how long?". Standalone on purpose: it works on plain
//! tuples and does not depend on `glitch.rs`.
//!
//! * Events on consecutive frames are merged into one *occurrence*.
//! * Intervals between occurrences are measured in timestamps, not frame
//!   counts, so dropped frames do not distort them.
//! * The period is the median interval; the jitter is the median absolute
//!   deviation (MAD) of the intervals after dividing each by the number of
//!   periods it spans (so one missed occurrence does not count as jitter).
//! * Expected grid slots without an occurrence are reported as missing,
//!   unless the camera dropped frames across that slot.

#![allow(dead_code)] // wired in by the record engine

/// One event as reported by the glitch finder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    /// Index into the recording's frames (also into `frame_ts_us`).
    pub frame: u32,
    pub ts_us: u64,
    pub score: f32,
    /// Number of consecutive frames the event spans (0 is treated as 1).
    pub duration_frames: u32,
}

/// Consecutive over-threshold frames merged into one occurrence.
#[derive(Debug, Clone, PartialEq)]
pub struct Occurrence {
    pub start_frame: u32,
    pub end_frame: u32,
    pub frames: u32,
    pub start_us: u64,
    pub end_us: u64,
    pub duration_ms: f64,
    pub max_score: f32,
}

/// A grid slot where an occurrence was expected but none was seen.
#[derive(Debug, Clone, PartialEq)]
pub struct Missing {
    pub expected_us: u64,
    /// The camera dropped frames across this time, so the event may simply
    /// not have been captured. Not counted in `Summary::missing_count`.
    pub in_dropped_gap: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// Input events (before merging).
    pub event_count: usize,
    pub occurrences: Vec<Occurrence>,
    /// Start-to-start intervals between occurrences, in µs.
    pub intervals_us: Vec<u64>,
    /// Median interval, None with fewer than 2 occurrences.
    pub period_us: Option<u64>,
    /// MAD of the per-period-normalised intervals.
    pub jitter_us: Option<u64>,
    pub interval_min_us: Option<u64>,
    pub interval_max_us: Option<u64>,
    pub periodic: bool,
    /// True when there are 2 or 3 occurrences: too few to judge a period
    /// (`MIN_OCCURRENCES` are needed), as opposed to judged not periodic.
    pub too_few: bool,
    pub missing: Vec<Missing>,
    /// Missing slots not explained by dropped frames.
    pub missing_count: usize,
    pub min_frames: u32,
    pub max_frames: u32,
    pub min_duration_ms: f64,
    pub max_duration_ms: f64,
    /// Median frame interval from the timestamps (0 when unknown).
    pub frame_interval_us: u64,
    /// Number of gaps in the timestamps longer than 1.5 frame intervals.
    pub dropped_gaps: usize,
    pub text: String,
}

/// Fraction of the period the jitter may reach and still count as periodic.
const JITTER_LIMIT: f64 = 0.15;
/// The worst single interval (per period spanned) may deviate this much.
/// Random events show a few large deviations even when their median
/// deviation is small by chance.
const MAX_DEV_LIMIT: f64 = 0.30;
/// Missing slots may be at most this fraction of the occurrences.
const MISSING_LIMIT: f64 = 0.34;
const MIN_OCCURRENCES: usize = 4;

fn median(v: &mut [u64]) -> u64 {
    v.sort_unstable();
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2
    }
}

fn median_f(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Analyse `events` of a recording `recording_us` long whose frames were
/// captured at `frame_ts_us` (µs, ascending, one per frame).
pub fn analyze(events: &[Event], _recording_us: u64, frame_ts_us: &[u64]) -> Summary {
    // Frame interval and dropped-frame gaps from the timestamps.
    let mut diffs: Vec<u64> = frame_ts_us
        .windows(2)
        .filter(|w| w[1] > w[0])
        .map(|w| w[1] - w[0])
        .collect();
    let frame_us = if diffs.is_empty() {
        0
    } else {
        median(&mut diffs)
    };
    let mut gaps: Vec<(u64, u64)> = Vec::new();
    if frame_us > 0 {
        for w in frame_ts_us.windows(2) {
            if (w[1].saturating_sub(w[0])) as f64 > 1.5 * frame_us as f64 {
                gaps.push((w[0], w[1]));
            }
        }
    }

    // Merge events on consecutive frames.
    let mut evs: Vec<Event> = events.to_vec();
    evs.sort_by_key(|e| (e.frame, e.ts_us));
    let mut occurrences: Vec<Occurrence> = Vec::new();
    for e in &evs {
        let end = e.frame.saturating_add(e.duration_frames.max(1) - 1);
        match occurrences.last_mut() {
            Some(o) if e.frame <= o.end_frame.saturating_add(1) => {
                o.end_frame = o.end_frame.max(end);
                o.max_score = o.max_score.max(e.score);
            }
            _ => occurrences.push(Occurrence {
                start_frame: e.frame,
                end_frame: end,
                frames: 0,
                start_us: e.ts_us,
                end_us: 0,
                duration_ms: 0.0,
                max_score: e.score,
            }),
        }
    }
    for o in &mut occurrences {
        o.frames = o.end_frame - o.start_frame + 1;
        // End = start of the frame after the last one, by timestamp.
        let end = frame_ts_us
            .get(o.end_frame as usize + 1)
            .copied()
            .or_else(|| frame_ts_us.get(o.end_frame as usize).map(|t| t + frame_us))
            .unwrap_or(o.start_us + o.frames as u64 * frame_us);
        o.end_us = end.max(o.start_us);
        o.duration_ms = (o.end_us - o.start_us) as f64 / 1000.0;
    }

    let intervals: Vec<u64> = occurrences
        .windows(2)
        .map(|w| w[1].start_us.saturating_sub(w[0].start_us))
        .collect();

    let mut period_us = None;
    let mut jitter_us = None;
    let mut periodic = false;
    let mut missing = Vec::new();
    if !intervals.is_empty() {
        let mut tmp = intervals.clone();
        let p = median(&mut tmp).max(1);
        period_us = Some(p);
        // Normalise each interval by the number of periods it spans.
        let norm: Vec<f64> = intervals
            .iter()
            .map(|&iv| iv as f64 / (iv as f64 / p as f64).round().max(1.0))
            .collect();
        let m = median_f(&mut norm.clone());
        let mut dev: Vec<f64> = norm.iter().map(|x| (x - m).abs()).collect();
        let mad = median_f(&mut dev);
        jitter_us = Some(mad.round() as u64);

        // Slot fitting. Each occurrence's slot is the running sum of the
        // whole periods its intervals span (offset from the first event, in
        // periods, rounded interval by interval). Rounding against the
        // intervals' own median keeps iid interval jitter from piling up
        // into a random walk, which rounding offset/period in one go does
        // on long recordings (the median's bias times 60 slots exceeds half
        // a period).
        let t0 = occurrences[0].start_us as f64;
        let mut slot = 0i64;
        let mut slots = vec![0i64];
        for &iv in &intervals {
            slot += (iv as f64 / p as f64).round() as i64;
            slots.push(slot);
        }
        let ts: Vec<f64> = occurrences.iter().map(|o| o.start_us as f64 - t0).collect();
        // Distinct slots in ascending order (two occurrences in one slot are
        // false or extra events and count once).
        let mut distinct: Vec<(i64, f64)> = Vec::new();
        for (&k, &t) in slots.iter().zip(&ts) {
            match distinct.last() {
                Some(&(lk, _)) if lk >= k => {}
                _ => distinct.push((k, t)),
            }
        }
        for w in distinct.windows(2) {
            let (k_a, t_a) = w[0];
            let (k_b, t_b) = w[1];
            let step = (t_b - t_a) / (k_b - k_a) as f64;
            for j in 1..(k_b - k_a) {
                let tu = (t0 + t_a + step * j as f64).max(0.0) as u64;
                let in_gap = gaps.iter().any(|&(g0, g1)| tu >= g0 && tu <= g1);
                missing.push(Missing {
                    expected_us: tu,
                    in_dropped_gap: in_gap,
                });
            }
        }
        let miss = missing.iter().filter(|m| !m.in_dropped_gap).count();
        periodic = occurrences.len() >= MIN_OCCURRENCES
            && mad <= JITTER_LIMIT * p as f64
            && dev.iter().cloned().fold(0.0, f64::max) <= MAX_DEV_LIMIT * p as f64
            && (miss as f64) <= MISSING_LIMIT * occurrences.len() as f64;
    }
    let missing_count = missing.iter().filter(|m| !m.in_dropped_gap).count();

    let min_frames = occurrences.iter().map(|o| o.frames).min().unwrap_or(0);
    let max_frames = occurrences.iter().map(|o| o.frames).max().unwrap_or(0);
    let min_ms = occurrences
        .iter()
        .map(|o| o.duration_ms)
        .fold(f64::INFINITY, f64::min);
    let max_ms = occurrences
        .iter()
        .map(|o| o.duration_ms)
        .fold(0.0, f64::max);
    let min_ms = if min_ms.is_finite() { min_ms } else { 0.0 };

    let mut s = Summary {
        event_count: events.len(),
        intervals_us: intervals.clone(),
        period_us,
        jitter_us,
        interval_min_us: intervals.iter().copied().min(),
        interval_max_us: intervals.iter().copied().max(),
        periodic,
        too_few: occurrences.len() >= 2 && occurrences.len() < MIN_OCCURRENCES,
        missing,
        missing_count,
        min_frames,
        max_frames,
        min_duration_ms: min_ms,
        max_duration_ms: max_ms,
        frame_interval_us: frame_us,
        dropped_gaps: gaps.len(),
        occurrences,
        text: String::new(),
    };
    s.text = describe(&s);
    s
}

fn describe(s: &Summary) -> String {
    let n = s.occurrences.len();
    if n == 0 {
        return "no events".into();
    }
    let len = if s.min_frames == s.max_frames {
        format!("{}", s.min_frames)
    } else {
        format!("{}-{}", s.min_frames, s.max_frames)
    };
    let plural = if s.max_frames == 1 { "frame" } else { "frames" };
    let ms = if s.frame_interval_us == 0 {
        String::new()
    } else if s.min_frames == s.max_frames {
        format!(" ({:.0} ms)", s.max_duration_ms)
    } else {
        format!(" ({:.0}-{:.0} ms)", s.min_duration_ms, s.max_duration_ms)
    };
    let mut out = if n == 1 {
        let o = &s.occurrences[0];
        format!(
            "single occurrence at {:.2} s, {len} {plural}{ms}",
            o.start_us as f64 / 1e6
        )
    } else {
        let p = s.period_us.unwrap_or(0) as f64 / 1e6;
        let j = s.jitter_us.unwrap_or(0) as f64 / 1e6;
        if s.too_few {
            format!(
                "too few events to judge a period: {n} occurrences, intervals {:.2}-{:.2} s (median {p:.2} s); need at least {MIN_OCCURRENCES} events, a recording of about {MIN_OCCURRENCES}x the period (~{:.0} s), each {len} {plural}{ms}",
                s.interval_min_us.unwrap_or(0) as f64 / 1e6,
                s.interval_max_us.unwrap_or(0) as f64 / 1e6,
                MIN_OCCURRENCES as f64 * p,
            )
        } else if s.periodic {
            format!("periodic: {n} occurrences every {p:.2} s (±{j:.2} s), each {len} {plural}{ms}")
        } else {
            format!(
                "not periodic: {n} occurrences, intervals {:.2}-{:.2} s (median {p:.2} s, jitter ±{j:.2} s), each {len} {plural}{ms}",
                s.interval_min_us.unwrap_or(0) as f64 / 1e6,
                s.interval_max_us.unwrap_or(0) as f64 / 1e6,
            )
        }
    };
    if s.missing_count > 0 {
        out.push_str(&format!(
            ", {} expected occurrence(s) missing",
            s.missing_count
        ));
    }
    let masked = s.missing.len() - s.missing_count;
    if masked > 0 {
        out.push_str(&format!(", {masked} slot(s) fall in dropped frames"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: u64 = 16_667;

    fn ts(n: u32) -> Vec<u64> {
        (0..n).map(|i| i as u64 * FRAME).collect()
    }

    fn ev(frame: u32, dur: u32, ts: &[u64]) -> Event {
        Event {
            frame,
            ts_us: ts[frame as usize],
            score: 10.0,
            duration_frames: dur,
        }
    }

    #[test]
    fn periodic_single_frame() {
        let t = ts(1200); // 20 s at 60 fps
        let evs: Vec<Event> = (0..10).map(|k| ev(10 + k * 120, 1, &t)).collect();
        let s = analyze(&evs, 20_000_000, &t);
        assert_eq!(s.event_count, 10);
        assert_eq!(s.occurrences.len(), 10);
        assert!(s.periodic, "{}", s.text);
        let p = s.period_us.unwrap() as f64 / 1e6;
        assert!((p - 2.0).abs() < 0.01);
        assert_eq!(s.jitter_us, Some(0));
        assert_eq!(s.missing_count, 0);
        assert_eq!((s.min_frames, s.max_frames), (1, 1));
        assert!((s.max_duration_ms - 16.667).abs() < 0.1);
        assert!(
            s.text.starts_with("periodic: 10 occurrences every 2.00 s"),
            "{}",
            s.text
        );
    }

    #[test]
    fn jitter_and_missed_occurrence() {
        let t = ts(1200);
        let jit = [0i32, 2, -3, 1, 0, 3, -2, 1, -1];
        let mut evs = Vec::new();
        for (k, j) in jit.iter().enumerate() {
            if k == 4 {
                continue; // missed
            }
            evs.push(ev((10 + k as i32 * 120 + j) as u32, 1, &t));
        }
        let s = analyze(&evs, 18_000_000, &t);
        assert!(s.periodic, "{}", s.text);
        assert_eq!(s.occurrences.len(), 8);
        assert_eq!(s.missing_count, 1);
        let m = &s.missing[0];
        assert!((m.expected_us as f64 / 1e6 - (10.0 * FRAME as f64 / 1e6 + 8.0)).abs() < 0.15);
        let p = s.period_us.unwrap() as f64 / 1e6;
        assert!((p - 2.0).abs() < 0.1, "{p}");
        assert!(s.text.contains("1 expected occurrence(s) missing"));
    }

    #[test]
    fn multi_frame_occurrences_merge() {
        let t = ts(1200);
        let mut evs = Vec::new();
        for k in 0..8u32 {
            let f = 20 + k * 120;
            if k % 2 == 0 {
                // two adjacent single-frame events
                evs.push(ev(f, 1, &t));
                evs.push(ev(f + 1, 1, &t));
            } else {
                evs.push(ev(f, 2, &t)); // one 2-frame event
            }
        }
        let s = analyze(&evs, 16_000_000, &t);
        assert_eq!(s.event_count, 12);
        assert_eq!(s.occurrences.len(), 8);
        assert!(s.occurrences.iter().all(|o| o.frames == 2));
        assert!((s.max_duration_ms - 33.3).abs() < 0.2);
        assert!(s.periodic);
        assert!(s.text.contains("each 2 frames (33 ms)"), "{}", s.text);
    }

    #[test]
    fn mixed_lengths_text() {
        let t = ts(1200);
        let evs = [
            ev(10, 1, &t),
            ev(130, 2, &t),
            ev(250, 1, &t),
            ev(370, 2, &t),
        ];
        let s = analyze(&evs, 8_000_000, &t);
        assert!(s.periodic);
        assert!(s.text.contains("each 1-2 frames (17-33 ms)"), "{}", s.text);
    }

    #[test]
    fn random_events_not_periodic() {
        let t = ts(1800);
        let frames = [37u32, 51, 260, 275, 590, 640, 1100, 1390, 1700];
        let evs: Vec<Event> = frames.iter().map(|&f| ev(f, 1, &t)).collect();
        let s = analyze(&evs, 30_000_000, &t);
        assert!(!s.periodic, "{}", s.text);
        assert!(s.text.starts_with("not periodic"));
        assert!(s.interval_min_us.unwrap() < s.interval_max_us.unwrap());
    }

    #[test]
    fn dropped_frames_gap() {
        // Frames 340..=400 were dropped; the event at frame 370 would have
        // fallen into the gap. Timestamps keep real time, indices shrink.
        let mut t = Vec::new();
        for i in 0..1200u64 {
            if (340..=400).contains(&i) {
                continue;
            }
            t.push(i * FRAME);
        }
        // Occurrences every 120 raw frames: 10, 130, 250, [370 in gap...]
        let raw = [10u64, 130, 250, 490, 610, 730, 850, 970, 1090];
        let idx = |raw: u64| t.iter().position(|&x| x == raw * FRAME).unwrap() as u32;
        let evs: Vec<Event> = raw.iter().map(|&r| ev(idx(r), 1, &t)).collect();
        let s = analyze(&evs, 20_000_000, &t);
        assert_eq!(s.dropped_gaps, 1);
        // Interval 250 -> 490 is measured in time, not index: 4.0 s.
        assert_eq!(s.intervals_us[2], 240 * FRAME);
        assert!(s.periodic, "{}", s.text);
        assert_eq!(s.missing_count, 0, "{}", s.text);
        assert_eq!(s.missing.len(), 1);
        assert!(s.missing[0].in_dropped_gap);
        assert!(s.text.contains("fall in dropped frames"));
    }

    #[test]
    fn empty_input() {
        let s = analyze(&[], 10_000_000, &ts(600));
        assert_eq!(s.event_count, 0);
        assert!(s.occurrences.is_empty());
        assert!(!s.periodic);
        assert_eq!(s.period_us, None);
        assert_eq!(s.text, "no events");
        let s = analyze(&[], 0, &[]);
        assert_eq!(s.text, "no events");
    }

    #[test]
    fn single_and_two_occurrences() {
        let t = ts(600);
        let s = analyze(&[ev(100, 1, &t)], 10_000_000, &t);
        assert!(!s.periodic);
        assert!(s.text.starts_with("single occurrence"), "{}", s.text);
        let s = analyze(&[ev(100, 1, &t), ev(220, 1, &t)], 10_000_000, &t);
        assert!(!s.periodic, "needs at least 3 occurrences");
        assert_eq!(s.period_us, Some(120 * FRAME));
    }

    #[test]
    fn no_frame_timestamps() {
        let evs = [
            Event {
                frame: 1,
                ts_us: 1_000_000,
                score: 5.0,
                duration_frames: 1,
            },
            Event {
                frame: 2,
                ts_us: 3_000_000,
                score: 5.0,
                duration_frames: 1,
            },
            Event {
                frame: 3,
                ts_us: 5_000_000,
                score: 5.0,
                duration_frames: 1,
            },
        ];
        // frames 1,2,3 are consecutive indices -> one occurrence; fine, no panic
        let s = analyze(&evs, 6_000_000, &[]);
        assert_eq!(s.occurrences.len(), 1);
    }
}
