//! Analysis pictures kept around candidate events, so the reply can show a
//! before / glitch / after contact sheet ([`crate::event_sheet`]) of the
//! worst events without the whole video in RAM.
//!
//! The glitch finder decides its events only when the recording ends, so
//! this keeps its own candidates while the frames go by: every frame's mean
//! absolute luma difference from the frame before it (the step into it)
//! ranks it, and the frames within [`REACH`] of the best few steps stay
//! (nearby steps share one window). A one-frame glitch is two large steps
//! (into it and out of it) next to each other, a phase-split run of up to
//! three frames still fits one window, and the frame before and after the
//! run are in it too. When the finder's event is somewhere this did not keep
//! (its score ranks events differently from a plain luma step, e.g. a dark
//! flicker in a busy scene), the reply says the sheet is missing.
//!
//! Memory: at most [`BUDGET`] bytes of kept frames (the number of windows
//! is chosen so that many windows of the longest span fit; at least
//! [`MIN_WINDOWS`], which is just under 3 MB at the largest 320x240
//! analysis picture) plus the last [`REACH`] frames.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::event_sheet::Frame;

/// Frames kept on each side of a candidate step.
pub(crate) const REACH: u32 = 4;
/// Bytes of kept frames aimed at.
pub(crate) const BUDGET: usize = 3 << 20;
/// Fewest and most candidate windows, whatever the picture size (at least
/// the number of contact sheets a reply carries).
pub(crate) const MIN_WINDOWS: usize = super::SHEET_EVENTS;
pub(crate) const MAX_WINDOWS: usize = 8;
/// Longest window, in frames less one, that merging may grow: the steps
/// into and out of a run of a few frames share one window.
pub(crate) const MAX_SPAN: u32 = 2 * REACH + 4;

#[derive(Debug, Clone, Copy)]
struct Window {
    lo: u32,
    hi: u32,
    prio: f32,
}

impl Window {
    fn covers(&self, seq: u32) -> bool {
        (self.lo..=self.hi).contains(&seq)
    }
}

/// The analysis pictures around the best candidate steps of a recording.
pub(crate) struct FrameKeep {
    max_windows: usize,
    recent: VecDeque<(u32, Arc<Frame>)>,
    windows: Vec<Window>,
    kept: BTreeMap<u32, Arc<Frame>>,
    first: Option<u32>,
    last: Option<u32>,
}

impl Default for FrameKeep {
    fn default() -> Self {
        Self::new()
    }
}

fn luma(f: &Frame) -> (&[u8], u32, u32) {
    match f {
        Frame::Luma { data, w, h } | Frame::Nv { data, w, h, .. } => {
            let n = (*w as usize * *h as usize).min(data.len());
            (&data[..n], *w, *h)
        }
    }
}

/// Mean absolute difference of two pictures of one size (8-bit levels).
fn step(a: &Frame, b: &Frame) -> Option<f32> {
    let ((a, aw, ah), (b, bw, bh)) = (luma(a), luma(b));
    if (aw, ah) != (bw, bh) || a.is_empty() || a.len() != b.len() {
        return None;
    }
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    Some(sum as f32 / a.len() as f32)
}

impl FrameKeep {
    pub(crate) fn new() -> Self {
        FrameKeep {
            max_windows: MIN_WINDOWS,
            recent: VecDeque::with_capacity(REACH as usize + 1),
            windows: Vec::new(),
            kept: BTreeMap::new(),
            first: None,
            last: None,
        }
    }

    /// Takes the next analysis picture (frame number `seq`, increasing).
    pub(crate) fn push(&mut self, seq: u32, frame: Frame) {
        let frame = Arc::new(frame);
        if self.first.is_none() {
            let (px, _, _) = luma(&frame);
            let per_window = px.len().max(1) * (MAX_SPAN as usize + 1);
            self.max_windows = (BUDGET / per_window).clamp(MIN_WINDOWS, MAX_WINDOWS);
            self.first = Some(seq);
        }
        self.last = Some(seq);
        let prio = self
            .recent
            .back()
            .and_then(|(_, prev)| step(prev, &frame))
            .unwrap_or(0.0);
        self.recent.push_back((seq, frame.clone()));
        while self.recent.len() > REACH as usize + 1 {
            self.recent.pop_front();
        }
        if prio > 0.0 {
            self.candidate(seq, prio);
        }
        if self.windows.iter().any(|w| w.covers(seq)) {
            self.kept.insert(seq, frame);
        }
    }

