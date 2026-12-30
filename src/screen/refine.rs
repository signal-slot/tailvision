//! Full-resolution refinement of a rough screen outline.
//!
//! Detection runs on a small copy, where a panel that fills 1-2 % of the
//! frame is 40-60 px wide and its bezel, its glass rim and its board are a
//! pixel or two apart. This step takes a rough outline and looks at the
//! camera's own pixels around it: brightness profiles across each side (a
//! low quantile along the side, so UI strokes, buttons and cables crossing
//! it do not count), the steps in them, the rings of four steps that close
//! around a screen-shaped area, and a sub-pixel line fit of the ring chosen.
//! Everything is sampled in raw camera pixels inside a close-up of the rough
//! outline (never the whole frame); only the four corners go through the
//! lens, which leaves straight lines straight to a fraction of a pixel at
//! this size.
//!
//! A screen with a dark UI in a dark bezel has no step at its own edge, only
//! at the edge of the device's face. Such a ring (dark inside, with lit
//! content well inside it) is narrowed to the panel by `panel_in_face`.
//! A lit panel behind a light rim starts a little inside the rim's edge
//! (a dark line, sometimes a strip without pixels): `active_area` moves
//! each side of such a ring to where the lit area begins.

use super::{COMMON_ASPECTS, Pt, Quad, dist, is_convex};
use crate::lens::Lens;
use image::RgbImage;

/// Quantile taken along a side for each profile sample.
const Q: f32 = 0.25;
/// Samples on either side of a step whose medians are compared.
const K: usize = 4;
/// Smallest step, in grey levels, that can be a side.
const MIN_STEP: f32 = 10.0;
/// The two halves of a side may disagree by this tilt at most.
const MAX_TILT_DEG: f32 = 8.0;
/// Steps kept per side.
const KEEP: usize = 8;
/// Combinations that get the (costlier) support check.
const RESCORE: usize = 24;
/// Segments per side for the support check and the fine fit.
const SUPPORT_SEGS: usize = 10;
const FINE_SEGS: usize = 8;

/// A line through `p` along the unit vector `d`. For a side of a clockwise
/// outline (y down) the inward normal is `(-d.1, d.0)`.
#[derive(Debug, Clone, Copy)]
struct Line {
    p: Pt,
    d: Pt,
}

impl Line {
    fn through(a: Pt, b: Pt) -> Option<Line> {
        let len = dist(a, b);
        (len > 1e-3).then(|| Line {
            p: a,
            d: ((b.0 - a.0) / len, (b.1 - a.1) / len),
        })
    }

    fn normal(&self) -> Pt {
        (-self.d.1, self.d.0)
    }

    /// The point `t` along the line and `o` inward of it.
    fn at(&self, t: f32, o: f32) -> Pt {
        let n = self.normal();
        (
            self.p.0 + self.d.0 * t + n.0 * o,
            self.p.1 + self.d.1 * t + n.1 * o,
        )
    }

    /// Position of `q` along the line.
    fn along(&self, q: Pt) -> f32 {
        (q.0 - self.p.0) * self.d.0 + (q.1 - self.p.1) * self.d.1
    }

    fn intersect(&self, o: &Line) -> Option<Pt> {
        let det = self.d.0 * o.d.1 - self.d.1 * o.d.0;
        if det.abs() < 1e-4 {
            return None;
        }
        let (dx, dy) = (o.p.0 - self.p.0, o.p.1 - self.p.1);
        let t = (dx * o.d.1 - dy * o.d.0) / det;
        Some((self.p.0 + self.d.0 * t, self.p.1 + self.d.1 * t))
    }
}

/// `v as f32` for every u8 `v`.
pub(super) static U8_F32: [f32; 256] = {
    let mut t = [0.0f32; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = i as f32;
        i += 1;
    }
    t
};

/// The frame's pixels, read one by one where the profiles need them.
struct Pixels<'a> {
    raw: &'a [u8],
    w: usize,
    xmax: f32,
    ymax: f32,
}

impl<'a> Pixels<'a> {
    fn new(frame: &'a RgbImage) -> Self {
        Pixels {
            raw: frame.as_raw(),
            w: frame.width() as usize,
            xmax: frame.width() as f32 - 1.001,
            ymax: frame.height() as f32 - 1.001,
        }
    }

    fn inside(&self, p: Pt) -> bool {
        p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= self.xmax && p.1 <= self.ymax
    }

