// SPDX-License-Identifier: MIT
//! Glitch finder: frame-to-frame analysis of the screen region during a
//! recording, so an agent learns where a one-frame corruption, a flicker or a
//! tear happened without watching the video.
//!
//! The recorder hands over, for every camera frame, an 8-bit luma image of the
//! region around the detected screen (at most about 320x240, the same region
//! for the whole recording). [`Finder::push`] analyses each frame as it comes,
//! keeping only a six-frame window and the stills of the current top
//! [`Config::max_events`] candidates; [`Finder::finish`] returns a [`Report`].
//!
//! # Method
//!
//! * Every frame is block-averaged to a grid of at most 160x120 (a mild blur
//!   that also bounds the cost), and its row means and contrast (p95 - p5 of
//!   the grid, at least 24 levels) are kept.
//! * Two frames are compared row by row after equalising each row's mean
//!   brightness (gains clamped to 0.5..2). A drifting rolling-shutter band, a
//!   backlight flicker or an exposure ramp multiplies whole rows and so
//!   cancels out; content changes do not. The mean absolute difference is
//!   expressed in **percent of the screen's contrast** (100 = an inverted
//!   screen), for the whole region, per grid row and per tile (about 10x8
//!   tiles).
//! * Per frame three pairs are scored: with the previous frame (`d1`), with
//!   the one before (`d2`) and with the one three back (`d3`).
//! * **Transient** (one- or two-frame corruption): per tile
//!   `min(d_prev, d_next) - d_skip`, where `d_skip` compares the frames just
//!   before and after the glitch. The score is the mean of the worst tile and
//!   the average positive tile value, so a small corrupted block and a fully
//!   corrupted frame both stand out, the latter more.
//! * **Tear**: a transient whose affected rows form one horizontal band that a
//!   horizontal or vertical shift of the previous or next frame explains.
//! * **Flicker**: the region's mean brightness steps up (or down) for one to
//!   four frames and comes back, while the row-equalised content
//!   changes no more than it did just before. The first and last frame of
//!   the run may be only partly exposed to the event (a 50 ms event seen at
//!   56 fps covers up to four camera frames: part, full, full, part); the
//!   event is still reported once, at its first affected frame. Its score and its `d_prev`,
//!   `d_next`, `d_skip` (brightness steps into, out of, and before vs after
//!   the flicker) are in percent of the region's mean brightness, so a 25 %
//!   backlight dip scores about 25 on a dark or a bright screen alike.
//! * **Jump**: an abrupt change that lasts, such as a screen switch or a
//!   blanking: `d(t-1, t+1) - max(d(t-3, t-1), d(t+1, t+3))`, whole region.
//! * Normal animation (scrolling, a moving chart, new data every frame) gives
//!   `d_prev ~ d_next ~ d_skip`, so all four scores stay near zero; its level
//!   shows up in the [`Baseline`] of `d1` instead.
//! * **Banding** (rolling shutter against the LCD refresh or backlight PWM):
//!   the log ratio of consecutive row-mean profiles is searched for one
//!   periodic component (period 4 grid rows .. a quarter of the height); if
//!   most frames show the same period with a steady phase advance, it is
//!   reported as [`Banding`] (period, drift, strength), never as events.
//!   Static banding (no drift) is invisible to the frame differences and not
//!   reported.
//!
//! # Classification
//!
//! [`Event::kind`] says how an event was found; [`Event::classification`]
//! says what it looks like. It is computed in [`Finder::finish`] from the
//! event's three stills (before, event, after), so only the reported events
//! pay for it (about 0.8 ms each on the i7 below, an estimated 25-50 ms on
//! the C906), nothing per frame. On the block-averaged grid it measures:
//!
//! * a difference map: per pixel `min(|x-b|, |x-a|) - |b-a|` (the part of
//!   the event frame `x` that differs from both neighbours more than they
//!   differ from each other; `|x-b|` for a lasting change), giving per-tile
//!   and per-row profiles, the affected tiles and their bounding box;
//! * the mean luma change against the frame before, the fraction of tiles
//!   that changed by about the same factor, and how well `x` is `b` scaled
//!   by one factor (content kept);
//! * the event frame's contrast against its neighbours';
//! * per neighbour the best (dx, dy) shift over the rows where it differs,
//!   and per-row costs for each neighbour unshifted and shifted, so a split
//!   row with one source above and another below can be found;
//! * the dominant period of the row-mean ratio (as the banding detector).
//!
//! Each category gets a score 0..1 ([`ClassScores`], all reported); the
//! first of black/blank, dip/rise, tear, shift, band, local that reaches 0.5
//! is the shape ([`Classification::looks_like`]), otherwise `other`. Then,
//! with the whole recording known: a weak dip/rise/band/other (score below
//! [`GLITCH_THRESHOLD`]) whose row pattern has the period of the detected
//! steady banding and whose mean brightness barely moved (the row pattern
//! must explain the whole change, a uniform step included) becomes
//! [`Class::Banding`]; an event at or above the threshold never does. A weak
//! event (score below [`GLITCH_THRESHOLD`]) that is steady motion
//! (the event frame is the frame before moved one way and the frame after
//! moved on the same way) or within 1.5x the baseline p95 becomes
//! [`Class::Animation`]: both are baseline, not glitches
//! ([`Class::is_glitch`]). Each classification carries the affected area
//! (fraction of the region, at tile granularity except for band and tear)
//! with a bounding box in region pixels, and a one-line description such as
//! "whole-screen brightness dip of -18% lasting 1 frame".
//!
//! Events below [`MIN_EVENT_SCORE`] are not kept; events at or above
//! [`GLITCH_THRESHOLD`] are almost certainly not animation, noise or banding
//! (the synthetic animation and banding sequences in the tests stay below 1).
//!
//! # Cost
//!
//! Measured with `cargo test --release glitch_bench -- --nocapture` on an
//! Intel i7-1165G7 (x86-64, 2.8 GHz base / 4.7 GHz turbo) for 320x240 luma
//! frames of an animated screen: 0.09-0.10 ms per frame (downsample,
//! contrast, three frame pairs, banding DFT, event bookkeeping; 0.16 ms while
//! the other tests run in parallel). Not measured on a board: the C906 in the
//! SG2002 (1 GHz, in-order, single issue, no vector code from rustc) is
//! estimated at 30-60x slower per frame for this kind of integer loop, i.e.
//! about 3-6 ms per frame: 18-36 % of one core at 60 fps, 9-18 % at 30 fps.
//! An ARM11 (Pi Zero W, 1 GHz) is expected in the same range. A candidate
//! that enters the top list additionally pays the tear shift search (at most
//! 2 x 42 shifted band comparisons, an estimated few ms on the C906) and three
//! still copies; that happens a handful of times per recording, not per frame.
//!
//! # Memory
//!
//! Six frames (grid + raw region: about 95 KB each at 320x240), the stills of
//! at most `max_events` events (3 raw region images each), a 4000-bin
//! histogram for the baseline and the banding tables (about 60 KB); nothing
//! grows with the length of the recording.

#![cfg_attr(not(test), allow(dead_code))]

use std::collections::VecDeque;
use std::fmt::Write as _;

use image::GrayImage;

/// Events at or above this score are glitches, not animation or noise.
pub const GLITCH_THRESHOLD: f32 = 8.0;
/// Candidates below this score are not kept as events at all.
pub const MIN_EVENT_SCORE: f32 = 2.0;

/// Frames kept for the analysis window: the longest flicker run
/// ([`MAX_FLICKER`] frames) with the frame before and the frame after.
const RING: usize = MAX_FLICKER + 2;
/// Longest flicker run in camera frames: three display frames at 60 Hz
/// (50 ms) seen at 56 fps cover up to four camera frames.
const MAX_FLICKER: usize = 4;
/// Scalar history (d1/d2 totals) kept, in frames.
const HIST: usize = 7;
const GRID_MAX_W: u32 = 160;
const GRID_MAX_H: u32 = 120;
/// Contrast floor in luma levels, so a blank screen's noise is not inflated.
const MIN_CONTRAST: f32 = 24.0;
/// Events closer than this many frames are the same incident.
const NEAR: u64 = 2;
/// Baseline histogram: 0.05 % steps up to 200 %.
const BASE_STEP: f32 = 0.05;
const BASE_BINS: usize = 4000;
/// A phase-split flicker's edge frame must deviate at least this fraction of
/// the run's peak (in the peak's direction) to count as part of the event.
const SPLIT_EDGE: f32 = 0.15;

#[derive(Debug, Clone)]
pub struct Config {
    /// Events kept in the report (worst first). Default 5.
    pub max_events: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config { max_events: 5 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Differs from both neighbours while the neighbours agree: one- or
    /// two-frame corruption.
    Transient,
    /// Whole-region (or many-row) brightness step up and back.
    Flicker,
    /// Content shifted or torn along a horizontal line.
    Tear,
    /// Abrupt lasting change: screen switch or blanking.
    Jump,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Transient => "transient",
            Kind::Flicker => "flicker",
            Kind::Tear => "tear",
            Kind::Jump => "jump",
        }
    }
}

/// Frame-to-frame difference (`d1`, percent of contrast) over the recording.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Baseline {
    pub median: f32,
    pub p95: f32,
    pub max: f32,
}

/// Rolling-shutter / refresh aliasing: a horizontal band pattern drifting
/// steadily from frame to frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Banding {
    /// Band period in rows of the region image.
    pub period_rows: f32,
    /// Rows the pattern moves per frame (positive: downwards), modulo the
    /// period (aliased to -period/2 .. period/2).
    pub drift_rows_per_frame: f32,
    /// Amplitude of the band as a fraction of the brightness (0.1 = +-10 %).
    pub strength: f32,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub seq: u32,
    pub pts_us: u64,
    /// Seconds since the first frame.
    pub t_s: f32,
    pub kind: Kind,
    /// Ranking score, percent of contrast.
    pub score: f32,
    /// Difference to the frame before (percent of contrast; for Flicker the
    /// brightness step in percent of the mean brightness).
    pub d_prev: f32,
    /// Difference to the frame after the glitch.
    pub d_next: f32,
    /// Frame before vs frame after the glitch.
    pub d_skip: f32,
    /// Mean luma of the glitch frame minus the frame before (levels).
    pub brightness_delta: f32,
    /// Fraction of the region's rows affected.
    pub rows_affected: f32,
    /// Region images: before, glitch, after.
    pub stills: [GrayImage; 3],
    /// What the event looks like (dip, black frame, band, tear, ...).
    pub classification: Classification,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub frames: u32,
    /// Gaps in the sequence numbers.
    pub dropped: u32,
    pub measured_fps: f32,
    pub baseline: Baseline,
    /// Worst first, at most `max_events`.
    pub events: Vec<Event>,
    pub banding: Option<Banding>,
}

impl Report {
    /// Compact multi-line text for an MCP reply.
    pub fn summary(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "frames {} (dropped {}), {:.1} fps measured",
            self.frames, self.dropped, self.measured_fps
        );
        let _ = writeln!(
            s,
            "baseline frame-to-frame difference (% of screen contrast): median {:.1}, p95 {:.1}, max {:.1}",
            self.baseline.median, self.baseline.p95, self.baseline.max
        );
        if let Some(b) = &self.banding {
            let _ = writeln!(
                s,
                "banding: period {:.1} rows, drift {:+.1} rows/frame, strength {:.0}% (rolling shutter vs LCD refresh/PWM; not a glitch, excluded from the scores)",
                b.period_rows,
                b.drift_rows_per_frame,
                b.strength * 100.0
            );
        }
        if self.events.is_empty() {
            let _ = writeln!(
                s,
                "events: none (no frame stood out from its neighbours by {MIN_EVENT_SCORE} or more)"
            );
        } else {
            let _ = writeln!(
                s,
                "events (score >= {GLITCH_THRESHOLD} = glitch; below = weak, likely animation or noise):"
            );
            for (i, e) in self.events.iter().enumerate() {
                let _ = writeln!(
                    s,
                    "{}. frame {} t={:.3}s {} score {:.1} d_prev {:.1} d_next {:.1} d_skip {:.1} brightness {:+.1} rows {:.0}%{}",
                    i + 1,
                    e.seq,
                    e.t_s,
                    e.kind.as_str(),
                    e.score,
                    e.d_prev,
                    e.d_next,
                    e.d_skip,
                    e.brightness_delta,
                    e.rows_affected * 100.0,
                    if e.score >= GLITCH_THRESHOLD {
                        ""
                    } else {
                        " (weak)"
                    }
                );
                let c = &e.classification;
                let sc = &c.scores;
                let _ = writeln!(
                    s,
                    "   looks like: {}: {} [area {:.0}% bbox {},{} {}x{}; scores brightness {:.2} blank {:.2} band {:.2} tear {:.2} shift {:.2} local {:.2} banding {:.2} animation {:.2}]",
                    c.class.as_str(),
                    c.description,
                    c.area * 100.0,
                    c.bbox.x,
                    c.bbox.y,
                    c.bbox.w,
                    c.bbox.h,
                    sc.brightness,
                    sc.blank,
                    sc.band,
                    sc.tear,
                    sc.shift,
                    sc.local,
                    sc.banding,
                    sc.animation
                );
            }
        }
        let _ = writeln!(
            s,
            "hint: a glitch differs from both neighbours (d_prev, d_next high) while they agree (d_skip low); \
animation changes steadily (d_prev ~ d_next ~ d_skip, near the baseline). Flicker scores are brightness steps in % of the mean brightness. \
Banding drifts steadily every frame and is factored out; a real glitch shows in one or two frames only."
        );
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Geom {
    w: u32,
    h: u32,
    bw: u32,
    bh: u32,
    gw: usize,
    gh: usize,
    tw: usize,
    th: usize,
    tcols: usize,
    trows: usize,
}

impl Geom {
    fn new(w: u32, h: u32) -> Geom {
        let bw = w.div_ceil(GRID_MAX_W).max(1);
        let bh = h.div_ceil(GRID_MAX_H).max(1);
        let gw = (w / bw) as usize;
        let gh = (h / bh) as usize;
        let tw = gw.div_ceil(10).max(4);
        let th = gh.div_ceil(8).max(4);
        Geom {
            w,
            h,
            bw,
            bh,
            gw,
            gh,
            tw,
            th,
            tcols: gw.div_ceil(tw),
            trows: gh.div_ceil(th),
        }
    }