    /// A step into `seq` scored `prio`: keep its window if it is among the
    /// best.
    fn candidate(&mut self, seq: u32, prio: f32) {
        let lo = seq.saturating_sub(REACH);
        let hi = seq.saturating_add(REACH);
        let near = self.windows.iter().position(|w| {
            lo <= w.hi.saturating_add(1)
                && w.lo <= hi.saturating_add(1)
                && hi.max(w.hi) - lo.min(w.lo) < MAX_SPAN
        });
        let w = match near {
            Some(i) => {
                let w = &mut self.windows[i];
                w.lo = w.lo.min(lo);
                w.hi = w.hi.max(hi);
                w.prio = w.prio.max(prio);
                *w
            }
            None => {
                if self.windows.len() >= self.max_windows {
                    let (i, worst) = self
                        .windows
                        .iter()
                        .enumerate()
                        .min_by(|a, b| a.1.prio.total_cmp(&b.1.prio))
                        .map(|(i, w)| (i, w.prio))
                        .expect("windows");
                    if worst >= prio {
                        return;
                    }
                    self.windows.swap_remove(i);
                    let windows = &self.windows;
                    self.kept
                        .retain(|s, _| windows.iter().any(|w| w.covers(*s)));
                }
                let w = Window { lo, hi, prio };
                self.windows.push(w);
                w
            }
        };
        for (s, f) in &self.recent {
            if w.covers(*s) {
                self.kept.entry(*s).or_insert_with(|| f.clone());
            }
        }
    }

    /// Frame `seq`, when it was kept.
    pub(crate) fn get(&self, seq: u32) -> Option<&Frame> {
        self.kept.get(&seq).map(|f| &**f)
    }

    /// First and last frame number seen.
    pub(crate) fn span(&self) -> Option<(u32, u32)> {
        Some((self.first?, self.last?))
    }