    /// Bilinear sample of the three channels (clamped to the frame).
    fn rgb(&self, p: Pt) -> [f32; 3] {
        let (x, y) = (p.0.clamp(0.0, self.xmax), p.1.clamp(0.0, self.ymax));
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let i = (y0 * self.w + x0) * 3;
        let j = i + self.w * 3;
        // The clamp keeps x0 + 1 and y0 + 1 inside the frame.
        let (t, b) = (&self.raw[i..i + 6], &self.raw[j..j + 6]);
        // A table lookup instead of an int-to-float conversion, the same
        // values: about a sixth faster, and refine is mostly these samples.
        let f = |v: u8| U8_F32[v as usize];
        let mut out = [0.0f32; 3];
        for (c, o) in out.iter_mut().enumerate() {
            let top = f(t[c]) * (1.0 - fx) + f(t[3 + c]) * fx;
            let bot = f(b[c]) * (1.0 - fx) + f(b[3 + c]) * fx;
            *o = top * (1.0 - fy) + bot * fy;
        }
        out
    }

    /// Bilinear luma.
    fn luma(&self, p: Pt) -> f32 {
        let [r, g, b] = self.rgb(p);
        0.299 * r + 0.587 * g + 0.114 * b
    }
}

fn quantile(v: &mut [f32], q: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let i = ((v.len() - 1) as f32 * q).round() as usize;
    *v.select_nth_unstable_by(i, f32::total_cmp).1
}

fn median(v: &[f32]) -> f32 {
    let mut w = [0.0f32; 16];
    let n = v.len().min(16);
    w[..n].copy_from_slice(&v[..n]);
    quantile(&mut w[..n], 0.5)
}

/// Brightness across a line: for each offset from `lo` to `hi` (inward
/// positive) in steps of `step`, the low quantile of `nt` samples along
/// `[t0, t1]` of the line.
#[allow(clippy::too_many_arguments)]
fn profile(
    px: &Pixels,
    line: &Line,
    t0: f32,
    t1: f32,
    lo: f32,
    hi: f32,
    step: f32,
    nt: usize,
) -> Vec<f32> {
    let m = ((hi - lo) / step).round().max(0.0) as usize + 1;
    let nt = nt.max(2);
    let mut buf = vec![0.0f32; nt];
    (0..m)
        .map(|k| {
            let o = lo + k as f32 * step;
            for (j, b) in buf.iter_mut().enumerate() {
                let t = t0 + (t1 - t0) * j as f32 / (nt - 1) as f32;
                *b = px.luma(line.at(t, o));
            }
            quantile(&mut buf, Q)
        })
        .collect()
}

/// The step at sample `j`: the medians of `K` samples inward of it minus
/// those outward, so strokes thinner than `K` samples are no step.
fn step_at(p: &[f32], j: usize) -> f32 {
    median(&p[j + 1..=j + K]) - median(&p[j - K..j])
}

/// Local extrema of the step along a profile, at least `min` high: (sample, step).
fn step_peaks(p: &[f32], min: f32) -> Vec<(usize, f32)> {
    if p.len() < 2 * K + 1 {
        return Vec::new();
    }
    let d: Vec<f32> = (K..p.len() - K).map(|j| step_at(p, j)).collect();
    let mut out = Vec::new();
    for i in 0..d.len() {
        let v = d[i];
        if v.abs() < min {
            continue;
        }
        let prev = if i > 0 { d[i - 1] * v.signum() } else { 0.0 };
        let next = if i + 1 < d.len() {
            d[i + 1] * v.signum()
        } else {
            0.0
        };
        if v.abs() > prev && v.abs() >= next {
            out.push((i + K, v));
        }
    }
    out
}

/// A step that runs along a whole side: its line and its height (positive
/// when the inside is brighter).
#[derive(Debug, Clone, Copy)]
struct Step {
    line: Line,
    d: f32,
    /// Offset inward of the rough side at its middle.
    o: f32,
}