    fn tiles(&self) -> usize {
        self.tcols * self.trows
    }

    fn tile_pixels(&self, i: usize) -> usize {
        let (ty, tx) = (i / self.tcols, i % self.tcols);
        self.th.min(self.gh - ty * self.th) * self.tw.min(self.gw - tx * self.tw)
    }
}

#[derive(Default)]
struct Frame {
    idx: u64,
    seq: u32,
    pts_us: u64,
    grid: Vec<u8>,
    rows: Vec<f32>,
    mean: f32,
    contrast: f32,
    raw: Vec<u8>,
}

impl Frame {
    fn fill(&mut self, g: &Geom, luma: &[u8], acc: &mut Vec<u32>) {
        let (w, bw, bh) = (g.w as usize, g.bw as usize, g.bh as usize);
        self.raw.clear();
        self.raw.extend_from_slice(&luma[..w * g.h as usize]);
        self.grid.resize(g.gw * g.gh, 0);
        self.rows.resize(g.gh, 0.0);
        let n = (bw * bh) as u32;
        let mut hist = [0u32; 256];
        for gy in 0..g.gh {
            acc.clear();
            acc.resize(g.gw, 0);
            for dy in 0..bh {
                let src = &luma[(gy * bh + dy) * w..][..g.gw * bw];
                match bw {
                    1 => acc.iter_mut().zip(src).for_each(|(a, &p)| *a += p as u32),
                    2 => acc
                        .iter_mut()
                        .zip(src.as_chunks::<2>().0)
                        .for_each(|(a, c)| *a += c[0] as u32 + c[1] as u32),
                    _ => acc
                        .iter_mut()
                        .zip(src.chunks_exact(bw))
                        .for_each(|(a, c)| *a += c.iter().map(|&p| p as u32).sum::<u32>()),
                }
            }
            let out = &mut self.grid[gy * g.gw..][..g.gw];
            let mut sum = 0u32;
            for (o, &a) in out.iter_mut().zip(acc.iter()) {
                let v = (a + n / 2) / n;
                *o = v as u8;
                sum += v;
                hist[v as usize] += 1;
            }
            self.rows[gy] = sum as f32 / g.gw as f32;
        }
        self.mean = self.rows.iter().sum::<f32>() / g.gh as f32;
        let total = (g.gw * g.gh) as u32;
        let pct = |p: u32| {
            let target = (total * p).div_ceil(100).max(1);
            let mut c = 0;
            for (v, &k) in hist.iter().enumerate() {
                c += k;
                if c >= target {
                    return v as f32;
                }
            }
            255.0
        };
        self.contrast = pct(95) - pct(5);
    }
}

/// Differences of two frames in percent of contrast.
#[derive(Default)]
struct Pair {
    total: f32,
    rows: Vec<f32>,
    tiles: Vec<f32>,
}

/// Row gain in Q8 that brings a row of mean `p` to the pair mean `m`.
fn gain(m: f32, p: f32) -> u32 {
    let g = if p < 1.0 {
        2.0
    } else {
        (m / p).clamp(0.5, 2.0)
    };
    (g * 256.0 + 0.5) as u32
}

fn pair_diff(g: &Geom, a: &Frame, b: &Frame, out: &mut Pair, acc: &mut Vec<u64>) {
    let c = a.contrast.max(b.contrast).max(MIN_CONTRAST);
    let scale = 100.0 / (256.0 * c);
    out.rows.resize(g.gh, 0.0);
    out.tiles.resize(g.tiles(), 0.0);
    acc.clear();
    acc.resize(g.tiles(), 0);
    let mut total = 0u64;
    for r in 0..g.gh {
        let (pa, pb) = (a.rows[r], b.rows[r]);
        let m = 0.5 * (pa + pb);
        let (ga, gb) = (gain(m, pa), gain(m, pb));
        let ra = &a.grid[r * g.gw..][..g.gw];
        let rb = &b.grid[r * g.gw..][..g.gw];
        let trow = (r / g.th) * g.tcols;
        let mut rsum = 0u32;
        for (tx, (ca, cb)) in ra.chunks(g.tw).zip(rb.chunks(g.tw)).enumerate() {
            let mut s = 0u32;
            for (&x, &y) in ca.iter().zip(cb) {
                s += (x as u32 * ga).abs_diff(y as u32 * gb);
            }
            acc[trow + tx] += s as u64;
            rsum += s;
        }
        out.rows[r] = rsum as f32 * scale / g.gw as f32;
        total += rsum as u64;
    }
    for (i, (t, &s)) in out.tiles.iter_mut().zip(acc.iter()).enumerate() {
        *t = s as f32 * scale / g.tile_pixels(i) as f32;
    }
    out.total = total as f32 * scale / (g.gw * g.gh) as f32;
}

/// Transient score of a glitch between `dp` (before -> glitch), `dn`
/// (glitch -> after) and `ds` (before -> after).
fn transient_score(dp: &Pair, dn: &Pair, ds: &Pair) -> f32 {
    let mut worst = 0f32;
    let mut pos = 0f32;
    for ((&p, &n), &s) in dp.tiles.iter().zip(&dn.tiles).zip(&ds.tiles) {
        let t = p.min(n) - s;
        worst = worst.max(t);
        pos += t.max(0.0);
    }
    0.5 * (worst + pos / dp.tiles.len().max(1) as f32)
}

/// Per-row transient values and the band of affected rows.
fn affected_rows(dp: &Pair, dn: &Pair, ds: &Pair) -> (f32, Option<(usize, usize)>) {
    let t: Vec<f32> = (0..dp.rows.len())
        .map(|r| dp.rows[r].min(dn.rows[r]) - ds.rows[r])
        .collect();
    rows_over(&t)
}

/// Fraction of rows clearly above zero, and their band if it is contiguous.
fn rows_over(t: &[f32]) -> (f32, Option<(usize, usize)>) {
    let mx = t.iter().copied().fold(0f32, f32::max);
    if mx <= 1.0 || t.is_empty() {
        return (0.0, None);
    }
    let thr = (0.25 * mx).max(1.0);
    let hit: Vec<usize> = (0..t.len()).filter(|&r| t[r] > thr).collect();
    let frac = hit.len() as f32 / t.len() as f32;
    let (a, b) = (hit[0], hit[hit.len() - 1]);
    let band = (b - a + 1 >= 3 && hit.len() as f32 >= 0.7 * (b - a + 1) as f32).then_some((a, b));
    (frac, band)
}

/// Mean |cur(x, r) - ref(x + dx, r + dy)| over rows `r0..=r1`, or MAX if the
/// overlap is less than half the band.
fn shifted_cost(
    g: &Geom,
    cur: &[u8],
    rf: &[u8],
    r0: usize,
    r1: usize,
    dx: isize,
    dy: isize,
) -> f32 {
    let (gw, gh) = (g.gw as isize, g.gh as isize);
    let (x0, x1) = (0.max(-dx), gw.min(gw - dx));
    if x1 <= x0 {
        return f32::MAX;
    }
    let mut sum = 0u64;
    let mut n = 0u64;
    for r in r0..=r1 {
        let rr = r as isize + dy;
        if rr < 0 || rr >= gh {
            continue;
        }
        let c = &cur[r * g.gw + x0 as usize..r * g.gw + x1 as usize];
        let start = rr * gw + x0 + dx;
        let f = &rf[start as usize..(start + x1 - x0) as usize];
        sum += c
            .iter()
            .zip(f)
            .map(|(&a, &b)| a.abs_diff(b) as u64)
            .sum::<u64>();
        n += (x1 - x0) as u64;
    }
    if n * 2 < ((r1 - r0 + 1) * g.gw) as u64 {
        return f32::MAX;
    }
    sum as f32 / n as f32
}

/// Whether a small shift of `prev` or `next` explains the band of `cur`.
fn shift_explains(g: &Geom, cur: &Frame, refs: [&Frame; 2], band: (usize, usize)) -> bool {
    let (r0, r1) = band;
    let sx = (g.gw / 8).clamp(2, 16) as isize;
    let sy = 4isize;
    for rf in refs {
        let base = shifted_cost(g, &cur.grid, &rf.grid, r0, r1, 0, 0);
        if base < 4.0 {
            continue;
        }
        let mut best = f32::MAX;
        for dx in (-sx..=sx).filter(|&d| d != 0) {
            best = best.min(shifted_cost(g, &cur.grid, &rf.grid, r0, r1, dx, 0));
        }
        for dy in (-sy..=sy).filter(|&d| d != 0) {
            best = best.min(shifted_cost(g, &cur.grid, &rf.grid, r0, r1, 0, dy));
        }
        if best < 0.4 * base {
            return true;
        }
    }
    false
}

#[derive(Default, Clone, Copy)]
struct BandBin {
    count: u32,
    ph_re: f32,
    ph_im: f32,
    amp: f32,
}

/// Banding detector on row-mean profiles.
#[derive(Default)]
struct Band {
    gh: usize,
    freqs: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    l: Vec<f32>,
    prev_l: Vec<f32>,
    has_prev: bool,
    bins: Vec<BandBin>,
    analysed: u32,
}

impl Band {
    fn new(gh: usize) -> Band {
        let mut freqs = Vec::new();
        let mut f = 2.0f32;
        while gh >= 16 && f <= gh as f32 / 4.0 {
            freqs.push(f);
            f += 0.5;
        }
        let mut cos = Vec::with_capacity(freqs.len() * gh);
        let mut sin = Vec::with_capacity(freqs.len() * gh);
        for &f in &freqs {
            for r in 0..gh {
                let a = std::f32::consts::TAU * f * r as f32 / gh as f32;
                cos.push(a.cos());
                sin.push(a.sin());
            }
        }
        Band {
            gh,
            bins: vec![BandBin::default(); freqs.len()],
            freqs,
            cos,
            sin,
            ..Default::default()
        }
    }

    fn dft(&self, l: &[f32], k: usize) -> (f32, f32) {
        let c = &self.cos[k * self.gh..][..self.gh];
        let s = &self.sin[k * self.gh..][..self.gh];
        let (mut re, mut im) = (0f32, 0f32);
        for ((&v, &c), &s) in l.iter().zip(c).zip(s) {
            re += v * c;
            im -= v * s;
        }
        let n = 2.0 / self.gh as f32;
        (re * n, im * n)
    }

    fn update(&mut self, prev: &[f32], cur: &[f32]) {
        if self.freqs.is_empty() {
            return;
        }
        std::mem::swap(&mut self.l, &mut self.prev_l);
        self.l.clear();
        self.l.extend(
            prev.iter()
                .zip(cur)
                .map(|(&p, &c)| ((c + 1.0) / (p + 1.0)).ln()),
        );
        let mean = self.l.iter().sum::<f32>() / self.gh as f32;
        self.l.iter_mut().for_each(|v| *v -= mean);
        let had_prev = std::mem::replace(&mut self.has_prev, true);
        if !had_prev {
            return;
        }
        self.analysed += 1;
        let (mut best, mut best_k, mut sum) = (0f32, 0usize, 0f32);
        for k in 0..self.freqs.len() {
            let (re, im) = self.dft(&self.l, k);
            let m2 = re * re + im * im;
            sum += m2;
            if m2 > best {
                best = m2;
                best_k = k;
            }
        }
        let mean2 = sum / self.freqs.len() as f32;
        if best < 6.0 * mean2 || best.sqrt() < 0.004 {
            return;
        }
        let (ar, ai) = self.dft(&self.l, best_k);
        let (pr, pi) = self.dft(&self.prev_l, best_k);
        let (re, im) = (ar * pr + ai * pi, ai * pr - ar * pi);
        let norm = (re * re + im * im).sqrt();
        let bin = &mut self.bins[best_k];
        bin.count += 1;
        bin.amp += best.sqrt();
        if norm > 0.0 {
            bin.ph_re += re / norm;
            bin.ph_im += im / norm;
        }
    }