    /// Frames kept and their bytes.
    pub(crate) fn kept(&self) -> (usize, usize) {
        let bytes = self.kept.values().map(|f| luma(f).0.len()).sum();
        (self.kept.len(), bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(v: u8) -> Frame {
        Frame::Luma {
            data: vec![v; 320 * 240],
            w: 320,
            h: 240,
        }
    }

    /// A slowly changing scene (20..32) with one-frame glitches at `at`,
    /// each stronger than the one before (60 + 15 per index).
    fn feed(n: u32, at: &[u32]) -> FrameKeep {
        let mut k = FrameKeep::new();
        for s in 0..n {
            let v = match at.iter().position(|&g| g == s) {
                Some(i) => 60 + 15 * i as u8,
                None => (s % 7) as u8 * 2 + 20,
            };
            k.push(s, pic(v));
        }
        k
    }

    #[test]
    fn keeps_the_window_around_a_glitch() {
        let k = feed(100, &[50]);
        for s in 50 - REACH..=50 + REACH + 1 {
            assert!(k.get(s).is_some(), "frame {s} not kept");
        }
        assert_eq!(k.span(), Some((0, 99)));
    }

    #[test]
    fn keeps_the_best_windows_within_the_budget() {
        let glitches: Vec<u32> = (0..12).map(|i| 30 + i * 40).collect();
        let k = feed(600, &glitches);
        let (frames, bytes) = k.kept();
        assert!(bytes <= BUDGET, "{bytes}");
        assert!(frames <= MIN_WINDOWS * (MAX_SPAN as usize + 1), "{frames}");
        // The strongest glitches (the last ones) are kept, the weakest not.
        for &g in &glitches[12 - MIN_WINDOWS..] {
            assert!(k.get(g - 1).is_some() && k.get(g + 1).is_some(), "{g}");
        }
        assert!(k.get(glitches[0]).is_none());
    }

    #[test]
    fn a_three_frame_run_fits_one_window() {
        let mut k = FrameKeep::new();
        for s in 0..60 {
            let v = if (20..23).contains(&s) { 0 } else { 120 };
            k.push(s, pic(v));
        }
        for s in 19..=23 {
            assert!(k.get(s).is_some(), "frame {s}");
        }
    }

    fn lum(w: u32, h: u32, data: Vec<u8>) -> Frame {
        Frame::Luma { data, w, h }
    }

    #[test]
    fn step_is_the_mean_absolute_difference_of_same_size_pictures() {
        let a = lum(2, 2, vec![0, 10, 20, 30]);
        let b = lum(2, 2, vec![4, 6, 20, 40]);
        // |0-4| + |10-6| + 0 + |30-40| = 18 over 4 pixels.
        assert_eq!(step(&a, &b), Some(4.5));
        assert_eq!(step(&b, &a), Some(4.5));
        assert_eq!(step(&a, &a), Some(0.0));
    }

    #[test]
    fn step_refuses_pictures_that_do_not_compare() {
        let a = lum(4, 1, vec![1; 4]);
        // Same pixel count, other shape.
        assert_eq!(step(&a, &lum(2, 2, vec![9; 4])), None);
        // Same size, but one picture's data is short of w * h.
        assert_eq!(step(&a, &lum(4, 1, vec![9; 3])), None);
        assert_eq!(step(&lum(4, 1, vec![9; 3]), &a), None);
        // Different size.
        assert_eq!(step(&a, &lum(2, 1, vec![9; 2])), None);
        // Nothing to compare.
        assert_eq!(step(&lum(0, 0, vec![]), &lum(0, 0, vec![])), None);
        assert_eq!(step(&lum(4, 1, vec![]), &lum(4, 1, vec![])), None);
    }

    #[test]
    fn a_still_scene_keeps_nothing() {
        let mut k = FrameKeep::new();
        for s in 0..30 {
            k.push(s, pic(77));
        }
        assert_eq!(k.kept(), (0, 0));
        assert_eq!(k.span(), Some((0, 29)));
    }

    /// 65000 pixels: the budget fits three windows of 13 frames (3 MiB /
    /// 845000), where a smaller per-window estimate would allow four.
    #[test]
    fn the_window_count_follows_the_picture_size() {
        let (w, h) = (260u32, 250u32);
        let mut k = FrameKeep::new();
        for s in 0..400u32 {
            // A glitch every 60 frames, each stronger than the last.
            let v = if s % 60 == 30 {
                60 + (s / 60) as u8 * 15
            } else {
                20
            };
            k.push(s, lum(w, h, vec![v; (w * h) as usize]));
        }
        // Three windows are kept: the three strongest glitches (the last).
        for g in [270u32, 330, 390] {
            assert!(k.get(g).is_some(), "{g}");
        }
        for g in [30u32, 90, 150, 210] {
            assert!(k.get(g).is_none(), "{g}");
        }
    }

    #[test]
    fn step_reads_only_w_times_h_pixels() {
        // Six pixels against six of a longer buffer: the extra is ignored.
        let a = lum(3, 2, vec![0; 9]);
        let b = lum(3, 2, vec![6; 6]);
        assert_eq!(step(&a, &b), Some(6.0));
        // A buffer short of w * h by one does not compare with a full one.
        assert_eq!(step(&lum(3, 2, vec![0; 6]), &lum(3, 2, vec![6; 5])), None);
    }

    #[test]
    fn kept_counts_frames_and_their_pixels() {
        let k = feed(100, &[50]);
        let n = (0..100).filter(|s| k.get(*s).is_some()).count();
        assert!(n >= 9, "{n}");
        assert_eq!(k.kept(), (n, n * 320 * 240));
        assert_eq!(FrameKeep::new().kept(), (0, 0));
    }

    /// Two steps `MAX_SPAN` apart in their windows stay two windows, so
    /// the weaker one can be dropped alone for a stronger event later.
    #[test]
    fn windows_that_would_grow_past_the_span_stay_apart() {
        let (w, h) = (260u32, 250u32);
        let mut k = FrameKeep::new();
        for s in 0..260u32 {
            let v = match s {
                0..=29 => 20,
                30..=33 => 30,
                34..=99 => 50,
                100..=199 => 90,
                _ => 20,
            };
            k.push(s, lum(w, h, vec![v; (w * h) as usize]));
        }
        // The steps at 30 (10), 34 (20), 100 (40) and 200 (70): the
        // fourth window evicts the weakest, the one around 30.
        assert!(k.get(27).is_none());
        assert!(k.get(31).is_some() && k.get(36).is_some());
        assert!(k.get(98).is_some() && k.get(201).is_some());
    }
}