/// The steps along side `i` of the rough outline `c`: found in the two
/// halves of the side separately, paired when they line up within
/// `MAX_TILT_DEG`, and measured again along the paired line over the whole
/// side, which drops pairs of two different edges and steps that cover only
/// part of the side.
fn side_steps(px: &Pixels, c: &[Pt; 4], i: usize, across: f32, u: f32) -> Vec<Step> {
    let (a, b) = (c[i], c[(i + 1) % 4]);
    let Some(side) = Line::through(a, b) else {
        return Vec::new();
    };
    let len = dist(a, b);
    let out = (0.2 * across).max(8.0 * u);
    let inn = 0.35 * across;
    let nt = ((0.3 * len / u) as usize).clamp(8, 40);
    let half = |t0: f32, t1: f32| -> Vec<(f32, f32)> {
        let p = profile(px, &side, t0 * len, t1 * len, -out, inn, u, nt);
        step_peaks(&p, MIN_STEP)
            .into_iter()
            .map(|(j, d)| (-out + j as f32 * u, d))
            .collect()
    };
    let (s1, s2) = (half(0.15, 0.45), half(0.55, 0.85));
    let dt = 0.4 * len;
    let max_do = dt * MAX_TILT_DEG.to_radians().tan();
    let n = side.normal();
    let mut all: Vec<Step> = Vec::new();
    for &(o1, d1) in &s1 {
        for &(o2, d2) in &s2 {
            if d1.signum() != d2.signum() || (o2 - o1).abs() > max_do {
                continue;
            }
            let (o, slope) = ((o1 + o2) / 2.0, (o2 - o1) / dt);
            let norm = (1.0 + slope * slope).sqrt();
            let v = (
                (side.d.0 + n.0 * slope) / norm,
                (side.d.1 + n.1 * slope) / norm,
            );
            let mid = side.at(len / 2.0, o);
            let line = Line {
                p: (mid.0 - v.0 * len / 2.0, mid.1 - v.1 * len / 2.0),
                d: v,
            };
            let w = (K + 2) as f32 * u;
            let p = profile(
                px,
                &line,
                0.15 * len,
                0.85 * len,
                -w,
                w,
                u,
                ((0.7 * len / u) as usize).clamp(12, 64),
            );
            let best = (K..p.len() - K)
                .map(|j| d1.signum() * step_at(&p, j))
                .fold(0.0, f32::max);
            if best >= MIN_STEP {
                all.push(Step {
                    line,
                    d: best * d1.signum(),
                    o,
                });
            }
        }
    }
    all.sort_by(|x, y| y.d.abs().total_cmp(&x.d.abs()));
    let mut kept: Vec<Step> = Vec::new();
    for s in all {
        if kept
            .iter()
            .all(|k| k.d.signum() != s.d.signum() || (k.o - s.o).abs() > 2.5 * u)
        {
            kept.push(s);
        }
    }
    // A light rim (glass edge, white frame): its outer edge steps up going
    // inward and its inner edge steps down a little further in. The screen
    // ends at the inner edge.
    let rim = 0.05 * across;
    let ups: Vec<Step> = kept.iter().filter(|s| s.d > 0.0).copied().collect();
    for s in kept.iter_mut().filter(|s| s.d < 0.0) {
        for up in &ups {
            if s.o > up.o && s.o - up.o <= rim {
                s.d = -s.d.abs().max(up.d);
            }
        }
    }
    let downs: Vec<Step> = kept.iter().filter(|s| s.d < 0.0).copied().collect();
    kept.retain(|s| s.d < 0.0 || !downs.iter().any(|dn| dn.o > s.o && dn.o - s.o <= rim));
    kept.sort_by(|x, y| y.d.abs().total_cmp(&x.d.abs()));
    kept.truncate(KEEP);
    kept
}

/// Corners of the outline whose sides are the four lines (side `i` runs
/// from corner `i` to corner `i + 1`).
fn corners_of(lines: &[Line; 4]) -> Option<[Pt; 4]> {
    let mut c = [(0.0f32, 0.0f32); 4];
    for (i, p) in c.iter_mut().enumerate() {
        *p = lines[(i + 3) % 4].intersect(&lines[i])?;
        if !p.0.is_finite() || !p.1.is_finite() {
            return None;
        }
    }
    Some(c)
}

fn side_lengths(c: &[Pt; 4]) -> (f32, f32) {
    (
        (dist(c[0], c[1]) + dist(c[2], c[3])) / 2.0,
        (dist(c[1], c[2]) + dist(c[3], c[0])) / 2.0,
    )
}

/// 0.5..1: how near the outline's side ratio is to a common screen shape
/// (or a square face). A tie-break between rings, never a requirement.
fn shape_prior(c: &[Pt; 4]) -> f32 {
    let (w, h) = side_lengths(c);
    if w < 1.0 || h < 1.0 {
        return 0.0;
    }
    let r = w.max(h) / w.min(h);
    let off = COMMON_ASPECTS
        .iter()
        .chain(std::iter::once(&1.0))
        .map(|a| (r / a).ln().abs())
        .fold(f32::MAX, f32::min);
    0.5 + 0.5 * (-(off / 0.08).powi(2)).exp()
}