    fn result(&self, bh: u32) -> Option<Banding> {
        if self.analysed < 8 || self.bins.is_empty() {
            return None;
        }
        let window = |k: usize| k.saturating_sub(1)..(k + 2).min(self.bins.len());
        let count = |k: usize| self.bins[window(k)].iter().map(|b| b.count).sum::<u32>();
        let k = (0..self.bins.len()).max_by_key(|&k| count(k))?;
        let n = count(k);
        if (n as f32) < 0.5 * self.analysed as f32 {
            return None;
        }
        let (mut f, mut re, mut im, mut amp) = (0f32, 0f32, 0f32, 0f32);
        for i in window(k) {
            let b = &self.bins[i];
            f += self.freqs[i] * b.count as f32;
            re += b.ph_re;
            im += b.ph_im;
            amp += b.amp;
        }
        if (re * re + im * im).sqrt() < 0.6 * n as f32 {
            return None;
        }
        let f = f / n as f32;
        let period = (self.gh as u32 * bh) as f32 / f;
        let dphi = im.atan2(re);
        Some(Banding {
            period_rows: period,
            drift_rows_per_frame: -dphi / std::f32::consts::TAU * period,
            strength: (amp / n as f32) / (2.0 * (dphi.abs() / 2.0).sin().max(0.1)),
        })
    }
}

/// Best flicker run so far: score, age of its first and of its last frame,
/// and (d_prev, d_next, d_skip).
type FlickerRun = (f32, usize, usize, (f32, f32, f32));

/// A phase-split flicker run, see [`Finder::phase_split`].
struct Split {
    /// Percent of the mean brightness, like the plateau score.
    score: f32,
    /// Ages of the first and the last frame that carry the event.
    first: usize,
    last: usize,
    /// Steps into and out of the peak and before vs after, in levels.
    into: f32,
    out: f32,
    skip: f32,
    /// Levels to percent of the mean brightness.
    pct: f32,
}

struct Candidate {
    idx: u64,
    event: Event,
}

pub struct Finder {
    cfg: Config,
    geom: Option<Geom>,
    ring: VecDeque<Frame>,
    /// d1 pairs by age: back = (age1 -> age0).
    d1: VecDeque<Pair>,
    /// d2 pairs by age: back = (age2 -> age0).
    d2: VecDeque<Pair>,
    /// Latest d3 pair (age3 -> age0), valid if `d3_ok`.
    d3: Pair,
    d3_ok: bool,
    /// (d1 total, d2 total) by frame, NaN where not available; back = age0.
    hist: VecDeque<(f32, f32)>,
    band: Band,
    acc: Vec<u32>,
    tile_acc: Vec<u64>,
    events: Vec<Candidate>,
    base_hist: Vec<u32>,
    base_max: f32,
    base_n: u32,
    frames: u32,
    dropped: u32,
    first_pts: Option<u64>,
    last_pts: u64,
    last_seq: Option<u32>,
    next_idx: u64,
}

impl Finder {
    pub fn new(cfg: Config) -> Self {
        Finder {
            cfg,
            geom: None,
            ring: VecDeque::with_capacity(RING),
            d1: VecDeque::with_capacity(3),
            d2: VecDeque::with_capacity(3),
            d3: Pair::default(),
            d3_ok: false,
            hist: VecDeque::with_capacity(HIST),
            band: Band::default(),
            acc: Vec::new(),
            tile_acc: Vec::new(),
            events: Vec::new(),
            base_hist: vec![0; BASE_BINS],
            base_max: 0.0,
            base_n: 0,
            frames: 0,
            dropped: 0,
            first_pts: None,
            last_pts: 0,
            last_seq: None,
            next_idx: 0,
        }
    }

    /// Analyse one frame: `luma` is `width x height` 8-bit, row-major,
    /// tightly packed. Frames of another size restart the window.
    pub fn push(&mut self, seq: u32, pts_us: u64, width: u32, height: u32, luma: &[u8]) {
        if width == 0 || height == 0 || luma.len() < width as usize * height as usize {
            return;
        }
        self.frames += 1;
        if let Some(last) = self.last_seq {
            let d = seq.wrapping_sub(last);
            if d > 1 && d < 1 << 31 {
                self.dropped += d - 1;
            }
        }
        self.last_seq = Some(seq);
        self.first_pts.get_or_insert(pts_us);
        self.last_pts = pts_us;

        let g = Geom::new(width, height);
        if self.geom != Some(g) {
            self.geom = Some(g);
            self.ring.clear();
            self.d1.clear();
            self.d2.clear();
            self.d3_ok = false;
            self.hist.clear();
            self.band = Band::new(g.gh);
        }

        let mut f = if self.ring.len() == RING {
            self.ring.pop_front().unwrap_or_default()
        } else {
            Frame::default()
        };
        f.idx = self.next_idx;
        self.next_idx += 1;
        f.seq = seq;
        f.pts_us = pts_us;
        f.fill(&g, luma, &mut self.acc);
        self.ring.push_back(f);

        let n = self.ring.len();
        let mut h = (f32::NAN, f32::NAN);
        if n >= 2 {
            let mut p = recycle(&mut self.d1);
            pair_diff(
                &g,
                &self.ring[n - 2],
                &self.ring[n - 1],
                &mut p,
                &mut self.tile_acc,
            );
            h.0 = p.total;
            self.add_baseline(p.total);
            self.d1.push_back(p);
            self.band
                .update(&self.ring[n - 2].rows, &self.ring[n - 1].rows);
        }
        if n >= 3 {
            let mut p = recycle(&mut self.d2);
            pair_diff(
                &g,
                &self.ring[n - 3],
                &self.ring[n - 1],
                &mut p,
                &mut self.tile_acc,
            );
            h.1 = p.total;
            self.d2.push_back(p);
        }
        self.d3_ok = n >= 4;
        if self.d3_ok {
            pair_diff(
                &g,
                &self.ring[n - 4],
                &self.ring[n - 1],
                &mut self.d3,
                &mut self.tile_acc,
            );
        }
        if self.hist.len() == HIST {
            self.hist.pop_front();
        }
        self.hist.push_back(h);

        if self.cfg.max_events == 0 {
            return;
        }
        self.check_transient1(&g);
        self.check_transient2();
        self.check_jump();
        self.check_flicker();
    }

    /// Frame by age (0 = newest).
    fn age(&self, a: usize) -> &Frame {
        &self.ring[self.ring.len() - 1 - a]
    }

    fn hist_age(&self, a: usize) -> (f32, f32) {
        self.hist
            .len()
            .checked_sub(1 + a)
            .map_or((f32::NAN, f32::NAN), |i| self.hist[i])
    }

    fn add_baseline(&mut self, v: f32) {
        let bin = ((v / BASE_STEP) as usize).min(BASE_BINS - 1);
        self.base_hist[bin] += 1;
        self.base_max = self.base_max.max(v);
        self.base_n += 1;
    }

    /// Whether a candidate at `idx` with `score` would enter the list.
    fn admits(&self, idx: u64, score: f32) -> bool {
        if score < MIN_EVENT_SCORE {
            return false;
        }
        let mut conflict = false;
        for c in &self.events {
            if c.idx.abs_diff(idx) <= NEAR {
                if c.event.score >= score {
                    return false;
                }
                conflict = true;
            }
        }
        conflict
            || self.events.len() < self.cfg.max_events
            || self.events.iter().any(|c| c.event.score < score)
    }

    fn insert(&mut self, idx: u64, event: Event) {
        self.events.retain(|c| c.idx.abs_diff(idx) > NEAR);
        if self.events.len() >= self.cfg.max_events
            && let Some(i) = (0..self.events.len()).min_by(|&a, &b| {
                self.events[a]
                    .event
                    .score
                    .total_cmp(&self.events[b].event.score)
            })
        {
            self.events.swap_remove(i);
        }
        self.events.push(Candidate { idx, event });
    }

    fn stills(&self, ages: [usize; 3]) -> [GrayImage; 3] {
        ages.map(|a| {
            let f = self.age(a);
            let g = self.geom.expect("geometry set before frames");
            GrayImage::from_raw(g.w, g.h, f.raw.clone()).expect("raw frame has the region size")
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn event(
        &self,
        glitch_age: usize,
        kind: Kind,
        score: f32,
        d: (f32, f32, f32),
        rows_affected: f32,
        before_age: usize,
        after_age: usize,
    ) -> Event {
        let f = self.age(glitch_age);
        // Classified in `finish` from the stills, so only the reported
        // events pay for it.
        let classification = Classification {
            frames: match kind {
                Kind::Jump => 0,
                _ => (glitch_age - after_age) as u32,
            },
            ..Classification::default()
        };
        Event {
            seq: f.seq,
            pts_us: f.pts_us,
            t_s: f.pts_us.saturating_sub(self.first_pts.unwrap_or(0)) as f32 / 1e6,
            kind,
            score,
            d_prev: d.0,
            d_next: d.1,
            d_skip: d.2,
            brightness_delta: f.mean - self.age(before_age).mean,
            rows_affected,
            stills: self.stills([before_age, glitch_age, after_age]),
            classification,
        }
    }

    /// One-frame glitch at age 1 (before: age 2, after: age 0).
    fn check_transient1(&mut self, g: &Geom) {
        if self.ring.len() < 3 {
            return;
        }
        let nd = self.d1.len();
        let (dp, dn, ds) = (
            &self.d1[nd - 2],
            &self.d1[nd - 1],
            &self.d2[self.d2.len() - 1],
        );
        let score = transient_score(dp, dn, ds);
        let idx = self.age(1).idx;
        if !self.admits(idx, score) {
            return;
        }
        let (rows, band) = affected_rows(dp, dn, ds);
        let d = (dp.total, dn.total, ds.total);
        let tear =
            band.is_some_and(|b| shift_explains(g, self.age(1), [self.age(2), self.age(0)], b));
        let kind = if tear { Kind::Tear } else { Kind::Transient };
        let ev = self.event(1, kind, score, d, rows, 2, 0);
        self.insert(idx, ev);
    }

    /// Two-frame glitch at ages 2 and 1 (before: age 3, after: age 0).
    fn check_transient2(&mut self) {
        if self.ring.len() < 4 || !self.d3_ok {
            return;
        }
        let nd = self.d1.len();
        let (dp, dn, ds) = (&self.d1[nd - 3], &self.d1[nd - 1], &self.d3);
        let score = transient_score(dp, dn, ds);
        let idx = self.age(2).idx;
        if !self.admits(idx, score) {
            return;
        }
        let (rows, _) = affected_rows(dp, dn, ds);
        let d = (dp.total, dn.total, ds.total);
        let ev = self.event(2, Kind::Transient, score, d, rows, 3, 0);
        self.insert(idx, ev);
    }

    /// Lasting change between ages 4 and 2, judged against the two-frame
    /// differences before (age 6 -> 4) and after (age 2 -> 0).
    fn check_jump(&mut self) {
        if self.ring.len() < 5 || self.hist.len() < HIST {
            return;
        }
        let (mid, before, after) = (self.hist_age(2).1, self.hist_age(4).1, self.hist_age(0).1);
        let score = mid - before.max(after);
        if score.is_nan() {
            return;
        }
        let (into3, into2) = (self.hist_age(3).0, self.hist_age(2).0);
        let glitch = if into3 >= into2 { 3 } else { 2 };
        let idx = self.age(glitch).idx;
        if !self.admits(idx, score) {
            return;
        }
        let d = (self.hist_age(glitch).0, self.hist_age(glitch - 1).0, mid);
        let (rows, _) = rows_over(&self.d2[0].rows);
        let ev = self.event(glitch, Kind::Jump, score, d, rows, glitch + 1, 0);
        self.insert(idx, ev);
    }

    /// Brightness up (or down) for 1..=[`MAX_FLICKER`] frames ending at age 1,
    /// back at age 0.
    fn check_flicker(&mut self) {
        let mut best: Option<FlickerRun> = None;
        for l in 1..=MAX_FLICKER {
            if self.ring.len() < l + 2 {
                break;
            }
            let b0 = self.age(l + 1).mean;
            let up = self.age(l).mean - b0;
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            let mut plateau = true;
            for a in 1..=l {
                let m = self.age(a).mean;
                let d = m - b0;
                plateau &= d.signum() == up.signum() && d.abs() >= 0.5 * up.abs();
                lo = lo.min(m);
                hi = hi.max(m);
            }
            let down = self.age(1).mean - self.age(0).mean;
            let skip = (self.age(0).mean - b0).abs();
            let pct = 100.0 / b0.min(self.age(0).mean).max(MIN_CONTRAST);
            let plateau_score = (plateau && up != 0.0 && down.signum() == up.signum())
                .then(|| (up.abs().min(down.abs()) - skip - (hi - lo)) * pct);
            let split = self.phase_split(l, b0);
            let whole = (up.abs() * pct, down.abs() * pct, skip * pct);
            let (score, first, last, d) = match (plateau_score, split) {
                (Some(p), Some(s)) if p >= s.score => (p, l, 1, whole),
                (_, Some(s)) => (
                    s.score,
                    s.first,
                    s.last,
                    (s.into * s.pct, s.out * s.pct, s.skip * s.pct),
                ),
                (Some(p), None) => (p, l, 1, whole),
                (None, None) => continue,
            };
            // The row-equalised content must change no more than it usually
            // does (animation goes on during a flicker; an inversion does not
            // count as one).
            let content = self.hist_age(first).0;
            let usual = self.hist_age(first + 1).0;
            let usual = if usual.is_nan() { 1.0 } else { usual.max(1.0) };
            if content.is_nan() || content > 1.5 * usual + 2.0 {
                continue;
            }
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, first, last, d));
            }
        }
        let Some((score, l, last, d)) = best else {
            return;
        };
        let idx = self.age(l).idx;
        if !self.admits(idx, score) {
            return;
        }
        let (rb, rs) = (&self.age(l + 1).rows, &self.age(l).rows);
        let step = self.age(l).mean - self.age(l + 1).mean;
        let hit = rb
            .iter()
            .zip(rs)
            .filter(|&(&b, &s)| (s - b) * step.signum() > 0.5 * step.abs())
            .count();
        let rows = hit as f32 / rb.len().max(1) as f32;
        let ev = self.event(l, Kind::Flicker, score, d, rows, l + 1, last - 1);
        self.insert(idx, ev);
    }

    /// Flicker run of `l` frames (ages `l..=1`, before: `b0` = mean of age
    /// `l + 1`, after: age 0) whose first and/or last frame may be only
    /// partly exposed to the event: a brief event that starts at a random
    /// point of a camera frame splits its energy over that frame and the
    /// next ones (up to [`MAX_FLICKER`] in all), so the steps into and out
    /// of the run are part-way steps. The run is judged by its strongest
    /// frame against the frames just outside the whole run:
    /// `min(peak - before, peak - after) - |after - before|`, minus how far
    /// the inner frames (all but the first and the last counted) fall short
    /// of the peak (a real event is fully on between its edges).
    ///
    /// Frames at either end of the run that deviate from `before` by less
    /// than [`SPLIT_EDGE`] of the peak (a sliver of the event, or noise)
    /// are not part of the event: they are left out of the count, and the
    /// event starts at the first frame that does carry it. Judging the
    /// event against the frames beyond such slivers keeps a 14 % sliver in
    /// the frame after from costing a shorter run 28 % of its score, which
    /// made a 20 % leading edge lose to the run without it. Every counted
    /// frame must deviate in the peak's direction.
    fn phase_split(&self, l: usize, b0: f32) -> Option<Split> {
        let after = self.age(0).mean;
        let (mut peak, mut sign) = (0f32, 0f32);
        for a in 1..=l {
            let d = self.age(a).mean - b0;
            if d.abs() > peak {
                peak = d.abs();
                sign = d.signum();
            }
        }
        if peak == 0.0 {
            return None;
        }
        let dev = |a: usize| (self.age(a).mean - b0) * sign;
        // An edge frame with a sliver of the event (or only noise) belongs
        // to before/after; counting it would lengthen the event.
        let sliver = |a: usize| dev(a).abs() < SPLIT_EDGE * peak;
        let (mut first, mut last) = (l, 1);
        while first > last && sliver(first) {
            first -= 1;
        }
        while last < first && sliver(last) {
            last += 1;
        }
        let mut shortfall = 0.0;
        for a in last..=first {
            let d = dev(a);
            if d < SPLIT_EDGE * peak {
                return None;
            }
            if a != last && a != first {
                shortfall += peak - d;
            }
        }
        let into = peak;
        let out = peak - (after - b0) * sign;
        if out <= 0.0 {
            return None;
        }
        let skip = (after - b0).abs();
        let pct = 100.0 / b0.min(after).max(MIN_CONTRAST);
        Some(Split {
            score: (into.min(out) - skip - shortfall) * pct,
            first,
            last,
            into,
            out,
            skip,
            pct,
        })
    }

    fn baseline(&self) -> Baseline {
        if self.base_n == 0 {
            return Baseline::default();
        }
        let pct = |p: f32| {
            let target = ((self.base_n as f32 * p).ceil() as u32).max(1);
            let mut c = 0;
            for (i, &k) in self.base_hist.iter().enumerate() {
                c += k;
                if c >= target {
                    return ((i as f32 + 0.5) * BASE_STEP).min(self.base_max);
                }
            }
            self.base_max
        };
        Baseline {
            median: pct(0.5),
            p95: pct(0.95),
            max: self.base_max,
        }
    }

    pub fn finish(self) -> Report {
        let dur = self.last_pts.saturating_sub(self.first_pts.unwrap_or(0)) as f32 / 1e6;
        let measured_fps = if self.frames >= 2 && dur > 0.0 {
            (self.frames - 1) as f32 / dur
        } else {
            0.0
        };
        let baseline = self.baseline();
        let banding = self.geom.and_then(|g| self.band.result(g.bh));
        let mut events: Vec<Event> = self.events.into_iter().map(|c| c.event).collect();
        events.sort_by(|a, b| b.score.total_cmp(&a.score));
        for e in &mut events {
            classify_event(e);
            relabel(e, &baseline, banding.as_ref());
        }
        Report {
            frames: self.frames,
            dropped: self.dropped,
            measured_fps,
            baseline,
            events,
            banding,
        }
    }

    /// Bytes held in buffers (for the bounded-memory test).
    #[cfg(test)]
    fn held_bytes(&self) -> usize {
        let frames: usize = self
            .ring
            .iter()
            .map(|f| f.grid.capacity() + f.raw.capacity() + 4 * f.rows.capacity())
            .sum();
        let pairs: usize = self
            .d1
            .iter()
            .chain(&self.d2)
            .chain(std::iter::once(&self.d3))
            .map(|p| 4 * (p.rows.capacity() + p.tiles.capacity()))
            .sum();
        let stills: usize = self
            .events
            .iter()
            .flat_map(|c| c.event.stills.iter())
            .map(|s| s.as_raw().capacity())
            .sum();
        frames
            + pairs
            + stills
            + 4 * self.base_hist.capacity()
            + 4 * self.acc.capacity()
            + 8 * self.tile_acc.capacity()
            + 4 * (self.band.cos.capacity() + self.band.sin.capacity())
            + self.events.capacity() * std::mem::size_of::<Candidate>()
    }
}

fn recycle(q: &mut VecDeque<Pair>) -> Pair {
    if q.len() == 3 {
        q.pop_front().unwrap_or_default()
    } else {
        Pair::default()
    }
}

// ---------------------------------------------------------------------------
// Event classification: what the event looks like.
// ---------------------------------------------------------------------------

/// What an event looks like. [`Event::kind`] says how the event was found
/// (transient, flicker, tear, jump); this says what changed on the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Class {
    /// Whole-screen brightness dip: every part of the screen darker by about
    /// the same factor, content unchanged.
    Dip,
    /// Whole-screen brightness rise.
    Rise,
    /// Black frame: near-black and almost no contrast.
    Black,
    /// Blank frame: uniform fill at some other level (no content).
    Blank,
    /// Change confined to a contiguous range of rows across the width.
    Band,
    /// The upper part comes from one source (neighbour frame, possibly
    /// shifted) and the lower part from another, split at a row.
    Tear,
    /// Content displaced by (dx, dy) pixels.
    Shift,
    /// A small set of tiles changed.
    Local,
    /// None of the shapes above fits.
    #[default]
    Other,
    /// Steady rolling-shutter / refresh banding of the recording: baseline,
    /// not a glitch.
    Banding,
    /// Weak change like the normal frame-to-frame change (UI animation,
    /// noise): baseline, not a glitch.
    Animation,
}

impl Class {
    pub fn as_str(self) -> &'static str {
        match self {
            Class::Dip => "dip",
            Class::Rise => "rise",
            Class::Black => "black",
            Class::Blank => "blank",
            Class::Band => "band",
            Class::Tear => "tear",
            Class::Shift => "shift",
            Class::Local => "local",
            Class::Other => "other",
            Class::Banding => "banding",
            Class::Animation => "animation",
        }
    }

    /// False for the baseline classes (banding, animation).
    pub fn is_glitch(self) -> bool {
        !matches!(self, Class::Banding | Class::Animation)
    }
}

/// Score of every category, 0..1 (0.5 or more = the shape fits). All are
/// reported, whichever class is chosen.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClassScores {
    /// Uniform whole-screen brightness change (dip or rise).
    pub brightness: f32,
    /// Black or blank frame.
    pub blank: f32,
    /// Horizontal band.
    pub band: f32,
    /// Tear (split between two sources).
    pub tear: f32,
    /// Displaced content.
    pub shift: f32,
    /// Small set of tiles.
    pub local: f32,
    /// Row brightness pattern matches the recording's steady banding.
    pub banding: f32,
    /// Like the normal frame-to-frame change (steady motion or within the
    /// baseline).
    pub animation: f32,
}

/// Rectangle in region pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Which neighbour frame a part of a torn frame matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Before,
    After,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Source::Before => "the frame before",
            Source::After => "the frame after",
        }
    }
}

/// Tear details: rows above `split_row` match `top`, rows from it on match
/// `bottom` (each with its own shift in region pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TearInfo {
    /// First row of the lower part, region pixels.
    pub split_row: u32,
    /// `split_row` as a fraction of the region height.
    pub split_frac: f32,
    pub top: Source,
    pub top_shift: (i32, i32),
    pub bottom: Source,
    pub bottom_shift: (i32, i32),
}

/// What an event looks like, with the numbers behind it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Classification {
    /// Final label (the baseline classes override the shape when the event
    /// is weak and looks like animation, or matches the steady banding).
    pub class: Class,
    /// The shape alone (never `Banding` or `Animation`).
    pub looks_like: Class,
    pub scores: ClassScores,
    /// Frames the event lasts; 0 = a lasting change (from this frame on).
    pub frames: u32,
    /// Mean luma of the event frame vs the frame before, as a fraction of
    /// the latter (-0.18 = 18 % darker).
    pub mean_change: f32,
    /// Fraction of tiles whose brightness changed by about the same factor
    /// as the whole screen.
    pub uniformity: f32,
    /// Mean luma (0..255) and contrast (p95 - p5) of the event frame.
    pub mean_luma: f32,
    pub contrast: f32,
    /// Affected area as a fraction of the region.
    pub area: f32,
    /// Affected area in region pixels.
    pub bbox: Rect,
    /// Band rows (top, bottom) as fractions of the region height.
    pub band_rows: Option<(f32, f32)>,
    pub tear: Option<TearInfo>,
    /// Best displacement (dx, dy) in region pixels: the event frame shows
    /// the reference content moved by this much (positive: right, down).
    pub shift: Option<(i32, i32)>,
    /// Dominant period of the row brightness change (region rows) and the
    /// fraction of that change it explains.
    pub row_period: Option<f32>,
    pub periodic: f32,
    /// One line of plain English.
    pub description: String,
}

/// Per-row costs of one source (neighbour frame and shift).
struct Src {
    from: Source,
    shift: (isize, isize),
    rows: Vec<f32>,
}

fn tile_means(g: &Geom, grid: &[u8]) -> Vec<f32> {
    let mut sum = vec![0f32; g.tiles()];
    for r in 0..g.gh {
        let trow = (r / g.th) * g.tcols;
        for (tx, c) in grid[r * g.gw..][..g.gw].chunks(g.tw).enumerate() {
            sum[trow + tx] += c.iter().map(|&p| p as f32).sum::<f32>();
        }
    }
    for (i, s) in sum.iter_mut().enumerate() {
        *s /= g.tile_pixels(i) as f32;
    }
    sum
}

/// Noise floor of a grid pixel difference, luma levels.
const ROW_NOISE: f32 = 1.5;

fn ramp(v: f32, lo: f32, hi: f32) -> f32 {
    ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// A grid shift (dx, dy), its cost and the unshifted cost.
type ShiftFit = ((isize, isize), f32, f32);

/// Best (dx, dy) of `rf` explaining `cur` over rows r0..=r1 (grid units),
/// with its cost and the unshifted cost.
fn best_shift(g: &Geom, cur: &[u8], rf: &[u8], r0: usize, r1: usize) -> ShiftFit {
    let sx = (g.gw / 8).clamp(2, 16) as isize;
    let sy = 4isize;
    let base = shifted_cost(g, cur, rf, r0, r1, 0, 0);
    let (mut dx, mut dy, mut best) = (0isize, 0isize, base);
    let search = |dx: &mut isize, dy: &mut isize, best: &mut f32, horiz: bool| {
        let range = if horiz { -sx..=sx } else { -sy..=sy };
        let (fx, fy) = (*dx, *dy);
        for d in range {
            let (tx, ty) = if horiz { (d, fy) } else { (fx, d) };
            let c = shifted_cost(g, cur, rf, r0, r1, tx, ty);
            if c < *best - 0.01 {
                *best = c;
                *dx = tx;
                *dy = ty;
            }
        }
    };
    search(&mut dx, &mut dy, &mut best, true);
    search(&mut dx, &mut dy, &mut best, false);
    search(&mut dx, &mut dy, &mut best, true);
    ((dx, dy), best, base)
}

/// Grid shift of the reference (as searched by [`shifted_cost`]) to the
/// displacement of the content in region pixels.
fn disp(g: &Geom, s: (isize, isize)) -> (i32, i32) {
    (-(s.0 as i32) * g.bw as i32, -(s.1 as i32) * g.bh as i32)
}

/// Inputs of [`classify`] besides the three frames.
struct ClassifyCtx<'a> {
    g: &'a Geom,
    band: &'a Band,
    /// The event lasts (jump): compare with the frame before only.
    lasting: bool,
    frames: u32,
}