/// The share of a side, between its own corners, along which a step of the
/// side's direction and at least 0.4 of its height (5 levels at least) lies
/// within two samples of the line.
fn support(px: &Pixels, line: &Line, a: Pt, b: Pt, d: f32, u: f32) -> f32 {
    let (ta, tb) = (line.along(a), line.along(b));
    let need = (0.4 * d.abs()).max(5.0);
    let w = (K + 2) as f32 * u;
    let mut hits = 0;
    for s in 0..SUPPORT_SEGS {
        let f0 = 0.1 + 0.8 * s as f32 / SUPPORT_SEGS as f32;
        let f1 = 0.1 + 0.8 * (s + 1) as f32 / SUPPORT_SEGS as f32;
        let (t0, t1) = (ta + (tb - ta) * f0, ta + (tb - ta) * f1);
        let nt = (((t1 - t0).abs() / u) as usize).clamp(4, 12);
        let p = profile(px, line, t0, t1, -w, w, u, nt);
        let best = (K..p.len() - K)
            .map(|j| d.signum() * step_at(&p, j))
            .fold(0.0, f32::max);
        hits += (best >= need) as u32;
    }
    hits as f32 / SUPPORT_SEGS as f32
}

/// A ring of four steps of one direction.
#[derive(Debug, Clone)]
struct Ring {
    steps: [Step; 4],
    c: [Pt; 4],
    score: f32,
    /// Smallest support of its four sides.
    complete: f32,
}

fn area(c: &[Pt; 4]) -> f32 {
    super::polygon_area(c)
}

/// Total-least-squares line through the points, after one pass that drops
/// those further than max(`trim`, 2.5 x the median residual) from it.
fn fit_line(pts: &[Pt], trim: f32) -> Option<Line> {
    fn tls(pts: &[Pt]) -> Option<Line> {
        if pts.len() < 3 {
            return None;
        }
        let n = pts.len() as f32;
        let (mx, my) = (
            pts.iter().map(|p| p.0).sum::<f32>() / n,
            pts.iter().map(|p| p.1).sum::<f32>() / n,
        );
        let (mut sxx, mut sxy, mut syy) = (0.0f32, 0.0f32, 0.0f32);
        for p in pts {
            sxx += (p.0 - mx) * (p.0 - mx);
            sxy += (p.0 - mx) * (p.1 - my);
            syy += (p.1 - my) * (p.1 - my);
        }
        let th = 0.5 * (2.0 * sxy).atan2(sxx - syy);
        Some(Line {
            p: (mx, my),
            d: (th.cos(), th.sin()),
        })
    }
    let first = tls(pts)?;
    let n = first.normal();
    let res = |p: &Pt| ((p.0 - first.p.0) * n.0 + (p.1 - first.p.1) * n.1).abs();
    let mut r: Vec<f32> = pts.iter().map(res).collect();
    let limit = trim.max(2.5 * quantile(&mut r, 0.5));
    let kept: Vec<Pt> = pts.iter().filter(|p| res(p) <= limit).copied().collect();
    tls(&kept)
}

/// Fits each side of the ring to the strongest gradient of its direction,
/// located to a fraction of a pixel in `FINE_SEGS` pieces of the side: three
/// passes with a narrowing window, each around the lines of the one before.
fn fine_fit(px: &Pixels, ring: &Ring, u: f32) -> Option<[Pt; 4]> {
    let mut lines = ring.steps.map(|s| s.line);
    let mut c = ring.c;
    let st = 0.25 * u;
    for half in [5.0 * u, 4.0 * u, 3.0 * u] {
        let mut next = lines;
        for i in 0..4 {
            let line = lines[i];
            let sign = ring.steps[i].d.signum();
            let (ta, tb) = (line.along(c[i]), line.along(c[(i + 1) % 4]));
            let mut pts: Vec<Pt> = Vec::with_capacity(FINE_SEGS);
            for s in 0..FINE_SEGS {
                let f0 = 0.08 + 0.84 * s as f32 / FINE_SEGS as f32;
                let f1 = 0.08 + 0.84 * (s + 1) as f32 / FINE_SEGS as f32;
                let (t0, t1) = (ta + (tb - ta) * f0, ta + (tb - ta) * f1);
                let nt = (((t1 - t0).abs() / u) as usize).clamp(4, 24);
                let lo = -half - 2.0 * st;
                let p = profile(px, &line, t0, t1, lo, half + 2.0 * st, st, nt);
                let g = |j: usize| sign * (p[j + 2] - p[j - 2]);
                let Some(j) = (2..p.len() - 2).max_by(|&a, &b| g(a).total_cmp(&g(b))) else {
                    continue;
                };
                if g(j) <= 0.0 {
                    continue;
                }
                let mut dj = 0.0;
                if j > 2 && j + 3 < p.len() {
                    let (l, m, r) = (g(j - 1), g(j), g(j + 1));
                    let den = l - 2.0 * m + r;
                    if den < -1e-6 {
                        dj = (0.5 * (l - r) / den).clamp(-0.5, 0.5);
                    }
                }
                pts.push(line.at((t0 + t1) / 2.0, lo + (j as f32 + dj) * st));
            }
            let mut fitted = fit_line(&pts, u)?;
            // Keep the side's direction of travel.
            if fitted.d.0 * line.d.0 + fitted.d.1 * line.d.1 < 0.0 {
                fitted.d = (-fitted.d.0, -fitted.d.1);
            }
            if fitted.d.0 * line.d.0 + fitted.d.1 * line.d.1 < 0.98 {
                return None;
            }
            next[i] = fitted;
        }
        lines = next;
        c = corners_of(&lines)?;
    }
    is_convex(&c).then_some(c)
}