/// Shape of the change in `x` against `b` (before) and `a` (after).
fn classify(cx: &ClassifyCtx, b: &Frame, x: &Frame, a: &Frame) -> Classification {
    let g = cx.g;
    let (gw, gh) = (g.gw, g.gh);
    let n = gw * gh;

    // Difference map: what in `x` differs from both neighbours more than
    // the neighbours differ from each other (or from the frame before, for
    // a lasting change).
    let d: Vec<f32> = (0..n)
        .map(|i| {
            let (pb, px, pa) = (b.grid[i] as f32, x.grid[i] as f32, a.grid[i] as f32);
            let v = if cx.lasting {
                (px - pb).abs()
            } else {
                (px - pb).abs().min((px - pa).abs()) - (pb - pa).abs()
            };
            (v - ROW_NOISE).max(0.0)
        })
        .collect();
    let total: f32 = d.iter().sum();

    // Brightness: per-tile relative change against the frame before.
    let rel = (x.mean - b.mean) / b.mean.max(8.0);
    let (tb, tx) = (tile_means(g, &b.grid), tile_means(g, &x.grid));
    let consistent = tb
        .iter()
        .zip(&tx)
        .filter(|&(&pb, &px)| {
            let r = (px - pb) / pb.max(8.0);
            rel != 0.0 && (0.5..=2.0).contains(&(r / rel))
        })
        .count();
    let uniformity = consistent as f32 / tb.len().max(1) as f32;
    // Content kept: `x` is close to `b` scaled by the mean ratio.
    let k = x.mean / b.mean.max(1.0);
    let (mut raw, mut res) = (0f32, 0f32);
    for (&pb, &px) in b.grid.iter().zip(&x.grid) {
        let (pb, px) = (pb as f32, px as f32);
        raw += (px - pb).abs();
        res += (px - k * pb).abs();
    }
    // The same with one gain per grid row: a uniform step on top of drifting
    // rolling-shutter banding scales every row by a slightly different
    // factor. Row-confined changes still fail `uniformity` above; content
    // replaced row by row (an inverted frame) needs gains far from `k`.
    let mut res_rows = 0f32;
    for r in 0..gh {
        let (rb, rx) = (&b.grid[r * gw..][..gw], &x.grid[r * gw..][..gw]);
        let sb: f32 = rb.iter().map(|&v| v as f32).sum();
        let sx: f32 = rx.iter().map(|&v| v as f32).sum();
        // Banding moves a row by tens of percent at most.
        let kr = (sx / sb.max(gw as f32)).clamp(0.75 * k, 1.25 * k);
        res_rows += rb
            .iter()
            .zip(rx)
            .map(|(&pb, &px)| (px as f32 - kr * pb as f32).abs())
            .sum::<f32>();
    }
    let kept = if raw > 0.0 {
        1.0 - res.min(res_rows) / raw
    } else {
        0.0
    };
    let brightness = uniformity * ramp(rel.abs(), 0.0, 0.04) * ramp(kept, 0.4, 0.7);

    // Black / blank: contrast collapsed against the neighbours.
    let refc = b.contrast.max(a.contrast);
    let blank = if refc < MIN_CONTRAST {
        0.0
    } else {
        ramp(0.3 - x.contrast / refc, 0.0, 0.15)
    };

    // Tiles affected by the difference map.
    let mut te = vec![0f32; g.tiles()];
    for r in 0..gh {
        let trow = (r / g.th) * g.tcols;
        for (t, c) in d[r * gw..][..gw].chunks(g.tw).enumerate() {
            te[trow + t] += c.iter().sum::<f32>();
        }
    }
    for (i, e) in te.iter_mut().enumerate() {
        *e /= g.tile_pixels(i) as f32;
    }
    let te_max = te.iter().copied().fold(0f32, f32::max);
    let tthr = (0.25 * te_max).max(2.0);
    let hit: Vec<bool> = te.iter().map(|&e| te_max >= 2.0 && e > tthr).collect();
    let tile_frac = hit.iter().filter(|&&h| h).count() as f32 / hit.len().max(1) as f32;
    let hit_area: usize = (0..hit.len())
        .filter(|&i| hit[i])
        .map(|i| g.tile_pixels(i))
        .sum();
    let hit_energy: f32 = {
        let mut s = 0f32;
        for r in 0..gh {
            for c in 0..gw {
                if hit[(r / g.th) * g.tcols + c / g.tw] {
                    s += d[r * gw + c];
                }
            }
        }
        s
    };
    let conc = if total > 0.0 { hit_energy / total } else { 0.0 };
    let local = ramp(0.5 - tile_frac, 0.0, 0.25) * ramp(conc, 0.5, 0.8);

    // Bounding box of the affected tiles, refined on their pixels.
    let mut colp = vec![0f32; gw];
    let mut rowp = vec![0f32; gh];
    for r in 0..gh {
        for c in 0..gw {
            if hit[(r / g.th) * g.tcols + c / g.tw] {
                colp[c] += d[r * gw + c];
                rowp[r] += d[r * gw + c];
            }
        }
    }
    let span = |p: &[f32]| {
        let m = p.iter().copied().fold(0f32, f32::max);
        let first = p.iter().position(|&v| m > 0.0 && v > 0.2 * m)?;
        let last = p.iter().rposition(|&v| v > 0.2 * m)?;
        Some((first, last))
    };
    let grid_rect = |c0: usize, c1: usize, r0: usize, r1: usize| {
        let x0 = c0 as u32 * g.bw;
        let y0 = r0 as u32 * g.bh;
        let x1 = if c1 + 1 >= gw {
            g.w
        } else {
            (c1 as u32 + 1) * g.bw
        };
        let y1 = if r1 + 1 >= gh {
            g.h
        } else {
            (r1 as u32 + 1) * g.bh
        };
        Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    };
    let hit_rect = match (span(&colp), span(&rowp)) {
        (Some((c0, c1)), Some((r0, r1))) => grid_rect(c0, c1, r0, r1),
        _ => Rect::default(),
    };
    let full = grid_rect(0, gw - 1, 0, gh - 1);

    // Horizontal band: the row profile of the difference map.
    let er: Vec<f32> = (0..gh)
        .map(|r| d[r * gw..][..gw].iter().sum::<f32>() / gw as f32)
        .collect();
    let er_max = er.iter().copied().fold(0f32, f32::max);
    let mut band_score = 0f32;
    let mut band_run = None;
    if er_max >= 1.0 {
        let thr = (0.25 * er_max).max(0.5);
        // The run of rows over the threshold (gaps of up to 2 rows) with the
        // most difference energy.
        let mut best: Option<(usize, usize)> = None;
        let mut cur: Option<(usize, usize)> = None;
        for (r, &e) in er.iter().enumerate() {
            if e > thr {
                cur = match cur {
                    Some((s, l)) if r - l <= 3 => Some((s, r)),
                    _ => Some((r, r)),
                };
                let c = cur.expect("set above");
                let energy = |(s, l): (usize, usize)| er[s..=l].iter().sum::<f32>();
                if best.is_none_or(|bst| energy(c) > energy(bst)) {
                    best = Some(c);
                }
            }
        }
        if let Some((r0, r1)) = best {
            let energy: f32 = er[r0..=r1].iter().sum();
            let all: f32 = er.iter().sum();
            let cols: Vec<f32> = (0..gw)
                .map(|c| (r0..=r1).map(|r| d[r * gw + c]).sum::<f32>())
                .collect();
            let cm = cols.iter().copied().fold(0f32, f32::max);
            let cov = cols.iter().filter(|&&v| v > 0.25 * cm).count() as f32 / gw as f32;
            let sf = (r1 - r0 + 1) as f32 / gh as f32;
            band_score =
                ramp(energy / all, 0.6, 0.9) * ramp(cov, 0.5, 0.8) * ramp(0.95 - sf, 0.0, 0.25);
            band_run = Some((r0, r1));
        }
    }

    // Sources for tear and shift: each neighbour, unshifted and with its
    // best shift over the rows where it differs from `x`.
    let row_costs = |rf: &Frame, s: (isize, isize)| -> Vec<f32> {
        (0..gh)
            .map(|r| {
                let mut c = shifted_cost(g, &x.grid, &rf.grid, r, r, s.0, s.1);
                if c == f32::MAX {
                    c = shifted_cost(g, &x.grid, &rf.grid, r, r, 0, 0);
                }
                (c - ROW_NOISE).max(0.0)
            })
            .collect()
    };
    let mut srcs: Vec<Src> = Vec::with_capacity(4);
    let mut shifts: [Option<ShiftFit>; 2] = [None, None];
    for (i, (from, rf)) in [(Source::Before, b), (Source::After, a)]
        .into_iter()
        .enumerate()
    {
        let rows = row_costs(rf, (0, 0));
        let m = rows.iter().copied().fold(0f32, f32::max);
        let r0 = rows.iter().position(|&c| m >= 1.0 && c > 0.25 * m);
        let r1 = rows.iter().rposition(|&c| m >= 1.0 && c > 0.25 * m);
        srcs.push(Src {
            from,
            shift: (0, 0),
            rows,
        });
        if let (Some(r0), Some(r1)) = (r0, r1) {
            let (s, cost, base) = best_shift(g, &x.grid, &rf.grid, r0, r1);
            if s != (0, 0) {
                shifts[i] = Some((s, cost, base));
                srcs.push(Src {
                    from,
                    shift: s,
                    rows: row_costs(rf, s),
                });
            }
        }
    }
    let sums: Vec<f32> = srcs.iter().map(|s| s.rows.iter().sum()).collect();
    let single = sums.iter().copied().fold(f32::MAX, f32::min);
    let mut tear_score = 0f32;
    let mut tear = None;
    if single >= gh as f32 && srcs.len() >= 2 {
        let pre: Vec<Vec<f32>> = srcs
            .iter()
            .map(|s| {
                let mut p = Vec::with_capacity(gh + 1);
                p.push(0f32);
                for &c in &s.rows {
                    p.push(p[p.len() - 1] + c);
                }
                p
            })
            .collect();
        let margin = (gh / 10).max(1);
        let mut best = (f32::MAX, 0usize, 0usize, 0usize);
        for (i, pi) in pre.iter().enumerate() {
            for (j, pj) in pre.iter().enumerate() {
                if i == j {
                    continue;
                }
                for s in margin..=gh - margin {
                    let c = pi[s] + (pj[gh] - pj[s]);
                    if c < best.0 {
                        best = (c, i, j, s);
                    }
                }
            }
        }
        let (cost, i, j, s) = best;
        if cost < f32::MAX {
            let gain = (single - cost) / single;
            tear_score = ramp(gain, 0.3, 0.7);
            let px = |v: (isize, isize)| disp(g, v);
            let split_row = s as u32 * g.bh;
            tear = Some(TearInfo {
                split_row,
                split_frac: split_row as f32 / g.h as f32,
                top: srcs[i].from,
                top_shift: px(srcs[i].shift),
                bottom: srcs[j].from,
                bottom_shift: px(srcs[j].shift),
            });
        }
    }

    // Shift: the best shift explains the differing rows much better than
    // no shift. Steady motion (x is `b` moved one way and `a` moved on the
    // same way) is animation.
    let mut shift_score = 0f32;
    let mut shift = None;
    for (s, cost, base) in shifts.iter().flatten() {
        let gain = if *base > 0.0 { 1.0 - cost / base } else { 0.0 };
        let sc = ramp(gain, 0.3, 0.7);
        if sc > shift_score || shift.is_none() {
            shift_score = shift_score.max(sc);
            shift = Some(disp(g, *s));
        }
    }
    let steady = match shifts {
        [Some((sb, cb, bb)), Some((sa, ca, ba))] => {
            sb.0 == -sa.0 && sb.1 == -sa.1 && cb < 0.5 * bb && ca < 0.5 * ba
        }
        _ => false,
    };

    // Row brightness pattern: dominant period of the log row-mean ratio.
    let (row_period, periodic) = row_periodicity(cx.band, g, &b.rows, &x.rows);

    let scores = ClassScores {
        brightness,
        blank,
        band: band_score,
        tear: tear_score,
        shift: shift_score,
        local,
        banding: 0.0,
        animation: if steady { 1.0 } else { 0.0 },
    };
    let looks_like = if blank >= 0.5 {
        if x.mean < (0.2 * b.mean).max(16.0) {
            Class::Black
        } else {
            Class::Blank
        }
    } else if brightness >= 0.5 {
        if rel < 0.0 { Class::Dip } else { Class::Rise }
    } else if tear_score >= 0.5 {
        Class::Tear
    } else if shift_score >= 0.5 {
        Class::Shift
    } else if band_score >= 0.5 {
        Class::Band
    } else if local >= 0.5 {
        Class::Local
    } else {
        Class::Other
    };

    let band_rows = band_run.map(|(r0, r1)| {
        (
            (r0 as u32 * g.bh) as f32 / g.h as f32,
            (((r1 + 1) as u32 * g.bh).min(g.h)) as f32 / g.h as f32,
        )
    });
    let (area, bbox) = match looks_like {
        Class::Dip | Class::Rise => (uniformity, full),
        Class::Black | Class::Blank => (1.0, full),
        Class::Band => {
            let (r0, r1) = band_run.expect("band class has a band");
            let rc = grid_rect(0, gw - 1, r0, r1);
            (rc.h as f32 / g.h as f32, rc)
        }
        Class::Tear => {
            let t = tear.expect("tear class has a tear");
            // The part that does not match the frame before (or, if both
            // parts do, the lower one).
            let lower = !(t.bottom == Source::Before && t.bottom_shift == (0, 0));
            let rc = if lower {
                Rect {
                    x: 0,
                    y: t.split_row,
                    w: g.w,
                    h: g.h - t.split_row,
                }
            } else {
                Rect {
                    x: 0,
                    y: 0,
                    w: g.w,
                    h: t.split_row,
                }
            };
            (rc.h as f32 / g.h as f32, rc)
        }
        _ => (hit_area as f32 / n as f32, hit_rect),
    };

    let mut c = Classification {
        class: looks_like,
        looks_like,
        scores,
        frames: cx.frames,
        mean_change: rel,
        uniformity,
        mean_luma: x.mean,
        contrast: x.contrast,
        area,
        bbox,
        band_rows,
        tear: if looks_like == Class::Tear {
            tear
        } else {
            None
        },
        shift,
        row_period,
        periodic,
        description: String::new(),
    };
    c.description = describe(&c, g.h);
    c
}

/// Dominant period (region rows) of the log ratio of two row-mean profiles
/// and the fraction of its variance that period explains.
fn row_periodicity(band: &Band, g: &Geom, before: &[f32], cur: &[f32]) -> (Option<f32>, f32) {
    if band.freqs.is_empty() || band.gh != before.len() {
        return (None, 0.0);
    }
    let mut l: Vec<f32> = before
        .iter()
        .zip(cur)
        .map(|(&p, &c)| ((c + 1.0) / (p + 1.0)).ln())
        .collect();
    let mean = l.iter().sum::<f32>() / l.len() as f32;
    l.iter_mut().for_each(|v| *v -= mean);
    let var: f32 = l.iter().map(|v| v * v).sum();
    if var <= 1e-6 {
        return (None, 0.0);
    }
    let (mut best, mut best_k) = (0f32, 0usize);
    for k in 0..band.freqs.len() {
        let (re, im) = band.dft(&l, k);
        let m2 = re * re + im * im;
        if m2 > best {
            best = m2;
            best_k = k;
        }
    }
    let frac = (best * band.gh as f32 / 2.0 / var).min(1.0);
    let period = (band.gh as u32 * g.bh) as f32 / band.freqs[best_k];
    (Some(period), frac)
}

fn lasting(frames: u32) -> String {
    match frames {
        0 => "from this frame on (lasting change)".to_string(),
        1 => "lasting 1 frame".to_string(),
        n => format!("lasting {n} frames"),
    }
}

fn describe(c: &Classification, h: u32) -> String {
    let dur = lasting(c.frames);
    let pct = |v: f32| v * 100.0;
    let r = c.bbox;
    match c.class {
        Class::Dip | Class::Rise => format!(
            "whole-screen brightness {} of {:+.0}% {dur} ({:.0}% of the screen changed alike)",
            c.class.as_str(),
            pct(c.mean_change),
            pct(c.uniformity)
        ),
        Class::Black => format!(
            "black frame (mean luma {:.0}, contrast {:.0} of 255) {dur}",
            c.mean_luma, c.contrast
        ),
        Class::Blank => format!(
            "blank frame (uniform luma {:.0}, contrast {:.0} of 255, no content) {dur}",
            c.mean_luma, c.contrast
        ),
        Class::Band => {
            let (t, b) = c.band_rows.unwrap_or((0.0, 1.0));
            format!(
                "horizontal band across the width over rows {:.0}%-{:.0}% of the screen height (y {}-{}) {dur}",
                pct(t),
                pct(b),
                r.y,
                r.y + r.h
            )
        }
        Class::Tear => match c.tear {
            Some(t) => {
                let sh = |s: (i32, i32)| {
                    if s == (0, 0) {
                        String::new()
                    } else {
                        format!(" shifted dx={:+} dy={:+} px", s.0, s.1)
                    }
                };
                format!(
                    "tear at row {} ({:.0}% of the height of {h}): top matches {}{}, bottom matches {}{}, {dur}",
                    t.split_row,
                    pct(t.split_frac),
                    t.top.as_str(),
                    sh(t.top_shift),
                    t.bottom.as_str(),
                    sh(t.bottom_shift)
                )
            }
            None => format!("tear {dur}"),
        },
        Class::Shift => {
            let (dx, dy) = c.shift.unwrap_or((0, 0));
            format!(
                "content shifted by dx={dx:+} dy={dy:+} px in x {}-{}, y {}-{} ({:.0}% of the screen) {dur}",
                r.x,
                r.x + r.w,
                r.y,
                r.y + r.h,
                pct(c.area)
            )
        }
        Class::Local => format!(
            "local change in x {}-{}, y {}-{} ({:.0}% of the screen) {dur}",
            r.x,
            r.x + r.w,
            r.y,
            r.y + r.h,
            pct(c.area)
        ),
        Class::Other => format!(
            "change over {:.0}% of the screen (x {}-{}, y {}-{}) with no simple shape, {dur}",
            pct(c.area),
            r.x,
            r.x + r.w,
            r.y,
            r.y + r.h
        ),
        Class::Banding => format!(
            "row brightness pattern with period {:.0} rows like the recording's steady rolling-shutter/refresh banding (looks like {}): baseline, not a glitch",
            c.row_period.unwrap_or(0.0),
            c.looks_like.as_str()
        ),
        Class::Animation => format!(
            "weak change like the normal frame-to-frame change (animation or noise; looks like {}): baseline, not a glitch",
            c.looks_like.as_str()
        ),
    }
}

/// Shape of a reported event, from its stills (before, event, after).
fn classify_event(e: &mut Event) {
    let (w, h) = e.stills[1].dimensions();
    if e.stills.iter().any(|s| s.dimensions() != (w, h)) || w == 0 || h == 0 {
        return;
    }
    let g = Geom::new(w, h);
    let mut acc = Vec::new();
    let [b, x, a] = std::array::from_fn(|i| {
        let mut f = Frame::default();
        f.fill(&g, e.stills[i].as_raw(), &mut acc);
        f
    });
    let cx = ClassifyCtx {
        g: &g,
        band: &Band::new(g.gh),
        lasting: e.kind == Kind::Jump,
        frames: e.classification.frames,
    };
    e.classification = classify(&cx, &b, &x, &a);
}