/// The best ring of steps around (or inside) the rough outline `c`, all in
/// raw pixels, with its corners fitted; `to_corrected` maps a raw point to
/// the corrected frame, where shapes are judged.
fn best_ring(
    px: &Pixels,
    c: &[Pt; 4],
    u: f32,
    to_corrected: &dyn Fn(Pt) -> Pt,
) -> Option<(Ring, [Pt; 4])> {
    let across = [
        dist(c[1], c[2]).min(dist(c[3], c[0])),
        dist(c[0], c[1]).min(dist(c[2], c[3])),
    ];
    // A ring needs a step of one sign on every side: once the sides so far
    // have none in common, the others need not be looked at.
    let mut cands: [Vec<Step>; 4] = Default::default();
    for i in 0..4 {
        cands[i] = side_steps(px, c, i, across[i % 2].max(1.0), u);
        let on_all = |sign: f32| {
            cands[..=i]
                .iter()
                .all(|l| l.iter().any(|s| s.d * sign > 0.0))
        };
        if !on_all(1.0) && !on_all(-1.0) {
            return None;
        }
    }
    let rough_area = area(c);
    let rough_lines: [Line; 4] = {
        let mut l = [Line {
            p: (0.0, 0.0),
            d: (1.0, 0.0),
        }; 4];
        for (i, line) in l.iter_mut().enumerate() {
            *line = Line::through(c[i], c[(i + 1) % 4])?;
        }
        l
    };
    // Tilt of a step against its rough side, in radians (small).
    let tilt = |i: usize, s: &Step| {
        let r = rough_lines[i].d;
        (r.0 * s.line.d.1 - r.1 * s.line.d.0).asin()
    };
    let mut rings: Vec<Ring> = Vec::new();
    for sign in [1.0f32, -1.0] {
        let lists: [Vec<&Step>; 4] =
            std::array::from_fn(|i| cands[i].iter().filter(|s| s.d * sign > 0.0).collect());
        for s0 in &lists[0] {
            for s1 in &lists[1] {
                for s2 in &lists[2] {
                    for s3 in &lists[3] {
                        let steps = [**s0, **s1, **s2, **s3];
                        let Some(rc) = corners_of(&steps.map(|s| s.line)) else {
                            continue;
                        };
                        if !is_convex(&rc)
                            || !rc.iter().all(|p| px.inside(*p))
                            || area(&rc) < 0.15 * rough_area
                        {
                            continue;
                        }
                        // Opposite sides keep the angle the rough ones have.
                        let parallel = |a: usize, b: usize| {
                            let d = (tilt(a, &steps[a]) - tilt(b, &steps[b])).to_degrees();
                            (-(d / 4.0).powi(2)).exp()
                        };
                        let prior =
                            shape_prior(&rc.map(to_corrected)) * parallel(0, 2) * parallel(1, 3);
                        if prior <= 0.1 {
                            continue;
                        }
                        rings.push(Ring {
                            steps,
                            c: rc,
                            score: steps.iter().map(|s| s.d.abs()).sum::<f32>() * prior,
                            complete: 0.0,
                        });
                    }
                }
            }
        }
    }
    rings.sort_by(|a, b| b.score.total_cmp(&a.score));
    rings.truncate(RESCORE);
    // The support only lowers a score (it multiplies it by shares of at
    // most 1). A ring scoring under half of the best rescored one before
    // its support is looked at can neither come first nor be a ring inside
    // the top one (which needs half the top's score), and the rings after
    // it in this order cannot either: they are dropped unmeasured.
    let mut best = f32::MIN;
    let mut measured = rings.len();
    for (k, r) in rings.iter_mut().enumerate() {
        if r.score < 0.5 * best {
            measured = k;
            break;
        }
        let mut all = 1.0f32;
        let mut least = 1.0f32;
        for i in 0..4 {
            let s = support(
                px,
                &r.steps[i].line,
                r.c[i],
                r.c[(i + 1) % 4],
                r.steps[i].d,
                u,
            );
            all *= s;
            least = least.min(s);
        }
        r.score *= all;
        r.complete = least;
        best = best.max(r.score);
    }
    rings.truncate(measured);
    rings.sort_by(|a, b| b.score.total_cmp(&a.score));
    let top = rings.first()?.clone();
    if top.score <= 0.0 {
        return None;
    }
    // A complete ring well inside the top one and nearly as good is the
    // screen inside its frame (a board's edge, a second glass rim): the
    // innermost such ring first, the top ring after them.
    let inside_top = |r: &Ring| {
        let mut deepest = 0.0f32;
        for i in 0..4 {
            let line = &top.steps[i].line;
            let n = line.normal();
            for p in [r.c[i], r.c[(i + 1) % 4]] {
                let o = (p.0 - line.p.0) * n.0 + (p.1 - line.p.1) * n.1;
                if o < -u {
                    return false;
                }
                deepest = deepest.max(o);
            }
        }
        deepest >= (4.0 * u).max(0.04 * across[0].min(across[1]))
    };
    let mut order: Vec<&Ring> = rings
        .iter()
        .skip(1)
        .filter(|r| {
            r.complete >= 0.9
                && r.score >= 0.5 * top.score
                && area(&r.c) >= 0.5 * area(&top.c)
                && r.steps[0].d.signum() == top.steps[0].d.signum()
                && inside_top(r)
        })
        .collect();
    order.sort_by(|a, b| area(&a.c).total_cmp(&area(&b.c)));
    order.push(&top);
    for r in order {
        // Only a ring that is there all the way round replaces the rough
        // outline: every side backed along (nearly) all its length by a
        // step twice the smallest that counts.
        let weakest = r.steps.iter().map(|s| s.d.abs()).fold(f32::MAX, f32::min);
        if r.complete < 0.9 || weakest < 2.0 * MIN_STEP {
            continue;
        }
        if let Some(fc) = fine_fit(px, r, u) {
            return Some((r.clone(), fc));
        }
    }
    None
}

/// What `refine` found.
#[derive(Debug, Clone, Copy)]
pub(super) struct Refined {
    /// The panel's outline in corrected-frame pixels.
    pub q: Quad,
    /// Strength of the ring it was fitted to (sum of its four steps, scaled
    /// by shape and by how much of each side has the step).
    pub score: f32,
}

/// Refines a rough outline (corrected-frame pixels with a lens, as `detect`
/// returns them) on the full-resolution camera frame: the panel's own
/// outline to sub-pixel precision in the same coordinates, or None when no
/// ring of steps closes around a screen-shaped area near it.
pub(super) fn refine(frame: &RgbImage, rough: &Quad, lens: Option<&Lens>) -> Option<Refined> {
    if frame.width() < 16 || frame.height() < 16 {
        return None;
    }
    let to_raw = |p: Pt| lens.map_or(p, |l| l.distort(p));
    let to_corrected = |p: Pt| lens.map_or(p, |l| l.undistort(p));
    let c = rough.0.map(to_raw);
    if !is_convex(&c) || !c.iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
        return None;
    }
    let long = (0..4)
        .map(|i| dist(c[i], c[(i + 1) % 4]))
        .fold(0.0, f32::max);
    let short = (0..4)
        .map(|i| dist(c[i], c[(i + 1) % 4]))
        .fold(f32::MAX, f32::min);
    if short < 24.0 {
        return None;
    }
    // Pixel constants are for a panel a few hundred pixels across; a screen
    // that fills the frame is sampled more coarsely by the same amount.
    let u = (long / 400.0).max(1.0);
    let px = Pixels::new(frame);
    let (ring, fitted) = best_ring(&px, &c, u, &to_corrected)?;
    let dark_inside = ring.steps[0].d < 0.0;
    #[cfg(test)]
    eprintln!(
        "  ring score={:.0} complete={:.2} steps={:?} u={u:.1}",
        ring.score,
        ring.complete,
        ring.steps.map(|s| s.d as i32)
    );
    if dark_inside && let Some(panel) = panel_in_face(&px, &fitted, u) {
        return Some(Refined {
            q: Quad::ordered(panel.map(to_corrected)),
            score: ring.score,
        });
    }
    let fitted = if dark_inside {
        active_area(&px, &ring, &fitted, u).unwrap_or(fitted)
    } else {
        fitted
    };
    let q = Quad::ordered(fitted.map(to_corrected));
    Some(Refined {
        q,
        score: ring.score,
    })
}

/// Smallest rise, in grey levels over three samples, that starts a lit area.
const MIN_RISE: f32 = 8.0;
/// How far inside a rim's edge the lit area may start, as a share of the
/// outline's size across that side.
const RISE_REACH: f32 = 0.1;