/// Final labels once the recording's baseline and banding are known.
fn relabel(e: &mut Event, baseline: &Baseline, banding: Option<&Banding>) {
    let h = e.stills[1].height();
    let c = &mut e.classification;
    let shape_ok = matches!(
        c.looks_like,
        Class::Dip | Class::Rise | Class::Band | Class::Other
    );
    if let (Some(b), Some(p)) = (banding, c.row_period) {
        let matches = (p - b.period_rows).abs() <= 0.15 * b.period_rows;
        // `periodic` is measured on the mean-free row profile, so it says
        // nothing about a uniform step: the row pattern only explains the
        // change if the mean barely moved. Steady banding averages out over
        // the screen; a mean change beyond a quarter of the banding amplitude
        // (or 2 %) is a real brightness step riding on top of it.
        let mean_ok = 1.0
            - ramp(
                c.mean_change.abs(),
                0.25 * b.strength + 0.02,
                0.5 * b.strength + 0.04,
            );
        c.scores.banding = if matches { c.periodic * mean_ok } else { 0.0 };
    }
    // Within the normal frame-to-frame change (not for flicker: its d values
    // are brightness steps).
    if e.kind != Kind::Flicker {
        let usual = 1.5 * baseline.p95 + 1.0;
        let q = e.d_prev.max(e.d_next) / usual;
        c.scores.animation = c.scores.animation.max(ramp(2.0 - q, 0.0, 1.0));
    }
    // A strong event (score at or above GLITCH_THRESHOLD) is never baseline,
    // whatever its row pattern looks like: steady banding alone stays below
    // the threshold, so anything above it carries a real change.
    c.class = if c.scores.banding >= 0.5 && shape_ok && e.score < GLITCH_THRESHOLD {
        Class::Banding
    } else if e.score < GLITCH_THRESHOLD
        && c.scores.animation >= 0.5
        && !matches!(
            c.looks_like,
            Class::Dip | Class::Rise | Class::Black | Class::Blank
        )
    {
        Class::Animation
    } else {
        c.looks_like
    };
    c.description = describe(c, h);
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 320;
    const H: u32 = 240;
    const FPS: f32 = 30.0;

    /// Deterministic pixel noise in -2..=2.
    fn noise(seed: u64) -> i32 {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 32;
        (x % 5) as i32 - 2
    }

    /// A dark UI: background, two "text" panels, a line chart that scrolls by
    /// `scroll` pixels, and an optional cursor. Values stay <= 190 so a 1.25x
    /// flicker does not clip.
    fn ui(frame: u32, scroll: f32, cursor: bool) -> Vec<f32> {
        let mut v = vec![30f32; (W * H) as usize];
        for y in 0..H {
            for x in 0..W {
                let i = (y * W + x) as usize;
                // text-like panels
                if (20..60).contains(&y)
                    && (20..300).contains(&x)
                    && ((x / 6) % 3 != 0)
                    && ((y / 8) % 2 == 0)
                {
                    v[i] = 170.0;
                }
                if (180..220).contains(&y) && (20..140).contains(&x) && ((x / 5 + y / 7) % 3 == 0) {
                    v[i] = 150.0;
                }
                if cursor && (180..220).contains(&y) && (150..156).contains(&x) {
                    v[i] = 190.0;
                }
            }
            let _ = frame;
        }
        // chart: a thick sine line in rows 80..160
        for x in 0..W {
            let t = (x as f32 + scroll) * 0.05;
            let yc = 120.0 + 30.0 * t.sin() + 8.0 * (t * 2.7).sin();
            for dy in -2..=2 {
                let y = (yc as i32 + dy).clamp(0, H as i32 - 1) as u32;
                v[(y * W + x) as usize] = 180.0;
            }
        }
        v
    }

    fn to_u8(v: &[f32], frame: u32) -> Vec<u8> {
        v.iter()
            .enumerate()
            .map(|(i, &p)| {
                (p.round() as i32 + noise(frame as u64 * 1_000_003 + i as u64)).clamp(0, 255) as u8
            })
            .collect()
    }

    fn pts(i: u32) -> u64 {
        (i as f64 * 1e6 / FPS as f64) as u64 + 1_000_000
    }

    fn run(n: u32, mut frame: impl FnMut(u32) -> Vec<u8>) -> Report {
        let mut f = Finder::new(Config::default());
        for i in 0..n {
            f.push(i, pts(i), W, H, &frame(i));
        }
        let r = f.finish();
        eprintln!("{}", r.summary());
        r
    }

    fn strong(r: &Report) -> Vec<&Event> {
        r.events
            .iter()
            .filter(|e| e.score >= GLITCH_THRESHOLD)
            .collect()
    }

    fn animated(i: u32) -> Vec<f32> {
        ui(i, i as f32 * 3.0, (i / 15).is_multiple_of(2))
    }

    #[test]
    fn glitch_static_screen() {
        let base = ui(0, 0.0, true);
        let r = run(90, |i| to_u8(&base, i));
        assert!(strong(&r).is_empty());
        assert!(r.events.is_empty(), "noise only: {:?}", r.summary());
        assert!(r.baseline.median < 3.0);
        assert!(r.banding.is_none());
        assert_eq!(r.frames, 90);
        assert_eq!(r.dropped, 0);
        assert!((r.measured_fps - FPS).abs() < 0.5);
    }

    #[test]
    fn glitch_animation_ranks_low() {
        let r = run(150, |i| to_u8(&animated(i), i));
        assert!(strong(&r).is_empty(), "{}", r.summary());
        // The animation is visible in the baseline instead.
        assert!(r.baseline.median > 1.0, "{:?}", r.baseline);
        assert!(r.baseline.p95 >= r.baseline.median);
        assert!(r.banding.is_none());
    }

    #[test]
    fn glitch_corrupted_block() {
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 50 {
                for y in 100..140 {
                    for x in 200..250 {
                        v[(y * W + x) as usize] = ((x * 37 + y * 91) % 256) as f32;
                    }
                }
            }
            to_u8(&v, i)
        });
        let s = strong(&r);
        assert_eq!(s.len(), 1, "{}", r.summary());
        assert_eq!(s[0].seq, 50);
        assert_eq!(s[0].kind, Kind::Transient);
        assert!(s[0].d_skip < s[0].d_prev.min(s[0].d_next));
        assert!(s[0].rows_affected > 0.1 && s[0].rows_affected < 0.3);
        assert!((s[0].t_s - 50.0 / FPS).abs() < 0.01);
        assert_eq!(s[0].pts_us, pts(50));
        assert_eq!(s[0].stills[1].dimensions(), (W, H));
    }

    #[test]
    fn glitch_inverted_frame() {
        let r = run(80, |i| {
            let mut v = animated(i);
            if i == 40 {
                v.iter_mut().for_each(|p| *p = 255.0 - *p);
            }
            to_u8(&v, i)
        });
        let s = strong(&r);
        assert_eq!(s.len(), 1, "{}", r.summary());
        assert_eq!((s[0].seq, s[0].kind), (40, Kind::Transient));
        assert!(s[0].brightness_delta > 100.0);
        assert!(s[0].rows_affected > 0.9);
        assert!(s[0].score > 50.0);
    }

    #[test]
    fn glitch_two_frame_flicker() {
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 60 || i == 61 {
                v.iter_mut().for_each(|p| *p *= 1.25);
            }
            to_u8(&v, i)
        });
        let s = strong(&r);
        assert_eq!(s.len(), 1, "{}", r.summary());
        assert_eq!((s[0].seq, s[0].kind), (60, Kind::Flicker));
        assert!(s[0].brightness_delta > 5.0);
        assert!(s[0].rows_affected > 0.5);
    }

    #[test]
    fn glitch_torn_frame() {
        // Frame 45 shows the top of frame 45 and the bottom of frame 46,
        // shifted 8 pixels to the right.
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 45 {
                let next = animated(46);
                for y in H / 2..H {
                    for x in 0..W {
                        let sx = x.saturating_sub(8);
                        v[(y * W + x) as usize] = next[(y * W + sx) as usize];
                    }
                }
            }
            to_u8(&v, i)
        });
        let s = strong(&r);
        assert_eq!(s.len(), 1, "{}", r.summary());
        assert_eq!((s[0].seq, s[0].kind), (45, Kind::Tear));
        // Only the bottom half can be affected (and its plain background
        // rows do not change when shifted).
        assert!(s[0].rows_affected > 0.1 && s[0].rows_affected <= 0.55);
    }

    #[test]
    fn glitch_jump_screen_switch() {
        let other = {
            let mut v = ui(0, 100.0, false);
            v.iter_mut().for_each(|p| *p = 220.0 - *p);
            v
        };
        let r = run(60, |i| {
            if i < 30 {
                to_u8(&animated(i), i)
            } else {
                to_u8(&other, i)
            }
        });
        let s = strong(&r);
        assert_eq!(s.len(), 1, "{}", r.summary());
        assert_eq!((s[0].seq, s[0].kind), (30, Kind::Jump));
        assert!(s[0].d_skip > GLITCH_THRESHOLD);
    }

    fn banded(i: u32, base: &[f32], strength: f32) -> Vec<u8> {
        // Period 37 rows, moving down 5 rows per frame.
        let mut v = base.to_vec();
        for y in 0..H {
            let k =
                1.0 + strength * (std::f32::consts::TAU * (y as f32 - 5.0 * i as f32) / 37.0).sin();
            for x in 0..W {
                v[(y * W + x) as usize] *= k;
            }
        }
        to_u8(&v, i)
    }

    #[test]
    fn glitch_banding_only() {
        let base = ui(0, 0.0, true);
        let r = run(120, |i| banded(i, &base, 0.15));
        assert!(strong(&r).is_empty(), "{}", r.summary());
        let b = r.banding.expect("banding detected");
        assert!((b.period_rows - 37.0).abs() < 2.5, "{b:?}");
        assert!((b.drift_rows_per_frame - 5.0).abs() < 1.0, "{b:?}");
        assert!((b.strength - 0.15).abs() < 0.06, "{b:?}");
        assert!(r.baseline.median < GLITCH_THRESHOLD);
    }

    #[test]
    fn glitch_banding_does_not_hide_a_glitch() {
        let r = run(120, |i| {
            let mut v = ui(0, 0.0, true);
            if i == 70 {
                for y in 30..80 {
                    for x in 40..120 {
                        v[(y * W + x) as usize] = 255.0 - v[(y * W + x) as usize];
                    }
                }
            }
            banded(i, &v, 0.15)
        });
        let s = strong(&r);
        assert_eq!(s.len(), 1, "{}", r.summary());
        assert_eq!((s[0].seq, s[0].kind), (70, Kind::Transient));
        assert!(r.banding.is_some());
    }

    /// A strong one-frame dip or rise on top of drifting banding stays a dip
    /// or rise and a glitch (regression: the mean-free row pattern of the
    /// two frames is the banding alone and used to relabel it as baseline).
    #[test]
    fn glitch_class_strong_step_on_banding_stays_a_glitch() {
        for (gain, want) in [
            (0.7f32, Class::Dip),
            (0.8, Class::Dip),
            (1.2, Class::Rise),
            (1.3, Class::Rise),
        ] {
            for anim in [false, true] {
                let r = run(120, |i| {
                    let mut v = if anim { animated(i) } else { ui(0, 0.0, true) };
                    if i == 70 {
                        v.iter_mut().for_each(|p| *p *= gain);
                    }
                    banded(i, &v, 0.15)
                });
                let s = strong(&r);
                assert_eq!(s.len(), 1, "gain {gain} anim {anim}: {}", r.summary());
                assert_eq!(s[0].seq, 70, "{}", r.summary());
                let c = &s[0].classification;
                assert_eq!(class_of(s[0]), want, "gain {gain} anim {anim}: {c:?}");
                assert!(class_of(s[0]).is_glitch(), "{c:?}");
                assert!(!c.description.contains("not a glitch"), "{c:?}");
                assert!(r.banding.is_some(), "{}", r.summary());
            }
        }
    }

    /// Even when the row pattern matches the banding perfectly, an event
    /// at or above GLITCH_THRESHOLD is never relabelled as baseline.
    #[test]
    fn glitch_class_banding_relabel_needs_weak_score() {
        let g = Geom::new(W, H);
        let band = Band::new(g.gh);
        let base = ui(0, 0.0, true);
        let f: Vec<Frame> = (10..13)
            .map(|i| frame_of(&g, &banded(i, &base, 0.15)))
            .collect();
        let cx = ClassifyCtx {
            g: &g,
            band: &band,
            lasting: false,
            frames: 1,
        };
        let c = classify(&cx, &f[0], &f[1], &f[2]);
        let banding = Banding {
            period_rows: 37.0,
            drift_rows_per_frame: 5.0,
            strength: 0.15,
        };
        let mut e = fake_event(Kind::Flicker, GLITCH_THRESHOLD + 1.0, 2.5, c.clone());
        relabel(&mut e, &Baseline::default(), Some(&banding));
        assert!(e.classification.scores.banding > 0.5, "{c:?}");
        assert_ne!(class_of(&e), Class::Banding, "{:?}", e.classification);
        assert!(class_of(&e).is_glitch());

        // A uniform step with a perfect row-pattern match: banding score drops.
        let mut c2 = c;
        c2.mean_change = -0.3;
        let mut e = fake_event(Kind::Flicker, 2.5, 2.5, c2);
        relabel(&mut e, &Baseline::default(), Some(&banding));
        assert!(
            e.classification.scores.banding < 0.5,
            "{:?}",
            e.classification
        );
        assert_ne!(class_of(&e), Class::Banding);
    }

    #[test]
    fn glitch_dropped_sequence_numbers() {
        let mut f = Finder::new(Config::default());
        let base = ui(0, 0.0, false);
        let mut seq = 100u32;
        for i in 0..60u32 {
            f.push(seq, pts(seq), W, H, &to_u8(&base, i));
            seq += if i == 10 {
                3
            } else if i == 30 {
                2
            } else {
                1
            };
        }
        let r = f.finish();
        assert_eq!(r.frames, 60);
        assert_eq!(r.dropped, 3);
        // 60 frames over 62 frame intervals.
        assert!(
            (r.measured_fps - 59.0 / 62.0 * FPS).abs() < 0.2,
            "{}",
            r.measured_fps
        );
        assert!(strong(&r).is_empty());
        assert!(r.summary().contains("dropped 3"));
    }

    #[test]
    fn glitch_ranking() {
        let r = run(120, |i| {
            let mut v = animated(i);
            if i == 30 {
                v.iter_mut().for_each(|p| *p = 255.0 - *p);
            }
            if i == 80 {
                for y in 100..130 {
                    for x in 20..60 {
                        v[(y * W + x) as usize] = 255.0;
                    }
                }
            }
            to_u8(&v, i)
        });
        let s = strong(&r);
        assert_eq!(s.len(), 2, "{}", r.summary());
        assert_eq!(s[0].seq, 30);
        assert_eq!(s[1].seq, 80);
        assert!(r.events.len() <= 5);
        assert!(r.events.windows(2).all(|w| w[0].score >= w[1].score));
        let text = r.summary();
        assert!(text.contains("frame 30") && text.contains("transient"));
        assert!(text.contains("baseline") && text.contains("hint"));
    }

    #[test]
    fn glitch_memory_bounded() {
        let mut f = Finder::new(Config::default());
        let (mut first, mut second) = (0, 0);
        for i in 0..3600u32 {
            let mut v = animated(i % 200);
            if i % 97 == 50 {
                for y in 50..90 {
                    for x in (i % 200)..(i % 200 + 60) {
                        v[(y * W + x) as usize] = 255.0;
                    }
                }
            }
            f.push(i, pts(i), W, H, &to_u8(&v, i));
            let held = f.held_bytes();
            if i < 1800 {
                first = first.max(held);
            } else {
                second = second.max(held);
            }
        }
        // Six frames and 3 x 5 stills of 320x240, plus small tables.
        let bound = (RING + 15) * (W * H) as usize + 300_000;
        assert!(
            second <= first && first <= bound,
            "{first} {second} {bound}"
        );
        let r = f.finish();
        assert_eq!(r.events.len(), 5);
        assert!(r.events.iter().all(|e| e.kind == Kind::Transient));
    }

    #[test]
    fn glitch_small_and_odd_regions() {
        // Tiny region (no banding search), odd size and a size change.
        let mut f = Finder::new(Config::default());
        for i in 0..20u32 {
            let (w, h) = if i < 10 { (37, 11) } else { (333, 251) };
            let luma: Vec<u8> = (0..w * h).map(|p| ((p * 7 + i) % 200) as u8).collect();
            f.push(i, pts(i), w, h, &luma);
        }
        f.push(20, pts(20), 10, 10, &[0u8; 5]); // short buffer: ignored
        let r = f.finish();
        assert_eq!(r.frames, 20);
    }

    #[test]
    fn glitch_bench_320x240() {
        let frames: Vec<Vec<u8>> = (0..60).map(|i| to_u8(&animated(i), i)).collect();
        let mut f = Finder::new(Config::default());
        let n = 600u32;
        let t = std::time::Instant::now();
        for i in 0..n {
            f.push(i, pts(i), W, H, &frames[(i % 60) as usize]);
        }
        let per = t.elapsed().as_secs_f64() * 1e3 / n as f64;
        eprintln!("glitch finder: {per:.3} ms per 320x240 frame");
        let _ = f.finish();
        // Generous so an unoptimised test build passes too.
        assert!(per < 50.0);

        // Classification runs once per candidate entering the top list.
        let g = Geom::new(W, H);
        let band = Band::new(g.gh);
        let fr: Vec<Frame> = (44..47).map(|i| frame_of(&g, &frames[i])).collect();
        let cx = ClassifyCtx {
            g: &g,
            band: &band,
            lasting: false,
            frames: 1,
        };
        let t = std::time::Instant::now();
        for _ in 0..20 {
            std::hint::black_box(classify(&cx, &fr[0], &fr[1], &fr[2]));
        }
        let per = t.elapsed().as_secs_f64() * 1e3 / 20.0;
        eprintln!("glitch classification: {per:.3} ms per event");
        assert!(per < 500.0);
    }

    // --- classification -------------------------------------------------

    fn class_of(e: &Event) -> Class {
        e.classification.class
    }

    fn only_strong(r: &Report) -> &Event {
        let s = strong(r);
        assert_eq!(s.len(), 1, "{}", r.summary());
        s[0]
    }

    #[test]
    fn glitch_class_dip_and_rise() {
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 50 {
                v.iter_mut().for_each(|p| *p *= 0.82);
            }
            to_u8(&v, i)
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!((e.seq, c.class), (50, Class::Dip), "{}", r.summary());
        assert!((c.mean_change + 0.18).abs() < 0.03, "{c:?}");
        assert!(c.uniformity > 0.8 && c.area > 0.8, "{c:?}");
        assert_eq!(c.frames, 1);
        assert_eq!(
            c.bbox,
            Rect {
                x: 0,
                y: 0,
                w: W,
                h: H
            }
        );
        assert!(
            c.description
                .starts_with("whole-screen brightness dip of -1"),
            "{}",
            c.description
        );
        assert!(c.description.contains("% lasting 1 frame"));
        assert!(c.scores.brightness >= 0.5 && c.scores.blank < 0.5);

        // Two frames 25 % brighter.
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 60 || i == 61 {
                v.iter_mut().for_each(|p| *p *= 1.25);
            }
            to_u8(&v, i)
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!((e.seq, c.class, c.frames), (60, Class::Rise, 2), "{c:?}");
        assert!((c.mean_change - 0.25).abs() < 0.04, "{c:?}");
        assert!(c.description.contains("rise of +2"), "{}", c.description);
        assert!(c.description.contains("lasting 2 frames"));
    }

    #[test]
    fn glitch_class_black_and_blank() {
        let r = run(110, |i| {
            let mut v = animated(i);
            if i == 40 {
                v.iter_mut().for_each(|p| *p = 2.0);
            }
            if i == 80 {
                v.iter_mut().for_each(|p| *p = 200.0);
            }
            to_u8(&v, i)
        });
        let s = strong(&r);
        assert_eq!(s.len(), 2, "{}", r.summary());
        let black = s.iter().find(|e| e.seq == 40).expect("black frame found");
        let blank = s.iter().find(|e| e.seq == 80).expect("blank frame found");
        let (cb, cw) = (&black.classification, &blank.classification);
        assert_eq!(cb.class, Class::Black, "{cb:?}");
        assert_eq!(cw.class, Class::Blank, "{cw:?}");
        assert!(cb.mean_luma < 8.0 && cb.contrast < 6.0, "{cb:?}");
        assert!((cw.mean_luma - 200.0).abs() < 3.0, "{cw:?}");
        assert!(cb.scores.blank >= 0.5 && cw.scores.blank >= 0.5);
        assert_eq!(cb.area, 1.0);
        assert!(
            cb.description.starts_with("black frame"),
            "{}",
            cb.description
        );
        assert!(
            cw.description.starts_with("blank frame"),
            "{}",
            cw.description
        );
    }

    #[test]
    fn glitch_class_band() {
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 50 {
                for y in 100..140 {
                    for x in 0..W {
                        v[(y * W + x) as usize] = 230.0;
                    }
                }
            }
            to_u8(&v, i)
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!((e.seq, c.class), (50, Class::Band), "{}", r.summary());
        let (t, b) = c.band_rows.expect("band rows");
        assert!((t - 100.0 / 240.0).abs() < 0.02, "{t}");
        assert!((b - 140.0 / 240.0).abs() < 0.02, "{b}");
        assert!((c.area - 40.0 / 240.0).abs() < 0.03, "{c:?}");
        assert_eq!((c.bbox.x, c.bbox.w), (0, W));
        assert!(c.description.contains("rows 42%-58%"), "{}", c.description);
    }

    #[test]
    fn glitch_class_tear() {
        // A screen switch drawn without vsync: frame 30 shows the new screen
        // below row 96 and the old one above it.
        let old = ui(0, 0.0, true);
        let new = {
            let mut v = ui(0, 100.0, false);
            v.iter_mut().for_each(|p| *p = 200.0 - *p);
            v
        };
        let r = run(60, |i| {
            let v = match i {
                ..30 => old.clone(),
                30 => {
                    let mut v = old.clone();
                    let k = (96 * W) as usize;
                    v[k..].copy_from_slice(&new[k..]);
                    v
                }
                _ => new.clone(),
            };
            to_u8(&v, i)
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!((e.seq, c.class), (30, Class::Tear), "{}", r.summary());
        let t = c.tear.expect("tear info");
        assert_eq!(t.split_row, 96, "{t:?}");
        assert!((t.split_frac - 0.4).abs() < 0.01);
        assert_eq!((t.top, t.bottom), (Source::Before, Source::After));
        assert_eq!((t.top_shift, t.bottom_shift), ((0, 0), (0, 0)));
        assert_eq!(
            c.bbox,
            Rect {
                x: 0,
                y: 96,
                w: W,
                h: H - 96
            }
        );
        assert!(
            c.description.starts_with("tear at row 96 (40%"),
            "{}",
            c.description
        );
    }

    #[test]
    fn glitch_class_torn_and_shifted() {
        // The finder's own tear case: the lower half of frame 45 comes from
        // frame 46, moved 8 pixels to the right.
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 45 {
                let next = animated(46);
                for y in H / 2..H {
                    for x in 0..W {
                        v[(y * W + x) as usize] = next[(y * W + x.saturating_sub(8)) as usize];
                    }
                }
            }
            to_u8(&v, i)
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!(c.class, Class::Tear, "{}", r.summary());
        let t = c.tear.expect("tear info");
        assert_eq!(t.split_row, H / 2);
        assert_eq!((t.bottom, t.bottom_shift), (Source::After, (8, 0)), "{t:?}");
        assert!(c.description.contains("shifted dx=+8 dy=+0 px"));
    }

    #[test]
    fn glitch_class_shift() {
        let base = ui(0, 0.0, true);
        let r = run(90, |i| {
            let v = if i == 50 {
                // Content moved 8 px right and 4 px down.
                let mut v = vec![30f32; base.len()];
                for y in 4..H {
                    for x in 8..W {
                        v[(y * W + x) as usize] = base[((y - 4) * W + x - 8) as usize];
                    }
                }
                v
            } else {
                base.clone()
            };
            to_u8(&v, i)
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!((e.seq, c.class), (50, Class::Shift), "{}", r.summary());
        assert_eq!(c.shift, Some((8, 4)), "{c:?}");
        assert!(c.scores.tear < 0.5, "{c:?}");
        assert!(
            c.description
                .starts_with("content shifted by dx=+8 dy=+4 px"),
            "{}",
            c.description
        );
    }

    #[test]
    fn glitch_class_local() {
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 50 {
                for y in 100..140 {
                    for x in 200..250 {
                        v[(y * W + x) as usize] = ((x * 37 + y * 91) % 256) as f32;
                    }
                }
            }
            to_u8(&v, i)
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!(c.class, Class::Local, "{}", r.summary());
        let b = c.bbox;
        assert!(b.x.abs_diff(200) <= 4 && b.y.abs_diff(100) <= 4, "{b:?}");
        assert!(
            (b.x + b.w).abs_diff(250) <= 4 && (b.y + b.h).abs_diff(140) <= 4,
            "{b:?}"
        );
        assert!(c.area > 0.01 && c.area < 0.1, "{c:?}");
        assert!(
            c.description
                .starts_with("local change in x 200-250, y 100-140"),
            "{}",
            c.description
        );
    }

    #[test]
    fn glitch_class_other() {
        // An inverted frame keeps no shape of the ones above (content
        // replaced everywhere, brightness not scaled uniformly).
        let r = run(80, |i| {
            let mut v = animated(i);
            if i == 40 {
                v.iter_mut().for_each(|p| *p = 255.0 - *p);
            }
            to_u8(&v, i)
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!(c.class, Class::Other, "{}", r.summary());
        assert!(c.scores.brightness < 0.5, "{c:?}");
        assert!(c.area > 0.9);
        assert!(c.description.contains("no simple shape, lasting 1 frame"));

        // A screen switch is a lasting change.
        let other = {
            let mut v = ui(0, 100.0, false);
            v.iter_mut().for_each(|p| *p = 220.0 - *p);
            v
        };
        let r = run(60, |i| {
            if i < 30 {
                to_u8(&animated(i), i)
            } else {
                to_u8(&other, i)
            }
        });
        let e = only_strong(&r);
        let c = &e.classification;
        assert_eq!((e.kind, c.class, c.frames), (Kind::Jump, Class::Other, 0));
        assert!(c.description.contains("from this frame on"));
    }

    fn frame_of(g: &Geom, luma: &[u8]) -> Frame {
        let mut f = Frame::default();
        f.fill(g, luma, &mut Vec::new());
        f
    }

    fn fake_event(kind: Kind, score: f32, d: f32, c: Classification) -> Event {
        Event {
            seq: 0,
            pts_us: 0,
            t_s: 0.0,
            kind,
            score,
            d_prev: d,
            d_next: d,
            d_skip: d,
            brightness_delta: 0.0,
            rows_affected: 0.0,
            stills: std::array::from_fn(|_| GrayImage::new(W, H)),
            classification: c,
        }
    }

    /// A screen that scrolls up by `off` pixels.
    fn scrolled(off: u32) -> Vec<f32> {
        let tall = {
            let mut v = ui(0, 0.0, true);
            v.extend(ui(0, 57.0, false));
            v
        };
        tall[(off * W) as usize..][..(W * H) as usize].to_vec()
    }

    #[test]
    fn glitch_class_animation_is_baseline() {
        // Pipeline: smooth scrolling and a moving chart give no glitch class.
        let r = run(150, |i| {
            let v = scrolled(i * 3 / 2);
            let mut w = animated(i);
            for y in 0..H / 2 {
                for x in 0..W {
                    w[(y * W + x) as usize] = v[(y * W + x) as usize];
                }
            }
            to_u8(&w, i)
        });
        assert!(strong(&r).is_empty(), "{}", r.summary());
        for e in &r.events {
            assert!(!class_of(e).is_glitch(), "{}", r.summary());
        }

        // The classifier itself: a frame in the middle of a steady scroll
        // is a shift, and steady motion makes a weak event animation.
        let g = Geom::new(W, H);
        let band = Band::new(g.gh);
        let f: Vec<Frame> = (0..3)
            .map(|i| frame_of(&g, &to_u8(&scrolled(i * 6), i)))
            .collect();
        let cx = ClassifyCtx {
            g: &g,
            band: &band,
            lasting: false,
            frames: 1,
        };
        let c = classify(&cx, &f[0], &f[1], &f[2]);
        assert_eq!(c.looks_like, Class::Shift, "{c:?}");
        assert_eq!(c.shift, Some((0, -6)), "{c:?}");
        assert_eq!(c.scores.animation, 1.0);
        let base = Baseline {
            median: 3.0,
            p95: 4.0,
            max: 5.0,
        };
        let mut e = fake_event(Kind::Transient, 3.0, 4.0, c.clone());
        relabel(&mut e, &base, None);
        assert_eq!(class_of(&e), Class::Animation);
        assert!(!class_of(&e).is_glitch());
        assert!(
            e.classification.description.contains("looks like shift")
                && e.classification.description.contains("not a glitch"),
            "{}",
            e.classification.description
        );
        // The same shape scoring as a glitch keeps its shape.
        let mut e = fake_event(Kind::Transient, 20.0, 30.0, c);
        relabel(&mut e, &base, None);
        assert_eq!(class_of(&e), Class::Shift);
    }

    #[test]
    fn glitch_class_banding_is_baseline() {
        // Pipeline: drifting banding over an animated screen.
        let r = run(120, |i| banded(i, &animated(i), 0.2));
        assert!(strong(&r).is_empty(), "{}", r.summary());
        for e in &r.events {
            assert!(!class_of(e).is_glitch(), "{}", r.summary());
        }
        assert!(r.banding.is_some(), "{}", r.summary());

        // The classifier itself on three frames of drifting banding.
        let g = Geom::new(W, H);
        let band = Band::new(g.gh);
        let base = ui(0, 0.0, true);
        let f: Vec<Frame> = (10..13)
            .map(|i| frame_of(&g, &banded(i, &base, 0.15)))
            .collect();
        let cx = ClassifyCtx {
            g: &g,
            band: &band,
            lasting: false,
            frames: 1,
        };
        let c = classify(&cx, &f[0], &f[1], &f[2]);
        let p = c.row_period.expect("row period");
        assert!((p - 37.0).abs() < 3.0, "{c:?}");
        assert!(c.periodic > 0.5, "{c:?}");
        let banding = Banding {
            period_rows: 37.0,
            drift_rows_per_frame: 5.0,
            strength: 0.15,
        };
        let mut e = fake_event(Kind::Flicker, 2.5, 2.5, c);
        relabel(&mut e, &Baseline::default(), Some(&banding));
        assert_eq!(class_of(&e), Class::Banding, "{:?}", e.classification);
        assert!(e.classification.scores.banding > 0.5);
        assert!(e.classification.description.contains("not a glitch"));
    }

    #[test]
    fn glitch_class_in_summary() {
        let r = run(90, |i| {
            let mut v = animated(i);
            if i == 50 {
                v.iter_mut().for_each(|p| *p *= 0.82);
            }
            to_u8(&v, i)
        });
        let s = r.summary();
        assert!(
            s.contains("looks like: dip: whole-screen brightness dip"),
            "{s}"
        );
        for k in [
            "brightness",
            "blank",
            "band",
            "tear",
            "shift",
            "local",
            "banding",
            "animation",
        ] {
            assert!(s.contains(&format!(" {k} ")), "{k}: {s}");
        }
    }
}