/// The lit area inside a light rim. A ring of falling steps is the inner
/// edge of a rim (a touch glass's white frame), but a lit panel seldom
/// starts right there: a thin dark line follows (the gap between frame and
/// glass), and some modules have a dimmer strip without pixels along one
/// side, closed by a second such line (the Waveshare 2.8" shield on
/// tailvision-02: 13 px wide at 227 px). The panel's active area starts
/// where the brightness last rises going inward, within [`RISE_REACH`] of
/// the rim's edge: each side of the fitted ring `c` moves to the innermost
/// rise of at least [`MIN_RISE`] that runs along (nearly) all of it, and the
/// corners are fitted again there. None when no side has one.
fn active_area(px: &Pixels, ring: &Ring, c: &[Pt; 4], u: f32) -> Option<[Pt; 4]> {
    let mut steps = ring.steps;
    let mut moved = false;
    let st = 0.5 * u;
    for i in 0..4 {
        let (a, b) = (c[i], c[(i + 1) % 4]);
        let line = Line::through(a, b)?;
        steps[i].line = line;
        let len = dist(a, b);
        let across = dist(c[(i + 1) % 4], c[(i + 2) % 4]).min(dist(c[(i + 3) % 4], c[i]));
        let reach = (RISE_REACH * across).max(6.0 * u);
        let nt = ((0.76 * len / u) as usize).clamp(12, 64);
        let p = profile(
            px,
            &line,
            0.12 * len,
            0.88 * len,
            -u,
            reach + 2.0 * u,
            st,
            nt,
        );
        if p.len() < 8 {
            continue;
        }
        // Rise over three samples of `u` (six of the profile's), innermost
        // local maximum first.
        let g = |j: usize| p[j + 3] - p[j - 3];
        let inner = (3..p.len() - 3).rev().find(|&j| {
            g(j) >= MIN_RISE
                && (j == 3 || g(j) > g(j - 1))
                && (j + 4 >= p.len() || g(j) >= g(j + 1))
        });
        let Some(j) = inner else {
            continue;
        };
        let o = -u + j as f32 * st;
        let n = line.normal();
        let shift = |q: Pt| (q.0 + n.0 * o, q.1 + n.1 * o);
        let shifted = Line {
            p: shift(line.p),
            d: line.d,
        };
        if support(px, &shifted, shift(a), shift(b), 12.0, u) < 0.8 {
            continue;
        }
        steps[i].line = shifted;
        steps[i].d = g(j);
        moved = true;
    }
    if !moved {
        return None;
    }
    let lines = steps.map(|s| s.line);
    let rc = corners_of(&lines)?;
    #[cfg(test)]
    eprintln!("  active area: steps {:?}", steps.map(|s| s.d as i32));
    fine_fit(
        px,
        &Ring {
            steps,
            c: rc,
            score: ring.score,
            complete: ring.complete,
        },
        u,
    )
}

/// The panel inside a device's dark face, from the light it gives off. A
/// dark UI on a dark bezel has no step at the panel's own edge, but two
/// things set the panel apart: its lit content (text, charts: strongly
/// coloured or burnt-out white, which buttons and labels lit by the room
/// are not) sits inside it, and its black glows where the bezel's does not.
/// The face is sampled on a grid along its own sides and the panel is the
/// extent of the lit content along those directions: a lower bound of the
/// panel, exact when the UI reaches its edges. None (the ring itself is
/// returned then) when the content fills the ring, when it is too small or
/// too oddly shaped to be a screen's worth of UI, or when the band around
/// it is no darker than the background between the content: a dark UI on a
/// screen whose own edge the ring already is.
fn panel_in_face(px: &Pixels, face: &[Pt; 4], u: f32) -> Option<[Pt; 4]> {
    let (w, h) = side_lengths(face);
    let n = ((w.max(h) / u) as usize).clamp(48, 256);
    let at = |fu: f32, fv: f32| -> Pt {
        let top = (
            face[0].0 + (face[1].0 - face[0].0) * fu,
            face[0].1 + (face[1].1 - face[0].1) * fu,
        );
        let bot = (
            face[3].0 + (face[2].0 - face[3].0) * fu,
            face[3].1 + (face[2].1 - face[3].1) * fu,
        );
        (top.0 + (bot.0 - top.0) * fv, top.1 + (bot.1 - top.1) * fv)
    };
    // A rim of 4 % is left out: the face's own edge is light.
    const RIM: f32 = 0.04;
    let coord = |i: usize| RIM + (1.0 - 2.0 * RIM) * (i as f32 + 0.5) / n as f32;
    // Brightest and darkest channel of each sample.
    let mut hi = vec![0.0f32; n * n];
    let mut lo = vec![0.0f32; n * n];
    for j in 0..n {
        for i in 0..n {
            let [r, g, b] = px.rgb(at(coord(i), coord(j)));
            hi[j * n + i] = r.max(g).max(b);
            lo[j * n + i] = r.min(g).min(b);
        }
    }
    let mut sorted = hi.clone();
    let dark = quantile(&mut sorted, 0.5);
    let top = quantile(&mut sorted, 0.99);
    let thr = dark + (0.25 * (top - dark)).max(35.0);
    let raw_lit = |i: usize, j: usize| {
        let (a, b) = (hi[j * n + i], lo[j * n + i]);
        a > thr && (b >= 245.0 || a - b >= 60.0)
    };
    // Lit, and not a lone speck of noise: at least three of its eight
    // neighbours are lit too.
    let mask: Vec<bool> = (0..n * n)
        .map(|k| {
            let (i, j) = (k % n, k / n);
            raw_lit(i, j)
                && (j.saturating_sub(1)..=(j + 1).min(n - 1))
                    .flat_map(|y| (i.saturating_sub(1)..=(i + 1).min(n - 1)).map(move |x| (x, y)))
                    .filter(|&(x, y)| raw_lit(x, y))
                    .count()
                    >= 4
        })
        .collect();
    let lit = |i: usize, j: usize| mask[j * n + i];
    // Rows with content have 4 % of the face's width lit, columns 3 % of
    // its height: a UI's rows are long (a title bar, a chart's base line),
    // and the faint coloured halo under bright content is not. A band of
    // them under 2 % thick, set apart from the rest by a gap of 3 %, is
    // dropped from either end: the highlight on a button's edge, a status LED.
    let extent = |counts: &[usize], share: f32| -> Option<(usize, usize)> {
        let need = (share * n as f32).ceil() as usize;
        let thin = (0.02 * n as f32).ceil() as usize;
        let wide = (0.03 * n as f32).ceil() as usize;
        let on = |k: usize| counts[k] >= need;
        let mut a = (0..n).find(|&k| on(k))?;
        let mut b = (0..n).rfind(|&k| on(k))?;
        loop {
            // The band at the far end and the gap before it.
            let start = (a..=b).rev().find(|&k| !on(k)).map_or(a, |k| k + 1);
            let gap = (a..start).rev().take_while(|&k| !on(k)).count();
            if start > a && b + 1 - start < thin && gap >= wide && start - gap > a {
                b = start - gap - 1;
                continue;
            }
            let end = (a..=b).find(|&k| !on(k)).map_or(b, |k| k - 1);
            let gap = (end + 1..=b).take_while(|&k| !on(k)).count();
            if end < b && end + 1 - a < thin && gap >= wide && end + gap < b {
                a = end + gap + 1;
                continue;
            }
            return Some((a, b));
        }
    };
    let rows: Vec<usize> = (0..n)
        .map(|j| (0..n).filter(|&i| lit(i, j)).count())
        .collect();
    let (j0, j1) = extent(&rows, 0.04)?;
    let cols: Vec<usize> = (0..n)
        .map(|i| (j0..=j1).filter(|&j| lit(i, j)).count())
        .collect();
    let (i0, i1) = extent(&cols, 0.03)?;
    // Sample centres to the extent's edges.
    let half = 0.5 * (1.0 - 2.0 * RIM) / n as f32;
    let (u0, u1) = (coord(i0) - half, coord(i1) + half);
    let (v0, v1) = (coord(j0) - half, coord(j1) + half);
    let (fw, fh) = (u1 - u0, v1 - v0);
    // The panel's glowing black between the content against the bezel
    // around it.
    let (mut inner, mut outer) = (Vec::new(), Vec::new());
    for j in 0..n {
        for i in 0..n {
            if raw_lit(i, j) {
                continue;
            }
            if (i0..=i1).contains(&i) && (j0..=j1).contains(&j) {
                inner.push(hi[j * n + i]);
            } else {
                outer.push(hi[j * n + i]);
            }
        }
    }
    let glow = quantile(&mut inner, 0.5) - quantile(&mut outer, 0.5);
    #[cfg(test)]
    eprintln!(
        "  face content u {u0:.3}..{u1:.3} v {v0:.3}..{v1:.3} dark={dark:.0} thr={thr:.0} glow={glow:.0} face {w:.0}x{h:.0}"
    );
    if (fw >= 0.8 && fh >= 0.8) || inner.is_empty() || outer.is_empty() || glow < 10.0 {
        return None;
    }
    let (pw, ph) = (fw * w, fh * h);
    let ratio = pw.max(ph) / pw.min(ph).max(1.0);
    if fw * fh < 0.3 || !(1.15..=2.5).contains(&ratio) {
        return None;
    }
    Some([at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)])
}
